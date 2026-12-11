//! 文字标注的字体接入：core 通过 `TextRasterizer` trait 注入，这里用 ab_glyph。
//!
//! 支持 `\n` 多行（微信截图 Shift+Enter 换行习惯）；不内嵌字体文件，
//! 运行时依次尝试系统中英文字体，全部失败时 core 自动退化成占位框。

use ab_glyph::{Font, FontVec, Glyph, PxScale, ScaleFont};
use just_screenshot_core::{Frame, Rgba, TextRasterizer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

const TEXT_CACHE_LIMIT: usize = 64;

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextKey {
    text: String,
    size: u32,
    color: Rgba,
}

pub struct SystemFontText {
    font: Option<FontVec>,
    /// 同一段文字在拖拽/多次预览中会被反复光栅化，缓存 glyph 位图避免重复 outline。
    cache: RefCell<HashMap<TextKey, Frame>>,
}

impl SystemFontText {
    pub fn load() -> Self {
        let mut fallback: Option<FontVec> = None;
        for path in candidates() {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            // TTC 字体集合的第 0 个子字体不一定含汉字，逐个索引试探；
            // 普通 TTF 在 index=1 处会失败，直接换下一个候选文件。
            for index in 0..8u32 {
                let Ok(font) = FontVec::try_from_vec_and_index(bytes.clone(), index) else {
                    break;
                };
                if supports_cjk(&font) {
                    log::info!("text font loaded: {path} (index {index})");
                    return Self {
                        font: Some(font),
                        cache: RefCell::new(HashMap::new()),
                    };
                }
                if fallback.is_none() {
                    fallback = Some(font);
                }
            }
        }
        if let Some(font) = fallback {
            log::warn!("未找到含汉字的字体，中文将退化为占位框");
            return Self {
                font: Some(font),
                cache: RefCell::new(HashMap::new()),
            };
        }
        log::warn!("未找到可用字体，文字标注将显示占位框");
        Self {
            font: None,
            cache: RefCell::new(HashMap::new()),
        }
    }
}

/// 字体必须真的有「中」字轮廓，否则中文会变成 .notdef 豆腐块。
fn supports_cjk(font: &FontVec) -> bool {
    let gid = font.glyph_id('中');
    if gid == font.glyph_id('\0') {
        return false;
    }
    let glyph = gid.with_scale_and_position(PxScale::from(16.0), ab_glyph::point(0.0, 16.0));
    font.outline_glyph(glyph).is_some()
}

fn candidates() -> &'static [&'static str] {
    &[
        // Windows 中文字体（TTC 会逐个子字体试探）
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyhbd.ttc",
        r"C:\Windows\Fonts\msyhl.ttc",
        r"C:\Windows\Fonts\simsun.ttc",
        r"C:\Windows\Fonts\Deng.ttf",
        // 西文字体兜底
        r"C:\Windows\Fonts\arial.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Helvetica.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]
}

impl TextRasterizer for SystemFontText {
    fn rasterize(&self, text: &str, size: u32, color: Rgba) -> Option<Frame> {
        if text.is_empty() {
            return None;
        }
        let font = self.font.as_ref()?;
        let size = size.max(6);
        let key = TextKey {
            text: text.to_owned(),
            size,
            color,
        };
        if let Some(cached) = self.cache.borrow().get(&key) {
            return Some(cached.clone());
        }
        let scale = PxScale::from(size as f32);
        let scaled = font.as_scaled(scale);
        let line_height = ((scaled.ascent() - scaled.descent()) * 1.3)
            .ceil()
            .max(size as f32);
        let lines: Vec<&str> = text.split('\n').collect();

        let mut width = 1.0f32;
        for line in &lines {
            let mut advance = 0.0f32;
            for ch in line.chars() {
                advance += scaled.h_advance(font.glyph_id(ch));
            }
            width = width.max(advance);
        }
        let height = line_height * lines.len() as f32;
        let mut out = Frame::new(
            (width.ceil() as u32 + 2).max(1),
            (height.ceil() as u32 + 2).max(1),
        );

        for (row, line) in lines.iter().enumerate() {
            let baseline = row as f32 * line_height + scaled.ascent();
            let mut x = 0.0f32;
            for ch in line.chars() {
                let gid = font.glyph_id(ch);
                // ab_glyph 0.2：GlyphId::with_scale_and_position + Font::outline_glyph
                let glyph: Glyph = gid.with_scale_and_position(scale, ab_glyph::point(x, baseline));
                x += scaled.h_advance(gid);
                let Some(outlined) = font.outline_glyph(glyph) else {
                    continue;
                };
                // `draw` 回调的 (gx, gy) 是字形位图内坐标（0..w, 0..h），
                // 必须加上 `px_bounds.min` 才能落回文本坐标系；否则所有汉字叠在左上角。
                let bounds = outlined.px_bounds();
                let ox = bounds.min.x.round() as i32;
                let oy = bounds.min.y.round() as i32;
                outlined.draw(|gx, gy, coverage| {
                    if coverage > 0.0 {
                        out.blend_pixel(
                            ox + gx as i32,
                            oy + gy as i32,
                            Rgba::new(
                                color.r,
                                color.g,
                                color.b,
                                (coverage.clamp(0.0, 1.0) * 255.0) as u8,
                            ),
                        );
                    }
                });
            }
        }
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= TEXT_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, out.clone());
        Some(out)
    }
}

#[allow(dead_code)] // 启动自检/诊断用
pub fn any_candidate_exists() -> bool {
    candidates().iter().any(|p| Path::new(p).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中文必须按字形包围盒偏移绘制；若所有像素挤在左侧几列，就是漏加 bounds 偏移。
    #[test]
    fn chinese_glyphs_are_offset_not_collapsed() {
        let rasterizer = SystemFontText::load();
        let Some(font) = rasterizer.font.as_ref() else {
            return; // 无系统字体的环境跳过
        };
        assert!(
            font.glyph_id('你') != font.glyph_id('\0'),
            "loaded font lacks CJK glyphs"
        );
        let frame = rasterizer
            .rasterize("你好", 16, Rgba::BLACK)
            .expect("loaded font should rasterize CJK text");
        let mut min_x = i32::MAX;
        let mut max_x = 0;
        let mut any = false;
        for y in 0..frame.height as i32 {
            for x in 0..frame.width as i32 {
                if frame.pixel(x, y).is_some_and(|c| c.a > 0) {
                    any = true;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        assert!(any, "CJK text produced no pixels");
        assert!(
            max_x - min_x >= 12,
            "CJK glyphs collapsed to x range {min_x}..{max_x}"
        );
    }
}
