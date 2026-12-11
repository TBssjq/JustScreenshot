//! 放大取色器：光标附近的像素放大预览与颜色信息 HUD。
//!
//! 放大器参数：
//! * 面板 `sideLength_ = 122 * 高度倍率`，放大区 `imageHeight_ = 90 * 高度倍率`
//! * 取景 `QRect(cursor.x - 15, cursor.y - 11, 30, 22)` 再缩放到 122×90
//! * 青色十字准星 `rgba(0,180,255,180)`、`4px`，贯穿放大区
//! * 白色内框 + 黑色外框
//! * 文本 `RGB:(%1,%2,%3)` 与选区尺寸
//!
//! Rust 版把这些拆成纯函数采样 + 宿主绘制，并补上 HEX 色值（微信/Snipaste 习惯）。

use crate::frame::{Frame, Rgba};
use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmplifierConfig {
    /// 放大面板宽度（物理像素），122
    pub width: u32,
    /// 放大区高度（物理像素），90
    pub image_height: u32,
    /// 取景宽 / 高（源像素），30 × 22
    pub src_width: u32,
    pub src_height: u32,
    /// 下方信息条高度
    pub info_height: u32,
    /// 与光标的间距
    pub margin: i32,
}

impl Default for AmplifierConfig {
    fn default() -> Self {
        Self {
            width: 122,
            image_height: 90,
            src_width: 30,
            src_height: 22,
            info_height: 22,
            margin: 16,
        }
    }
}

impl AmplifierConfig {
    pub fn panel_height(&self) -> u32 {
        self.image_height + self.info_height
    }

