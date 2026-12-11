//! 纯 CPU 渲染管线 v2：预览、剪贴板、PNG 导出**共用同一套代码**。
//!
//! 新增：直线、序号气泡、荧光笔、区域模糊、箭头样式；文字光栅化仍由宿主通过
//! `TextRasterizer` trait 注入，core 不绑定任何字体库。

use crate::annotation::{ArrowStyle, Shape};
use crate::frame::{Frame, Rgba};
use crate::geometry::{Point, Rect};

pub trait TextRasterizer {
    /// 返回带 alpha 的字形位图（左上角为原点）。宿主应支持 `\n` 多行。
    fn rasterize(&self, text: &str, size: u32, color: Rgba) -> Option<Frame>;
}

/// 无字体实现：文字渲染为占位框，序号里的数字退化为一个白色圆点。
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopTextRasterizer;

impl TextRasterizer for NoopTextRasterizer {
    fn rasterize(&self, _text: &str, _size: u32, _color: Rgba) -> Option<Frame> {
        None
    }
}

pub fn render(base: &Frame, selection: Rect, shapes: &[Shape], text: &dyn TextRasterizer) -> Frame {
    let mut out = base.crop(selection);
    render_shapes(&mut out, base, selection, shapes, text);
    out
}

/// 复用输出缓冲的渲染入口；预览路径用它避免每次编辑重新分配整块选区。
pub fn render_into(
    out: &mut Frame,
    base: &Frame,
    selection: Rect,
    shapes: &[Shape],
    text: &dyn TextRasterizer,
) {
    base.crop_into(selection, out);
    render_shapes(out, base, selection, shapes, text);
}

fn render_shapes(
    out: &mut Frame,
    base: &Frame,
    selection: Rect,
    shapes: &[Shape],
    text: &dyn TextRasterizer,
) {
    for shape in shapes {
        match shape {
            Shape::Rectangle { rect, color, width } => stroke_rect(out, *rect, *color, *width),
            Shape::Ellipse { rect, color, width } => stroke_ellipse(out, *rect, *color, *width),
            Shape::Arrow {
                from,
                to,
                color,
                width,
                style,
            } => stroke_arrow(out, *from, *to, *color, *width, *style),
            Shape::Line {
                from,
                to,
                color,
                width,
            } => stroke_line(out, *from, *to, *color, *width),
            Shape::Freehand {
                points,
                color,
                width,
            } => stroke_polyline(out, points, *color, *width),
            Shape::Mosaic { cells, grid } => {
                for cell in cells {
                    let color = grid.sample(base, selection, *cell);
                    out.fill_rect(grid.cell_rect(*cell), color);
                }
            }
            Shape::Text {
                anchor,
                content,
                color,
                size,
            } => match text.rasterize(content, *size, *color) {
                Some(mask) => blend_mask(out, &mask, *anchor),
                None => {
                    let lines = content.lines().count().max(1) as i32;
                    let w = (content.chars().count() as i32) * (*size as i32) / 2;
                    stroke_rect(
                        out,
                        Rect::from_xywh(
                            anchor.x,
                            anchor.y,
                            w.max(*size as i32),
                            lines * *size as i32,
                        ),
                        Rgba::rgb(160, 160, 160),
                        1,
                    );
                }
            },
            Shape::Number {
                center,
                value,
                color,
                radius,
            } => draw_number(out, *center, *value, *color, *radius, text),
            Shape::Highlight {
                points,
                color,
                width,
                alpha,
            } => {
                let translucent = Rgba::new(color.r, color.g, color.b, *alpha);
                stroke_polyline(out, points, translucent, *width)
            }
            Shape::Blur { rect, radius } => blur_region(out, *rect, *radius),
        }
    }
}

fn draw_number(
    f: &mut Frame,
    center: Point,
    value: u32,
    color: Rgba,
    radius: u32,
    text: &dyn TextRasterizer,
) {
    let r = radius.max(8) as i32;
    // 实心气泡 + 白色描边
    for y in -r..=r {
        for x in -r..=r {
            if x * x + y * y <= r * r {
                f.blend_pixel(center.x + x, center.y + y, color);
            } else if x * x + y * y <= (r + 1) * (r + 1) {
                f.blend_pixel(center.x + x, center.y + y, Rgba::WHITE);
            }
        }
    }
    let digits = value.to_string();
    match text.rasterize(&digits, (r as u32).max(10), Rgba::WHITE) {
        Some(mask) => {
            let anchor = Point::new(
                center.x - mask.width as i32 / 2,
                center.y - mask.height as i32 / 2,
            );
            blend_mask(f, &mask, anchor);
        }
        None => {
            // 无字体时在气泡内上方留一个白色小点表示「有序号」，
            // 但不能压住圆心：气泡的规格是实心的，中心必须保持 color。
            f.fill_rect(
                Rect::from_xywh(center.x - 2, center.y - r / 2 - 2, 4, 4),
                Rgba::WHITE,
            );
        }
    }
}

