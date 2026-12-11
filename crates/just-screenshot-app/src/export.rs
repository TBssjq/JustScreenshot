//! 导出：默认无损 PNG，另支持 JPG，可自定义文件名模板与保存目录。

use anyhow::{Context, Result};
use image::{ExtendedColorType, ImageEncoder};
use just_screenshot_core::Frame;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Config;

pub fn save(frame: &Frame, cfg: &Config) -> Result<PathBuf> {
    let path = default_save_path(cfg, frame);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context("创建保存目录失败")?;
    }
    write_image(frame, &path)?;
    log::info!("saved {}", path.display());
    Ok(path)
}

#[allow(dead_code)] // 保留给脚本/测试的单路径导出入口
pub fn save_to(frame: &Frame, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_image(frame, path)
}

/// PNG 直接借用 `Frame` 的 RGBA 缓冲写出，不再为 `RgbaImage` 克隆整帧。
fn write_image(frame: &Frame, path: &Path) -> Result<()> {
    let is_jpeg = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    if is_jpeg {
        let rgb = rgb_bytes(frame);
        image::save_buffer(
            path,
            &rgb,
            frame.width,
            frame.height,
            ExtendedColorType::Rgb8,
        )?;
    } else {
        image::save_buffer(
            path,
            frame.as_bytes(),
            frame.width,
            frame.height,
            ExtendedColorType::Rgba8,
        )?;
    }
    Ok(())
}

fn rgb_bytes(frame: &Frame) -> Vec<u8> {
    let pixels = frame.width as usize * frame.height as usize;
    let mut out = Vec::with_capacity(pixels * 3);
    for px in frame.data.chunks_exact(4) {
        out.extend_from_slice(&px[..3]);
    }
    out
}

#[allow(dead_code)] // 保留给剪贴板/网络上传等内存导出场景
pub fn png_bytes(frame: &Frame) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(
            frame.as_bytes(),
            frame.width,
            frame.height,
            image::ExtendedColorType::Rgba8,
        )
        .context("PNG 编码失败")?;
    Ok(buf)
}

pub fn default_save_path(cfg: &Config, frame: &Frame) -> PathBuf {
    let dir = if cfg.save_dir.trim().is_empty() {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .map(|p| p.join("Pictures").join("JustScreenshot"))
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(&cfg.save_dir)
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = cfg
        .filename_template
        .replace("{ts}", &stamp.to_string())
        .replace("{w}", &frame.width.to_string())
        .replace("{h}", &frame.height.to_string());
    let ext = if cfg.save_format.eq_ignore_ascii_case("jpg")
        || cfg.save_format.eq_ignore_ascii_case("jpeg")
    {
        "jpg"
    } else {
        "png"
    };
    dir.join(format!("{name}.{ext}"))
}