    /// 兼容旧调用：按主屏缩放倍率放大（1920×1080 基准倍率语义）。
    pub fn scaled(factor: f64) -> Self {
        let f = factor.clamp(0.5, 4.0);
        let d = AmplifierConfig::default();
        Self {
            width: (d.width as f64 * f).round() as u32,
            image_height: (d.image_height as f64 * f).round() as u32,
            info_height: (d.info_height as f64 * f).round() as u32,
            ..d
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AmplifierView {
    /// 放大后的像素图（width × image_height），最近邻，保持像素可辨识。
    pub zoomed: Frame,
    /// 面板在画布上的放置位置（含信息条）。
    pub placement: Rect,
    pub center_color: Rgba,
    /// `RGB:(56,79,82)` —— RGB 文本格式
    pub rgb_text: String,
    /// `#FA5151` —— 微信/Snipaste 习惯，`C` 键复制的就是它
    pub hex_text: String,
    /// `383 x 287` —— 选区尺寸
    pub size_text: String,
    /// `X:123 Y:456` —— 坐标 HUD
    pub coord_text: String,
    /// 十字准星在放大区内的相对位置（宿主用它画 rgba(0,180,255,180) 的 4px 线）
    pub crosshair: Point,
    pub crosshair_color: Rgba,
    pub cursor: Point,
}

impl AmplifierView {
    pub fn is_empty(&self) -> bool {
        self.zoomed.is_empty()
    }
}

pub fn sample(
    frame: &Frame,
    cursor: Point,
    selection: Option<Rect>,
    cfg: &AmplifierConfig,
) -> AmplifierView {
    let w = cfg.width.max(32) as i32;
    let ih = cfg.image_height.max(24) as i32;
    let sw = cfg.src_width.max(4) as i32;
    let sh = cfg.src_height.max(4) as i32;
    let info = cfg.info_height.max(12) as i32;

    // 取景框以光标为中心，向左上偏移半个取景尺寸（对齐 x-15, y-11）
    let src = Rect::from_xywh(cursor.x - sw / 2, cursor.y - sh / 2, sw, sh);
    let zoomed = nearest_scale_xy(frame, src, cfg.width.max(32), cfg.image_height.max(24));

    let center_color = frame.pixel(cursor.x, cursor.y).unwrap_or(Rgba::TRANSPARENT);
    let panel_h = ih + info;
    let mut x = cursor.x + cfg.margin;
    let mut y = cursor.y + cfg.margin;
    if x + w > frame.width as i32 {
        x = cursor.x - cfg.margin - w;
    }
    if y + panel_h > frame.height as i32 {
        y = cursor.y - cfg.margin - panel_h;
    }
    x = x.clamp(0, (frame.width as i32 - w).max(0));
    y = y.clamp(0, (frame.height as i32 - panel_h).max(0));

    let size_text = selection
        .filter(|r| !r.is_empty())
        .map(|r| format!("{} x {}", r.width(), r.height()))
        .unwrap_or_default();

    AmplifierView {
        zoomed,
        placement: Rect::from_xywh(x, y, w, panel_h),
        center_color,
        rgb_text: center_color.to_rgb_text(),
        hex_text: center_color.to_hex(),
        size_text,
        coord_text: coordinate_text(cursor),
        crosshair: Point::new(w / 2, ih / 2),
        crosshair_color: Rgba::CROSSHAIR,
        cursor,
    }
}

/// 非等比最近邻：源 (sw × sh) -> 目标 (dw × dh)。靠边越界补透明。
fn nearest_scale_xy(frame: &Frame, src: Rect, dw: u32, dh: u32) -> Frame {
    let mut out = Frame::new(dw, dh);
    for y in 0..dh as i32 {
        for x in 0..dw as i32 {
            let sx = src.min.x + (x * src.width() / dw as i32);
            let sy = src.min.y + (y * src.height() / dh as i32);
            if let Some(c) = frame.pixel(sx, sy) {
                out.set_pixel(x, y, c);
            }
        }
    }
    out
}

/// 坐标 HUD 文本。
pub fn coordinate_text(p: Point) -> String {
    format!("X:{} Y:{}", p.x, p.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient() -> Frame {
        let mut f = Frame::new(200, 200);
        for y in 0..200 {
            for x in 0..200 {
                f.set_pixel(x, y, Rgba::rgb(x as u8, y as u8, 0));
            }
        }
        f
    }

    #[test]
    fn samples_center_pixel_and_formats_rgb_and_hex() {
        let f = gradient();
        let v = sample(&f, Point::new(100, 50), None, &AmplifierConfig::default());
        assert_eq!(v.center_color, Rgba::rgb(100, 50, 0));
        assert_eq!(v.rgb_text, "RGB:(100,50,0)");
        assert_eq!(v.hex_text, "#643200");
        assert_eq!(v.coord_text, "X:100 Y:50");
        assert_eq!(v.size_text, "");
        assert_eq!((v.zoomed.width, v.zoomed.height), (122, 90));
        assert_eq!(v.crosshair, Point::new(61, 45));
        assert_eq!(v.crosshair_color, Rgba::CROSSHAIR);
        assert_eq!(v.placement.height(), 112);
    }

    #[test]
    fn zoomed_pixels_are_nearest_neighbour() {
        let f = gradient();
        let cfg = AmplifierConfig {
            width: 60,
            image_height: 44,
            src_width: 30,
            src_height: 22,
            ..Default::default()
        };
        let v = sample(&f, Point::new(100, 100), None, &cfg);
        // 每个源像素横向对应 2 个目标像素
        assert_eq!(v.zoomed.pixel(0, 0), v.zoomed.pixel(1, 0));
        assert_ne!(v.zoomed.pixel(0, 0), v.zoomed.pixel(2, 0));
    }

    #[test]
    fn panel_flips_away_from_screen_edges() {
        let f = gradient();
        let v = sample(
            &f,
            Point::new(195, 195),
            Some(Rect::from_xywh(10, 10, 30, 20)),
            &AmplifierConfig::default(),
        );
        assert!(v.placement.max.x <= f.width as i32);
        assert!(v.placement.max.y <= f.height as i32);
        assert!(v.placement.min.x < 195);
        assert_eq!(v.size_text, "30 x 20");
    }

    #[test]
    fn scaled_config_follows_1920x1080_baseline_factor() {
        let c = AmplifierConfig::scaled(2.0);
        assert_eq!(c.width, 244);
        assert_eq!(c.image_height, 180);
        assert_eq!(c.panel_height(), 224);
    }
}