/// 可分离的两趟箱式模糊，近似高斯模糊，用于遮挡敏感信息。
///
/// 只在目标区域的局部缓冲上工作（不再 clone 整帧），水平/垂直各用滑动窗口，
/// 每像素固定 O(1) 加法；边缘按 clamp 语义复制。
fn blur_region(f: &mut Frame, rect: Rect, radius: u32) {
    if rect.is_empty() {
        return;
    }
    let x0 = rect.min.x.max(0);
    let y0 = rect.min.y.max(0);
    let x1 = rect.max.x.min(f.width as i32);
    let y1 = rect.max.y.min(f.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let w = (x1 - x0) as usize;
    let h = (y1 - y0) as usize;
    let r = ((radius.max(2) / 3).max(1) as usize).min(w.max(h));
    let mut buf = f.crop(Rect::from_xywh(x0, y0, w as i32, h as i32));
    let mut tmp = Frame::new(w as u32, h as u32);
    for _ in 0..2 {
        box_blur_h(&buf, &mut tmp, r, w, h);
        box_blur_v(&tmp, &mut buf, r, w, h);
    }
    f.blit(&buf, x0, y0);
}

#[inline]
fn clamp_index(v: i32, len: usize) -> usize {
    v.clamp(0, len as i32 - 1) as usize
}

/// 无符号常量除法的魔数乘法，避免模糊每像素 3 次硬件除法。
/// `magic = ceil(2^32 / n)`，误差最多 1，用一次乘法校正回精确 floor。
#[inline]
fn div_by(sum: u32, n: u32, magic: u64) -> u8 {
    let mut q = ((u64::from(sum) * magic) >> 32) as u32;
    if q * n > sum {
        q -= 1;
    }
    q as u8
}

/// 水平箱式模糊：每行先算窗口和，再逐像素滑动更新。
fn box_blur_h(src: &Frame, dst: &mut Frame, r: usize, w: usize, h: usize) {
    let n = (2 * r + 1) as u32;
    let magic = ((1u64 << 32) + u64::from(n) - 1) / u64::from(n);
    let r = r as i32;
    let stride = w * 4;
    for y in 0..h {
        let row = y * stride;
        let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
        for dx in -r..=r {
            let i = row + clamp_index(dx, w) * 4;
            sr += u32::from(src.data[i]);
            sg += u32::from(src.data[i + 1]);
            sb += u32::from(src.data[i + 2]);
        }
        for x in 0..w {
            let d = row + x * 4;
            dst.data[d] = div_by(sr, n, magic);
            dst.data[d + 1] = div_by(sg, n, magic);
            dst.data[d + 2] = div_by(sb, n, magic);
            dst.data[d + 3] = 255;
            let out = row + clamp_index(x as i32 - r, w) * 4;
            let inx = row + clamp_index(x as i32 + r + 1, w) * 4;
            sr = sr - u32::from(src.data[out]) + u32::from(src.data[inx]);
            sg = sg - u32::from(src.data[out + 1]) + u32::from(src.data[inx + 1]);
            sb = sb - u32::from(src.data[out + 2]) + u32::from(src.data[inx + 2]);
        }
    }
}

/// 垂直箱式模糊：用每列三通道累加器逐行滑窗，保持行优先访问。
///
/// 若按列直接读写，800×600 的区域会产生大量 cache miss；这里先累加窗口内
/// 每一整行到 `sums`，再逐行输出、减去上边界行、加上下边界行。
fn box_blur_v(src: &Frame, dst: &mut Frame, r: usize, w: usize, h: usize) {
    let n = (2 * r + 1) as u32;
    let magic = ((1u64 << 32) + u64::from(n) - 1) / u64::from(n);
    let r = r as i32;
    let stride = w * 4;
    let mut sums = vec![0u32; w * 3];
    for dy in -r..=r {
        let row = clamp_index(dy, h) * stride;
        for x in 0..w {
            let i = row + x * 4;
            let s = x * 3;
            sums[s] += u32::from(src.data[i]);
            sums[s + 1] += u32::from(src.data[i + 1]);
            sums[s + 2] += u32::from(src.data[i + 2]);
        }
    }
    for y in 0..h {
        let drow = y * stride;
        for x in 0..w {
            let s = x * 3;
            let d = drow + x * 4;
            dst.data[d] = div_by(sums[s], n, magic);
            dst.data[d + 1] = div_by(sums[s + 1], n, magic);
            dst.data[d + 2] = div_by(sums[s + 2], n, magic);
            dst.data[d + 3] = 255;
        }
        let out_row = clamp_index(y as i32 - r, h) * stride;
        let in_row = clamp_index(y as i32 + r + 1, h) * stride;
        for x in 0..w {
            let s = x * 3;
            let o = out_row + x * 4;
            let i = in_row + x * 4;
            sums[s] = sums[s] - u32::from(src.data[o]) + u32::from(src.data[i]);
            sums[s + 1] = sums[s + 1] - u32::from(src.data[o + 1]) + u32::from(src.data[i + 1]);
            sums[s + 2] = sums[s + 2] - u32::from(src.data[o + 2]) + u32::from(src.data[i + 2]);
        }
    }
}

fn stroke_rect(f: &mut Frame, r: Rect, color: Rgba, width: u32) {
    if r.is_empty() || width == 0 {
        return;
    }
    let w = width as i32;
    let (x, y, rw, rh) = (r.min.x, r.min.y, r.width(), r.height());
    let bw = w.min(rh);
    let bh = w.min(rw);
    f.fill_rect(Rect::from_xywh(x, y, rw, bw), color);
    f.fill_rect(Rect::from_xywh(x, y + rh - bw, rw, bw), color);
    // 左右两条只覆盖上下边框之间的部分，避免半透明色在四角被混合两次。
    let side_y = y + bw;
    let side_h = rh - 2 * bw;
    if side_h > 0 {
        f.fill_rect(Rect::from_xywh(x, side_y, bh, side_h), color);
        f.fill_rect(Rect::from_xywh(x + rw - bh, side_y, bh, side_h), color);
    }
}

fn stroke_ellipse(f: &mut Frame, r: Rect, color: Rgba, width: u32) {
    if r.is_empty() || width == 0 {
        return;
    }
    let cx = (r.min.x + r.max.x) as f64 / 2.0;
    let cy = (r.min.y + r.max.y) as f64 / 2.0;
    let rx = (r.width() as f64 / 2.0).max(1.0);
    let ry = (r.height() as f64 / 2.0).max(1.0);
    let band = (width as f64 / 2.0 + 0.5) / rx.min(ry);
    for y in r.min.y.max(0)..r.max.y.min(f.height as i32) {
        for x in r.min.x.max(0)..r.max.x.min(f.width as i32) {
            let nx = (x as f64 - cx) / rx;
            let ny = (y as f64 - cy) / ry;
            if (nx * nx + ny * ny - 1.0).abs() <= band {
                f.blend_pixel(x, y, color);
            }
        }
    }
}

fn stroke_arrow(f: &mut Frame, from: Point, to: Point, color: Rgba, width: u32, style: ArrowStyle) {
    if style == ArrowStyle::Plain {
        stroke_line(f, from, to, color, width);
        return;
    }
    stroke_line(f, from, to, color, width);
    let dx = (to.x - from.x) as f64;
    let dy = (to.y - from.y) as f64;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 4.0 {
        return;
    }
    let head = (width as f64 * 4.0).clamp(10.0, 28.0);
    let (ux, uy) = (dx / len, dy / len);
    for sign in [-1.0_f64, 1.0] {
        let angle = sign * 0.44;
        let wx = -(ux * angle.cos() - uy * angle.sin());
        let wy = -(ux * angle.sin() + uy * angle.cos());
        let tip = Point::new(
            to.x + (wx * head).round() as i32,
            to.y + (wy * head).round() as i32,
        );
        stroke_line(f, to, tip, color, width);
        if style == ArrowStyle::Double {
            // 双线箭头：翼内侧再补一条平行短线
            let inner = Point::new(
                to.x + (wx * head * 0.6 - uy * 3.0).round() as i32,
                to.y + (wy * head * 0.6 + ux * 3.0).round() as i32,
            );
            stroke_line(f, to, inner, color, width.max(1));
        }
    }
}

fn stroke_polyline(f: &mut Frame, points: &[Point], color: Rgba, width: u32) {
    if points.is_empty() {
        return;
    }
    if points.len() == 1 {
        let r = (width.max(1) as i32) / 2;
        f.fill_rect(
            Rect::from_xywh(points[0].x - r, points[0].y - r, r * 2 + 1, r * 2 + 1),
            color,
        );
        return;
    }
    for pair in points.windows(2) {
        stroke_line(f, pair[0], pair[1], color, width);
    }
}

fn stroke_line(f: &mut Frame, a: Point, b: Point, color: Rgba, width: u32) {
    let w = width.max(1) as i32;
    let half = w / 2;
    let (mut x, mut y) = (a.x, a.y);
    let dx = (b.x - a.x).abs();
    let dy = -(b.y - a.y).abs();
    let sx = if a.x < b.x { 1 } else { -1 };
    let sy = if a.y < b.y { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        f.fill_rect(Rect::from_xywh(x - half, y - half, w, w), color);
        if x == b.x && y == b.y {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

fn blend_mask(f: &mut Frame, mask: &Frame, anchor: Point) {
    if mask.is_empty() || f.is_empty() {
        return;
    }
    let x0 = anchor.x.max(0);
    let x1 = (anchor.x + mask.width as i32).min(f.width as i32);
    let y0 = anchor.y.max(0);
    let y1 = (anchor.y + mask.height as i32).min(f.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let mask_stride = mask.width as usize * 4;
    let dst_stride = f.width as usize * 4;
    let mx0 = (x0 - anchor.x) as usize;
    let mx1 = (x1 - anchor.x) as usize;
    for my in y0 - anchor.y..y1 - anchor.y {
        let mrow = my as usize * mask_stride;
        let drow = (anchor.y + my) as usize * dst_stride;
        let mask_row = &mask.data[mrow..mrow + mask.width as usize * 4];
        for (mx, px) in mask_row.chunks_exact(4).enumerate().take(mx1).skip(mx0) {
            let a = px[3];
            if a == 0 {
                continue;
            }
            let di = drow + (anchor.x + mx as i32) as usize * 4;
            if a == 255 {
                f.data[di] = px[0];
                f.data[di + 1] = px[1];
                f.data[di + 2] = px[2];
                f.data[di + 3] = 255;
            } else {
                let dst = Rgba::new(f.data[di], f.data[di + 1], f.data[di + 2], f.data[di + 3]);
                let out = Rgba::new(px[0], px[1], px[2], a).blend_over(dst);
                f.data[di] = out.r;
                f.data[di + 1] = out.g;
                f.data[di + 2] = out.b;
                f.data[di + 3] = out.a;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mosaic::{Cell, MosaicGrid};

    fn base() -> Frame {
        Frame::filled(40, 40, Rgba::WHITE)
    }

    #[test]
    fn render_crops_exactly_the_selection() {
        let f = render(
            &base(),
            Rect::from_xywh(5, 5, 10, 10),
            &[],
            &NoopTextRasterizer,
        );
        assert_eq!((f.width, f.height), (10, 10));
        assert_eq!(f.pixel(0, 0), Some(Rgba::WHITE));
    }

    #[test]
    fn render_into_matches_render_with_reused_buffer() {
        let shapes = [
            Shape::Rectangle {
                rect: Rect::from_xywh(2, 2, 20, 20),
                color: Rgba::WECHAT_RED,
                width: 2,
            },
            Shape::Blur {
                rect: Rect::from_xywh(8, 8, 12, 12),
                radius: 12,
            },
        ];
        let selection = Rect::from_xywh(0, 0, 40, 40);
        let expected = render(&base(), selection, &shapes, &NoopTextRasterizer);
        let mut out = Frame::filled(3, 3, Rgba::BLACK);
        render_into(&mut out, &base(), selection, &shapes, &NoopTextRasterizer);
        assert_eq!(out, expected);
    }

    #[test]
    fn rectangle_stroke_does_not_fill_interior() {
        let shape = Shape::Rectangle {
            rect: Rect::from_xywh(2, 2, 20, 20),
            color: Rgba::WECHAT_RED,
            width: 2,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(2, 2), Some(Rgba::WECHAT_RED));
        assert_eq!(f.pixel(10, 10), Some(Rgba::WHITE));
    }

    #[test]
    fn mosaic_uses_original_color_even_after_other_shapes() {
        let grid = MosaicGrid::new(10, 1);
        let shapes = vec![
            Shape::Rectangle {
                rect: Rect::from_xywh(0, 0, 40, 40),
                color: Rgba::rgb(0, 255, 0),
                width: 1,
            },
            Shape::Mosaic {
                cells: vec![Cell { col: 0, row: 0 }],
                grid,
            },
        ];
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &shapes,
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(5, 5), Some(Rgba::WHITE));
    }

    #[test]
    fn arrow_has_a_visible_head() {
        let shape = Shape::Arrow {
            from: Point::new(5, 20),
            to: Point::new(30, 20),
            color: Rgba::WECHAT_RED,
            width: 2,
            style: ArrowStyle::Classic,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(20, 20), Some(Rgba::WECHAT_RED));
        assert_eq!(f.pixel(21, 16), Some(Rgba::WECHAT_RED));
        assert_eq!(f.pixel(21, 24), Some(Rgba::WECHAT_RED));
    }

    #[test]
    fn plain_arrow_has_no_head() {
        let shape = Shape::Arrow {
            from: Point::new(5, 20),
            to: Point::new(30, 20),
            color: Rgba::BLACK,
            width: 2,
            style: ArrowStyle::Plain,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(21, 16), Some(Rgba::WHITE));
    }

    #[test]
    fn number_bubble_fills_center() {
        let shape = Shape::Number {
            center: Point::new(20, 20),
            value: 7,
            color: Rgba::WECHAT_RED,
            radius: 10,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(20, 20), Some(Rgba::WECHAT_RED));
    }

    #[test]
    fn highlight_is_translucent() {
        let shape = Shape::Highlight {
            points: vec![Point::new(5, 10), Point::new(30, 10)],
            color: Rgba::rgb(255, 255, 0),
            width: 8,
            alpha: 96,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        let c = f.pixel(15, 10).unwrap();
        assert!(c.r > 200 && c.g > 200 && c.b < 255, "got {:?}", c);
    }

    #[test]
    fn blur_changes_pixels_in_region_only() {
        let mut src = Frame::filled(40, 40, Rgba::WHITE);
        src.fill_rect(Rect::from_xywh(10, 10, 6, 6), Rgba::BLACK);
        let shape = Shape::Blur {
            rect: Rect::from_xywh(8, 8, 12, 12),
            radius: 12,
        };
        let f = render(
            &src,
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_ne!(f.pixel(12, 12), Some(Rgba::BLACK));
        assert_eq!(f.pixel(30, 30), Some(Rgba::WHITE));
    }

    #[test]
    fn fast_blur_matches_naive_box_blur() {
        let mut src = Frame::new(47, 31);
        for y in 0..31 {
            for x in 0..47 {
                src.set_pixel(
                    x,
                    y,
                    Rgba::new((x * 17) as u8, (y * 29) as u8, (x + y) as u8, 255),
                );
            }
        }
        for radius in [2, 7, 12, 64] {
            let rect = Rect::from_xywh(3, 4, 39, 23);
            let mut fast = src.clone();
            blur_region(&mut fast, rect, radius);

            let mut slow = src.clone();
            let x0 = rect.min.x.max(0);
            let y0 = rect.min.y.max(0);
            let x1 = rect.max.x.min(slow.width as i32);
            let y1 = rect.max.y.min(slow.height as i32);
            let r = (radius.max(2) / 3).max(1) as i32;
            let mut tmp = slow.clone();
            for _ in 0..2 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
                        for dx in -r..=r {
                            let sx = (x + dx).clamp(x0, x1 - 1);
                            if let Some(c) = slow.pixel(sx, y) {
                                sr += u64::from(c.r);
                                sg += u64::from(c.g);
                                sb += u64::from(c.b);
                                n += 1;
                            }
                        }
                        tmp.set_pixel(
                            x,
                            y,
                            Rgba::rgb((sr / n) as u8, (sg / n) as u8, (sb / n) as u8),
                        );
                    }
                }
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
                        for dy in -r..=r {
                            let sy = (y + dy).clamp(y0, y1 - 1);
                            if let Some(c) = tmp.pixel(x, sy) {
                                sr += u64::from(c.r);
                                sg += u64::from(c.g);
                                sb += u64::from(c.b);
                                n += 1;
                            }
                        }
                        slow.set_pixel(
                            x,
                            y,
                            Rgba::rgb((sr / n) as u8, (sg / n) as u8, (sb / n) as u8),
                        );
                    }
                }
            }
            assert_eq!(fast, slow, "radius={radius}");
        }
    }

    #[test]
    fn text_without_font_still_draws_a_placeholder() {
        let shape = Shape::Text {
            anchor: Point::new(4, 4),
            content: "hello".into(),
            color: Rgba::BLACK,
            size: 12,
        };
        let f = render(
            &base(),
            Rect::from_xywh(0, 0, 40, 40),
            &[shape],
            &NoopTextRasterizer,
        );
        assert_eq!(f.pixel(4, 4), Some(Rgba::rgb(160, 160, 160)));
    }
}
