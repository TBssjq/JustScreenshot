//! 剪贴板：写入图片与颜色值文本。

use anyhow::{anyhow, Context, Result};
use arboard::{Clipboard, ImageData};
use just_screenshot_core::Frame;
use std::borrow::Cow;
use std::sync::{Mutex, OnceLock};

// X11 上剪贴板内容由「设置方」持有，Clipboard 实例被销毁后粘贴可能失效，
// 因此必须常驻到进程退出，不能每次 copy 都新建后立刻 drop。
static CLIPBOARD: OnceLock<Mutex<Clipboard>> = OnceLock::new();

fn clipboard() -> Result<std::sync::MutexGuard<'static, Clipboard>> {
    if CLIPBOARD.get().is_none() {
        let cb = Clipboard::new().context("打开系统剪贴板失败")?;
        let _ = CLIPBOARD.set(Mutex::new(cb));
    }
    CLIPBOARD
        .get()
        .ok_or_else(|| anyhow!("剪贴板未初始化"))?
        .lock()
        .map_err(|_| anyhow!("剪贴板锁已中毒"))
}

pub fn copy_rgba(frame: &Frame) -> Result<()> {
    copy_rgba_raw(frame.width, frame.height, frame.as_bytes())
}

/// 直接借用外部 RGBA 缓冲，避免贴图复制路径再构造/克隆一个 Frame。
pub fn copy_rgba_raw(width: u32, height: u32, bytes: &[u8]) -> Result<()> {
    let expected = width as usize * height as usize * 4;
    if bytes.len() != expected {
        return Err(anyhow!(
            "RGBA 缓冲长度不匹配：期望 {expected}，实际 {}",
            bytes.len()
        ));
    }
    let mut cb = clipboard()?;
    cb.set_image(ImageData {
        width: width as usize,
        height: height as usize,
        bytes: Cow::Borrowed(bytes),
    })
    .context("写入图片到剪贴板失败")?;
    log::info!("copied {width}x{height} RGBA to clipboard");
    Ok(())
}

/// 微信冷门技巧：没有框选时按 C / Ctrl+C，复制光标处颜色的 `#RRGGBB`。
pub fn copy_text(text: &str) -> Result<()> {
    let mut cb = clipboard()?;
    cb.set_text(text.to_string())
        .context("写入文本到剪贴板失败")?;
    log::info!("copied text to clipboard: {text}");
    Ok(())
}
