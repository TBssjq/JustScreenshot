//! 多屏抓屏：统一物理画布 + 逐屏重采样，混合 DPI 下无透明缝。
//!
//! 混合 DPI：用 `ScreenLayout` 建立统一物理画布，每屏抓到的像素先按
//! 目标尺寸重采样再贴图，副屏不再留下透明缝隙；同时用 `xcap::Window` 枚举窗口，
//! 承接窗口自动校准。

use anyhow::{anyhow, Context, Result};
use just_screenshot_core::{DisplayInfo, Frame, Point, Rect, ScaleFactor, ScreenLayout};
use xcap::{Monitor, Window};

pub struct Desktop {
    /// 拼接后的整个虚拟桌面（物理像素）。构造 Session 时会被 take 走，避免二次拷贝。
    pub frame: Frame,
    pub layout: ScreenLayout,
    /// 保留逐屏 DPI 信息，供后续取色/多屏提示使用。
    #[allow(dead_code)]
    pub displays: Vec<DisplayInfo>,
}

struct RawMonitor {
    x: i32,
    y: i32,
    scale: f64,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

pub fn grab_virtual_desktop() -> Result<Desktop> {
    let monitors = Monitor::all().context(
        "枚举显示器失败：Linux Wayland 会话需要 XDG Desktop Portal 授权，且可能弹出确认框",
    )?;
    if monitors.is_empty() {
        return Err(anyhow!("未发现任何显示器"));
    }

    let mut raw = Vec::with_capacity(monitors.len());
    for (index, monitor) in monitors.iter().enumerate() {
        // xcap 0.9.10：Monitor::{x,y,scale_factor,capture_image} 全部返回
        // XCapResult<T>（更早的 0.9.x 曾返回裸值，故这里锁定 =0.9.10）。
        // capture_image() 返回 image::RgbaImage；若升级为 DynamicImage，
        // 加一行 `let img = img.to_rgba8();`。
        let img = monitor
            .capture_image()
            .with_context(|| format!("抓取显示器 {index} 失败（macOS 需「屏幕录制」权限）"))?;
        let (width, height) = (img.width(), img.height());
        let scale = monitor
            .scale_factor()
            .with_context(|| format!("读取显示器 {index} 缩放倍率失败"))?
            as f64;
        let x = monitor
            .x()
            .with_context(|| format!("读取显示器 {index} X 坐标失败"))?;
        let y = monitor
            .y()
            .with_context(|| format!("读取显示器 {index} Y 坐标失败"))?;
        raw.push(RawMonitor {
            x: x as i32,
            y: y as i32,
            scale: scale.max(0.25),
            width,
            height,
            pixels: img.into_raw(),
        });
    }

    let displays: Vec<DisplayInfo> = raw
        .iter()
        .enumerate()
        .map(|(i, m)| DisplayInfo {
            name: format!("display-{i}"),
            origin: Point::new(m.x, m.y),
            size: (
                (f64::from(m.width) / m.scale).round() as i32,
                (f64::from(m.height) / m.scale).round() as i32,
            ),
            scale: ScaleFactor::new(m.scale),
        })
        .collect();

    let captured: Vec<(u32, u32)> = raw.iter().map(|m| (m.width, m.height)).collect();
    let layout = ScreenLayout::new(&displays, &captured);

    // 单显示器且无需重采样时直接接管像素，省掉零画布 + 整屏 blit 的双写。
    if raw.len() == 1 {
        let m = raw.pop().expect("raw.len() == 1");
        let tile = &layout.tiles[0];
        if (m.width, m.height) == tile.physical_size {
            let frame = Frame::from_rgba(m.width, m.height, m.pixels)?;
            log::info!(
                "single display {}x{} -> canvas {}x{} (zero-copy)",
                m.width,
                m.height,
                layout.width,
                layout.height
            );
            return Ok(Desktop {
                frame,
                layout,
                displays,
            });
        }
        raw.push(m);
    }

    let mut canvas = Frame::new(layout.width, layout.height);

    for (i, m) in raw.into_iter().enumerate() {
        let src = Frame::from_rgba(m.width, m.height, m.pixels)?;
        let tile = &layout.tiles[i];
        // 混合 DPI 时按统一画布的目标尺寸重采样，保证铺满、无透明缝
        let fitted = if src.width == tile.physical_size.0 && src.height == tile.physical_size.1 {
            src
        } else {
            src.resample_nearest(tile.physical_size.0, tile.physical_size.1)
        };
        canvas.blit(&fitted, tile.physical_origin.x, tile.physical_origin.y);
        log::info!(
            "display {i} ({},{}) {}x{} @{} -> canvas ({},{}) {}x{} ratio={:.3}",
            m.x,
            m.y,
            m.width,
            m.height,
            m.scale,
            tile.physical_origin.x,
            tile.physical_origin.y,
            tile.physical_size.0,
            tile.physical_size.1,
            tile.resample_ratio(),
        );
    }

    Ok(Desktop {
        frame: canvas,
        layout,
        displays,
    })
}

/// 枚举可见窗口，返回**画布物理坐标**的矩形与标题。
/// 用于窗口自动校准 / 滚轮切层级（Win32 `ChildWindowFromPointEx` 语义）。
///
/// 版本说明：工程已锁定 `xcap = "=0.9.10"`，该版本的
/// `Window::{x,y,width,height,title,is_minimized}` 一律返回 `XCapResult<T>`，
/// 因此这里用 `let Ok(...) = ...` / `unwrap_or_*` 处理。
pub fn enumerate_windows(layout: &ScreenLayout) -> Vec<(Rect, String)> {
    let Ok(windows) = Window::all() else {
        log::warn!("窗口枚举不可用（Wayland 下窗口捕获受限）");
        return Vec::new();
    };
    let mut out = Vec::new();
    for w in windows {
        if w.is_minimized().unwrap_or(false) {
            continue;
        }
        let (Ok(x), Ok(y), Ok(ww), Ok(hh)) = (w.x(), w.y(), w.width(), w.height()) else {
            continue;
        };
        let title = w.title().unwrap_or_default();
        let logical_min = Point::new(x as i32, y as i32);
        let origin = layout.logical_to_physical(logical_min);
        let s = layout.canvas_scale.0;
        let rect = Rect::from_xywh(
            origin.x,
            origin.y,
            (f64::from(ww) * s).round() as i32,
            (f64::from(hh) * s).round() as i32,
        );
        out.push((rect.clamp_to(layout.canvas_rect()), title));
    }
    // 小窗口优先，模拟「沿子窗口链下钻」后的层级顺序
    out.sort_by_key(|(r, _)| r.area());
    out
}
