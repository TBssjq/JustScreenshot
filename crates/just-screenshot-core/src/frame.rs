//! RGBA8 帧缓冲。core 中的「图片」就是它，不依赖 image crate。

use crate::geometry::Rect;
use crate::CoreError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const QQ_RED: Self = Self::rgb(232, 62, 55);
    /// 微信 4.x 标注红 #FA5151
    pub const WECHAT_RED: Self = Self::rgb(250, 81, 81);
    /// 微信 4.x 选区绿 #00C375
    pub const WECHAT_GREEN: Self = Self::rgb(0, 195, 117);
    /// 放大取色器十字准星 rgba(0, 180, 255, 180)
    pub const CROSSHAIR: Self = Self::new(0, 180, 255, 180);
    pub const DIM_OVERLAY: Self = Self::new(0, 0, 0, 160);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// 标准 source-over 合成：把 self 画到 dst 上，返回合成结果。
    #[inline]
    pub fn blend_over(self, dst: Self) -> Self {
        let sa = u32::from(self.a);
        if sa == 0 {
            return dst;
        }
        // 不透明源无需任何混合运算，直接覆盖（描边/文字主路径）。
        if sa == 255 {
            return self;
        }
        let da = u32::from(dst.a);
        let inv = 255 - sa;
        // out_a 以 255 为满值
        let out_a = sa + da * inv / 255;
        if out_a == 0 {
            return Self::TRANSPARENT;
        }
        let blend = |s: u8, d: u8| -> u8 {
            let num = u32::from(s) * sa + u32::from(d) * da * inv / 255;
            (num / out_a).min(255) as u8
        };
        Self::new(
            blend(self.r, dst.r),
            blend(self.g, dst.g),
            blend(self.b, dst.b),
            out_a.min(255) as u8,
        )
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_rgb_text(self) -> String {
        format!("RGB:({},{},{})", self.r, self.g, self.b)
    }

    /// 解析 `#RRGGBB` / `RRGGBB` / `#RGB`，失败返回 None。
    pub fn from_hex(s: &str) -> Option<Self> {
        let t = s.trim().trim_start_matches('#');
        match t.len() {
            6 => Some(Self::rgb(
                u8::from_str_radix(t.get(0..2)?, 16).ok()?,
                u8::from_str_radix(t.get(2..4)?, 16).ok()?,
                u8::from_str_radix(t.get(4..6)?, 16).ok()?,
            )),
            3 => {
                let expand = |c: char| {
                    let v = c.to_digit(16)? as u8;
                    Some(v * 17)
                };
                let mut it = t.chars();
                Some(Self::rgb(
                    expand(it.next()?)?,
                    expand(it.next()?)?,
                    expand(it.next()?)?,
                ))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// 行优先 RGBA8，长度恒为 width * height * 4。
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0; (width as usize) * (height as usize) * 4],
        }
    }

    pub fn filled(width: u32, height: u32, color: Rgba) -> Self {
        let mut f = Self::new(width, height);
        for px in f.data.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
            px[3] = color.a;
        }
        f
    }

    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Result<Self, CoreError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(CoreError::FrameTooLarge { width, height })?;
        if data.len() != expected {
            return Err(CoreError::FrameLength {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    #[inline]
    pub fn pixel(&self, x: i32, y: i32) -> Option<Rgba> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        let i = ((y as usize) * (self.width as usize) + x as usize) * 4;
        Some(Rgba::new(
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ))
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, c: Rgba) {
        if let Some(i) = self.index(x, y) {
            self.data[i] = c.r;
            self.data[i + 1] = c.g;
            self.data[i + 2] = c.b;
            self.data[i + 3] = c.a;
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, src: Rgba) {
        if src.a == 0 {
            return;
        }
        let Some(i) = self.index(x, y) else {
            return;
        };
        if src.a == 255 {
            self.data[i] = src.r;
            self.data[i + 1] = src.g;
            self.data[i + 2] = src.b;
            self.data[i + 3] = src.a;
            return;
        }
        let dst = Rgba::new(
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        );
        let out = src.blend_over(dst);
        self.data[i] = out.r;
        self.data[i + 1] = out.g;
        self.data[i + 2] = out.b;
        self.data[i + 3] = out.a;
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        Some(((y as usize) * (self.width as usize) + x as usize) * 4)
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        if color.a == 0 || rect.is_empty() {
            return;
        }
        let x0 = rect.min.x.max(0);
        let y0 = rect.min.y.max(0);
        let x1 = rect.max.x.min(self.width as i32);
        let y1 = rect.max.y.min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let stride = self.width as usize * 4;
        let span = (x1 - x0) as usize * 4;
        if color.a == 255 {
            let px = [color.r, color.g, color.b, color.a];
            for y in y0..y1 {
                let start = y as usize * stride + x0 as usize * 4;
                for chunk in self.data[start..start + span].chunks_exact_mut(4) {
                    chunk.copy_from_slice(&px);
                }
            }
        } else {
            for y in y0..y1 {
                let row = y as usize * stride;
                for x in x0..x1 {
                    let i = row + x as usize * 4;
                    let dst = Rgba::new(
                        self.data[i],
                        self.data[i + 1],
                        self.data[i + 2],
                        self.data[i + 3],
                    );
                    let out = color.blend_over(dst);
                    self.data[i] = out.r;
                    self.data[i + 1] = out.g;
                    self.data[i + 2] = out.b;
                    self.data[i + 3] = out.a;
                }
            }
        }
    }

    /// 裁剪到新画布；越界部分补透明（多屏拼接与边缘取色都靠这个行为）。
    pub fn crop(&self, rect: Rect) -> Self {
        if rect.is_empty() {
            return Self::new(0, 0);
        }
        let out_w = rect.width() as usize;
        let out_h = rect.height() as usize;
        let mut out = Self::new(out_w as u32, out_h as u32);
        let src_stride = self.width as usize * 4;
        let dst_stride = out_w * 4;
        let sx0 = rect.min.x.max(0);
        let sx1 = (rect.min.x + out_w as i32).min(self.width as i32);
        if sx0 >= sx1 {
            return out;
        }
        let dst_x = (sx0 - rect.min.x) as usize * 4;
        let copy_bytes = (sx1 - sx0) as usize * 4;
        for dy in 0..out_h {
            let sy = rect.min.y + dy as i32;
            if sy < 0 || sy >= self.height as i32 {
                continue;
            }
            let src = sy as usize * src_stride + sx0 as usize * 4;
            let dst = dy * dst_stride + dst_x;
            out.data[dst..dst + copy_bytes].copy_from_slice(&self.data[src..src + copy_bytes]);
        }
        out
    }

    /// `crop` 的复用缓冲版本：保留 `out` 的 Vec 容量，预览热路径不再每次分配。
    ///
    /// 按行直接 push 内容，不再先 memset 整块输出；完全越界的行才写入透明行。
    pub fn crop_into(&self, rect: Rect, out: &mut Frame) {
        if rect.is_empty() {
            out.width = 0;
            out.height = 0;
            out.data.clear();
            return;
        }
        let out_w = rect.width() as usize;
        let out_h = rect.height() as usize;
        let len = out_w * out_h * 4;
        out.width = out_w as u32;
        out.height = out_h as u32;
        out.data.clear();
        out.data.reserve(len);
        let src_stride = self.width as usize * 4;
        let dst_stride = out_w * 4;
        let src_w = self.width as i32;
        let src_h = self.height as i32;
        let sx0 = rect.min.x.max(0);
        let sx1 = (rect.min.x + out_w as i32).min(src_w);
        let overlap = sx0 < sx1;
        let dst_x = if overlap {
            (sx0 - rect.min.x) as usize * 4
        } else {
            0
        };
        let copy_bytes = if overlap { (sx1 - sx0) as usize * 4 } else { 0 };
        for dy in 0..out_h {
            let sy = rect.min.y + dy as i32;
            if sy < 0 || sy >= src_h || !overlap {
                out.data.resize(out.data.len() + dst_stride, 0);
                continue;
            }
            let src = sy as usize * src_stride + sx0 as usize * 4;
            out.data.resize(out.data.len() + dst_x, 0);
            out.data
                .extend_from_slice(&self.data[src..src + copy_bytes]);
            let tail = dst_stride - dst_x - copy_bytes;
            out.data.resize(out.data.len() + tail, 0);
        }
    }

    /// 区域平均色（忽略全透明像素），马赛克取色用。
    pub fn average_color(&self, rect: Rect) -> Rgba {
        let x0 = rect.min.x.max(0);
        let y0 = rect.min.y.max(0);
        let x1 = rect.max.x.min(self.width as i32);
        let y1 = rect.max.y.min(self.height as i32);
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        let mut count = 0u64;
        let stride = self.width as usize * 4;
        let span = (x1 - x0) as usize * 4;
        for y in y0..y1 {
            let start = y as usize * stride + x0 as usize * 4;
            for px in self.data[start..start + span].chunks_exact(4) {
                if px[3] == 0 {
                    continue;
                }
                sr += u64::from(px[0]);
                sg += u64::from(px[1]);
                sb += u64::from(px[2]);
                count += 1;
            }
        }
        if count == 0 {
            Rgba::TRANSPARENT
        } else {
            Rgba::rgb((sr / count) as u8, (sg / count) as u8, (sb / count) as u8)
        }
    }

    /// 把 src 整块贴到 (x, y)，按行切片拷贝（比逐像素快一个数量级）。
    pub fn blit(&mut self, src: &Frame, x: i32, y: i32) {
        let row_bytes = (src.width as usize) * 4;
        for row in 0..src.height as i32 {
            let dy = y + row;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            let src_start = (row as usize) * row_bytes;
            // 计算 x 方向的可见区间
            let dst_x0 = x.max(0);
            let dst_x1 = (x + src.width as i32).min(self.width as i32);
            if dst_x0 >= dst_x1 {
                continue;
            }
            let skip = (dst_x0 - x) as usize * 4;
            let take = (dst_x1 - dst_x0) as usize * 4;
            let dst_start = (dy as usize) * (self.width as usize) * 4 + dst_x0 as usize * 4;
            self.data[dst_start..dst_start + take]
                .copy_from_slice(&src.data[src_start + skip..src_start + skip + take]);
        }
    }

    /// 非等比最近邻重采样到指定尺寸（混合 DPI 多屏贴图用，保证画布被铺满）。
    ///
    /// 预计算 x 映射并按行拷贝：混合 DPI 抓屏时这是最重的一步，
    /// 避免每像素两次整数除法 + 两次带边界检查的访问。
    pub fn resample_nearest(&self, new_w: u32, new_h: u32) -> Self {
        if new_w == 0 || new_h == 0 || self.width == 0 || self.height == 0 {
            return Self::new(new_w, new_h);
        }
        let mut out = Self::new(new_w, new_h);
        let src_w = self.width as usize;
        let src_h = self.height as usize;
        let dst_w = new_w as usize;
        let dst_h = new_h as usize;
        let x_map: Vec<usize> = (0..dst_w)
            .map(|x| (x * src_w / dst_w).min(src_w - 1))
            .collect();
        let src_stride = src_w * 4;
        let dst_stride = dst_w * 4;
        for y in 0..dst_h {
            let sy = (y * src_h / dst_h).min(src_h - 1);
            let src_row = sy * src_stride;
            let dst_row = y * dst_stride;
            for (x, &sx) in x_map.iter().enumerate() {
                let s = src_row + sx * 4;
                let d = dst_row + x * 4;
                out.data[d..d + 4].copy_from_slice(&self.data[s..s + 4]);
            }
        }
        out
    }

    /// 最近邻放大（放大器面板用，保持像素可辨识）。
    pub fn nearest_scale(&self, factor: u32) -> Self {
        let factor = factor.max(1);
        self.resample_nearest(
            self.width.saturating_mul(factor),
            self.height.saturating_mul(factor),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_length_is_validated() {
        assert!(Frame::from_rgba(2, 2, vec![0; 16]).is_ok());
        assert!(matches!(
            Frame::from_rgba(2, 2, vec![0; 15]),
            Err(CoreError::FrameLength { .. })
        ));
    }

    #[test]
    fn alpha_blend_is_source_over() {
        let white = Rgba::rgb(255, 255, 255);
        let half_black = Rgba::new(0, 0, 0, 128);
        let out = half_black.blend_over(white);
        assert_eq!(out.a, 255);
        assert!((i32::from(out.r) - 127).abs() <= 1, "r={}", out.r);
        // 全透明源不改变目标
        assert_eq!(Rgba::TRANSPARENT.blend_over(white), white);
    }

    #[test]
    fn crop_pads_out_of_bounds_with_transparency() {
        let f = Frame::filled(2, 2, Rgba::rgb(10, 20, 30));
        let c = f.crop(Rect::from_xywh(-1, 0, 3, 2));
        assert_eq!((c.width, c.height), (3, 2));
        assert_eq!(c.pixel(0, 0), Some(Rgba::TRANSPARENT));
        assert_eq!(c.pixel(1, 0), Some(Rgba::rgb(10, 20, 30)));
    }

    #[test]
    fn crop_into_matches_crop_and_reuses_buffer() {
        let f = Frame::filled(20, 10, Rgba::rgb(1, 2, 3));
        let rect = Rect::from_xywh(-3, -2, 27, 15);
        let expected = f.crop(rect);
        let mut out = Frame::filled(2, 2, Rgba::BLACK);
        let cap = out.data.capacity();
        f.crop_into(rect, &mut out);
        assert_eq!(out, expected);
        assert!(out.data.capacity() >= cap);
    }

    #[test]
    fn crop_matches_pixelwise_reference() {
        let mut f = Frame::new(7, 5);
        for y in 0..5 {
            for x in 0..7 {
                f.set_pixel(x, y, Rgba::new((x * 31) as u8, (y * 47) as u8, 9, 200));
            }
        }
        let rect = Rect::from_xywh(-2, -1, 9, 7);
        let fast = f.crop(rect);
        let mut reference = Frame::new(9, 7);
        for y in 0..7 {
            for x in 0..9 {
                if let Some(c) = f.pixel(rect.min.x + x, rect.min.y + y) {
                    reference.set_pixel(x, y, c);
                }
            }
        }
        assert_eq!(fast, reference);
    }

    #[test]
    fn opaque_blend_equals_copy_and_transparent_is_noop() {
        let dst = Rgba::new(12, 34, 56, 200);
        let src = Rgba::new(200, 100, 50, 255);
        assert_eq!(src.blend_over(dst), src);
        assert_eq!(Rgba::TRANSPARENT.blend_over(dst), dst);

        let mut f = Frame::filled(3, 3, Rgba::BLACK);
        f.blend_pixel(1, 1, Rgba::TRANSPARENT);
        assert_eq!(f.pixel(1, 1), Some(Rgba::BLACK));
        f.blend_pixel(1, 1, src);
        assert_eq!(f.pixel(1, 1), Some(src));
    }

    #[test]
    fn fill_rect_matches_per_pixel_blend() {
        let color = Rgba::new(90, 40, 200, 128);
        let rect = Rect::from_xywh(-1, 1, 4, 2);
        let mut fast = Frame::filled(4, 4, Rgba::rgb(10, 20, 30));
        let mut reference = fast.clone();
        fast.fill_rect(rect, color);
        let x0 = rect.min.x.max(0);
        let y0 = rect.min.y.max(0);
        let x1 = rect.max.x.min(4);
        let y1 = rect.max.y.min(4);
        for y in y0..y1 {
            for x in x0..x1 {
                reference.blend_pixel(x, y, color);
            }
        }
        assert_eq!(fast, reference);
    }

    #[test]
    fn average_color_skips_transparent_pixels() {
        let mut f = Frame::new(2, 1);
        f.set_pixel(0, 0, Rgba::rgb(0, 0, 0));
        f.set_pixel(1, 0, Rgba::rgb(100, 200, 255));
        assert_eq!(
            f.average_color(Rect::from_xywh(0, 0, 2, 1)),
            Rgba::rgb(50, 100, 127)
        );
    }

    #[test]
    fn blit_respects_negative_origin() {
        let src = Frame::filled(2, 2, Rgba::rgb(7, 7, 7));
        let mut dst = Frame::filled(4, 2, Rgba::BLACK);
        dst.blit(&src, -1, 0);
        // src 宽 2 放在 x=-1：src 列 0 落在 dst 列 -1（裁掉），
        // src 列 1 落在 dst 列 0。因此只有 column 0 被覆盖。
        assert_eq!(dst.pixel(0, 0), Some(Rgba::rgb(7, 7, 7)));
        assert_eq!(dst.pixel(1, 0), Some(Rgba::BLACK));
        assert_eq!(dst.pixel(2, 0), Some(Rgba::BLACK));
    }

    #[test]
    fn hex_roundtrip_and_short_form() {
        assert_eq!(Rgba::from_hex("#FA5151"), Some(Rgba::WECHAT_RED));
        assert_eq!(Rgba::from_hex("00C375"), Some(Rgba::WECHAT_GREEN));
        assert_eq!(Rgba::from_hex("#abc"), Some(Rgba::rgb(170, 187, 204)));
        assert_eq!(Rgba::WECHAT_RED.to_hex(), "#FA5151");
        assert_eq!(Rgba::from_hex("nope"), None);
    }

    #[test]
    fn resample_nearest_down_and_up() {
        let mut f = Frame::new(4, 2);
        f.set_pixel(0, 0, Rgba::rgb(1, 1, 1));
        f.set_pixel(3, 1, Rgba::rgb(9, 9, 9));
        let small = f.resample_nearest(2, 1);
        assert_eq!((small.width, small.height), (2, 1));
        let big = f.resample_nearest(8, 4);
        assert_eq!((big.width, big.height), (8, 4));
        assert_eq!(big.pixel(0, 0), Some(Rgba::rgb(1, 1, 1)));
        assert_eq!(big.pixel(7, 3), Some(Rgba::rgb(9, 9, 9)));
    }

    #[test]
    fn nearest_scale_doubles_each_pixel() {
        let mut f = Frame::new(1, 1);
        f.set_pixel(0, 0, Rgba::rgb(9, 8, 7));
        let s = f.nearest_scale(2);
        assert_eq!((s.width, s.height), (2, 2));
        assert_eq!(s.pixel(1, 1), Some(Rgba::rgb(9, 8, 7)));
    }
}
