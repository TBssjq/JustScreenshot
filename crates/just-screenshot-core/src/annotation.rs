//! 标注图层：矩形 / 椭圆 / 箭头等 12 种图形，并补齐微信 / Flameshot 风格的
//! 直线、序号、荧光笔、模糊、文字二次编辑。
//!
//! 所有坐标均为**选区局部坐标**，因此移动选区不需要改动任何 Shape。

use std::collections::HashSet;

use crate::frame::Rgba;
use crate::geometry::{Point, Rect};
use crate::mosaic::{Cell, MosaicGrid};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    #[default]
    Select,
    Rectangle,
    Ellipse,
    Arrow,
    Freehand,
    Mosaic,
    Text,
    Eraser,
    Line,
    Number,
    Highlight,
    Blur,
}

impl Tool {
    pub fn is_drawing(self) -> bool {
        !matches!(self, Tool::Select)
    }

    /// 点击即完成、不需要拖拽的工具。
    pub fn is_click_only(self) -> bool {
        matches!(self, Tool::Text | Tool::Number)
    }

    pub fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            0 => Tool::Select,
            1 => Tool::Rectangle,
            2 => Tool::Ellipse,
            3 => Tool::Arrow,
            4 => Tool::Freehand,
            5 => Tool::Mosaic,
            6 => Tool::Text,
            7 => Tool::Eraser,
            8 => Tool::Line,
            9 => Tool::Number,
            10 => Tool::Highlight,
            11 => Tool::Blur,
            _ => return None,
        })
    }

    pub fn code(self) -> i32 {
        match self {
            Tool::Select => 0,
            Tool::Rectangle => 1,
            Tool::Ellipse => 2,
            Tool::Arrow => 3,
            Tool::Freehand => 4,
            Tool::Mosaic => 5,
            Tool::Text => 6,
            Tool::Eraser => 7,
            Tool::Line => 8,
            Tool::Number => 9,
            Tool::Highlight => 10,
            Tool::Blur => 11,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Tool::Select => "选择",
            Tool::Rectangle => "矩形",
            Tool::Ellipse => "椭圆",
            Tool::Arrow => "箭头",
            Tool::Freehand => "画笔",
            Tool::Mosaic => "马赛克",
            Tool::Text => "文字",
            Tool::Eraser => "擦除",
            Tool::Line => "直线",
            Tool::Number => "序号",
            Tool::Highlight => "荧光笔",
            Tool::Blur => "模糊",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowStyle {
    /// 经典实心翼箭头（箭头）
    Classic,
    /// 双线箭头
    Double,
    /// 无箭头的直线段
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: Rgba,
    pub width: u32,
    pub font_size: u32,
    /// 荧光笔 / 高亮的 alpha（0-255）
    pub highlight_alpha: u8,
    /// 序号气泡半径（物理像素）
    pub number_radius: u32,
    pub arrow_style: ArrowStyle,
    /// 马赛克块边长（物理像素）
    pub mosaic_block: u32,
    /// 模糊半径（物理像素）
    pub blur_radius: u32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: Rgba::WECHAT_RED,
            width: 4,
            font_size: 16,
            highlight_alpha: 96,
            number_radius: 14,
            arrow_style: ArrowStyle::Classic,
            mosaic_block: 12,
            blur_radius: 12,
        }
    }
}

/// 所有坐标均为选区局部坐标。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rectangle {
        rect: Rect,
        color: Rgba,
        width: u32,
    },
    Ellipse {
        rect: Rect,
        color: Rgba,
        width: u32,
    },
    Arrow {
        from: Point,
        to: Point,
        color: Rgba,
        width: u32,
        style: ArrowStyle,
    },
    Line {
        from: Point,
        to: Point,
        color: Rgba,
        width: u32,
    },
    Freehand {
        points: Vec<Point>,
        color: Rgba,
        width: u32,
    },
    Mosaic {
        cells: Vec<Cell>,
        grid: MosaicGrid,
    },
    Text {
        anchor: Point,
        content: String,
        color: Rgba,
        size: u32,
    },
    /// 自动递增的步骤序号（Flameshot 风格）
    Number {
        center: Point,
        value: u32,
        color: Rgba,
        radius: u32,
    },
    /// 半透明荧光笔
    Highlight {
        points: Vec<Point>,
        color: Rgba,
        width: u32,
        alpha: u8,
    },
    /// 区域高斯/均值模糊
    Blur {
        rect: Rect,
        radius: u32,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotationLayer {
    shapes: Vec<Shape>,
}

impl AnnotationLayer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn push(&mut self, shape: Shape) {
        self.shapes.push(shape);
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
    }

    pub fn snapshot(&self) -> Vec<Shape> {
        self.shapes.clone()
    }

    pub fn restore(&mut self, shapes: Vec<Shape>) {
        self.shapes = shapes;
    }

    /// 双击文字框重新编辑：返回被替换 Shape 的原始内容。
    pub fn replace(&mut self, index: usize, shape: Shape) -> bool {
        if let Some(slot) = self.shapes.get_mut(index) {
            *slot = shape;
            true
        } else {
            false
        }
    }

    /// 从后往前命中测试（后画的优先），供文字二次编辑 / 拖拽已有标注使用。
    pub fn shape_at(&self, p: Point, radius: i32) -> Option<usize> {
        self.shapes
            .iter()
            .enumerate()
            .rev()
            .find(|(_, s)| shape_hits(s, p, radius))
            .map(|(i, _)| i)
    }

    /// 擦除：马赛克按格子局部擦除，矢量图形按「整笔」删除。
    /// 返回是否真的改动了图层（宿主据此决定是否 commit 一次历史）。
    pub fn erase_at(&mut self, p: Point, radius: u32) -> bool {
        let r = radius.max(1) as i32;
        let r2 = i64::from(r) * i64::from(r);
        let mut changed = false;
        let old = std::mem::take(&mut self.shapes);
        let mut out = Vec::with_capacity(old.len());
        for shape in old {
            match shape {
                Shape::Mosaic { mut cells, grid } => {
                    let before = cells.len();
                    cells.retain(|c| grid.cell_rect(*c).center().distance_sq(p) > r2);
                    if cells.len() != before {
                        changed = true;
                    }
                    if !cells.is_empty() {
                        out.push(Shape::Mosaic { cells, grid });
                    }
                }
                other => {
                    if shape_hits(&other, p, r) {
                        changed = true;
                    } else {
                        out.push(other);
                    }
                }
            }
        }
        self.shapes = out;
        changed
    }
}

pub fn shape_hits(shape: &Shape, p: Point, radius: i32) -> bool {
    let r2 = i64::from(radius.max(1)) * i64::from(radius.max(1));
    match shape {
        Shape::Rectangle { rect, .. } | Shape::Ellipse { rect, .. } | Shape::Blur { rect, .. } => {
            rect.expand(radius).contains(p)
        }
        Shape::Arrow { from, to, .. } | Shape::Line { from, to, .. } => {
            segment_distance_sq(*from, *to, p) <= r2
        }
        Shape::Freehand { points, .. } | Shape::Highlight { points, .. } => {
            points.iter().any(|q| q.distance_sq(p) <= r2)
        }
        Shape::Text {
            anchor,
            size,
            content,
            ..
        } => {
            let w = (content.chars().count() as i32) * (*size as i32) / 2;
            Rect::from_xywh(anchor.x, anchor.y, w.max(*size as i32), *size as i32)
                .expand(radius)
                .contains(p)
        }
        Shape::Number {
            center, radius: nr, ..
        } => center.distance_sq(p) <= i64::from((*nr as i32 + radius).max(1)).pow(2),
        Shape::Mosaic { .. } => false,
    }
}

fn segment_distance_sq(a: Point, b: Point, p: Point) -> i64 {
    let dx = i64::from(b.x - a.x);
    let dy = i64::from(b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 == 0 {
        return a.distance_sq(p);
    }
    let px = i64::from(p.x - a.x);
    let py = i64::from(p.y - a.y);
    let t = ((px * dx + py * dy) as f64 / len2 as f64).clamp(0.0, 1.0);
    let cx = a.x as f64 + t * dx as f64;
    let cy = a.y as f64 + t * dy as f64;
    let ddx = p.x as f64 - cx;
    let ddy = p.y as f64 - cy;
    (ddx * ddx + ddy * ddy).round() as i64
}

/// 一次拖拽过程中的临时草稿，finish 后变成一个 Shape（一次操作 = 一条历史）。
#[derive(Clone, Debug, PartialEq)]
pub enum Draft {
    Rectangle {
        start: Point,
        end: Point,
    },
    Ellipse {
        start: Point,
        end: Point,
    },
    Arrow {
        start: Point,
        end: Point,
        style: ArrowStyle,
    },
    Line {
        start: Point,
        end: Point,
    },
    Blur {
        start: Point,
        end: Point,
        radius: u32,
    },
    Freehand {
        points: Vec<Point>,
    },
    Highlight {
        points: Vec<Point>,
        alpha: u8,
    },
    Mosaic {
        cells: Vec<Cell>,
        seen: HashSet<Cell>,
    },
    Text {
        anchor: Point,
    },
    Number {
        anchor: Point,
        value: u32,
        radius: u32,
    },
}

impl Draft {
    pub fn start(
        tool: Tool,
        p: Point,
        grid: MosaicGrid,
        style: &Style,
        number: u32,
    ) -> Option<Self> {
        Some(match tool {
            Tool::Rectangle => Draft::Rectangle { start: p, end: p },
            Tool::Ellipse => Draft::Ellipse { start: p, end: p },
            Tool::Arrow => Draft::Arrow {
                start: p,
                end: p,
                style: style.arrow_style,
            },
            Tool::Line => Draft::Line { start: p, end: p },
            Tool::Blur => Draft::Blur {
                start: p,
                end: p,
                radius: style.blur_radius,
            },
            Tool::Freehand => Draft::Freehand { points: vec![p] },
            Tool::Highlight => Draft::Highlight {
                points: vec![p],
                alpha: style.highlight_alpha,
            },
            Tool::Mosaic => {
                let mut cells = Vec::new();
                let mut seen = HashSet::new();
                grid.cells_around_into(p, &mut cells, &mut seen);
                Draft::Mosaic { cells, seen }
            }
            Tool::Text => Draft::Text { anchor: p },
            Tool::Number => Draft::Number {
                anchor: p,
                value: number,
                radius: style.number_radius,
            },
            Tool::Select | Tool::Eraser => return None,
        })
    }

    pub fn update(&mut self, p: Point, grid: MosaicGrid) {
        match self {
            Draft::Rectangle { end, .. }
            | Draft::Ellipse { end, .. }
            | Draft::Arrow { end, .. }
            | Draft::Line { end, .. }
            | Draft::Blur { end, .. } => *end = p,
            Draft::Freehand { points } | Draft::Highlight { points, .. } => points.push(p),
            Draft::Mosaic { cells, seen } => {
                grid.cells_around_into(p, cells, seen);
            }
            Draft::Text { .. } | Draft::Number { .. } => {}
        }
    }

    /// 连续拖拽：把上一点到当前点之间的马赛克格子/画笔轨迹补齐。
    pub fn update_segment(&mut self, from: Point, to: Point, grid: MosaicGrid) {
        match self {
            Draft::Rectangle { end, .. }
            | Draft::Ellipse { end, .. }
            | Draft::Arrow { end, .. }
            | Draft::Line { end, .. }
            | Draft::Blur { end, .. } => *end = to,
            Draft::Freehand { points } | Draft::Highlight { points, .. } => points.push(to),
            Draft::Mosaic { cells, seen } => {
                grid.cells_for_stroke_into(&[from, to], cells, seen);
            }
            Draft::Text { .. } | Draft::Number { .. } => {}
        }
    }

    pub fn finish(self, style: &Style, text: Option<String>, grid: MosaicGrid) -> Option<Shape> {
        Some(match self {
            Draft::Rectangle { start, end } => Shape::Rectangle {
                rect: Rect::from_points(start, end),
                color: style.color,
                width: style.width,
            },
            Draft::Ellipse { start, end } => Shape::Ellipse {
                rect: Rect::from_points(start, end),
                color: style.color,
                width: style.width,
            },
            Draft::Arrow {
                start,
                end,
                style: arrow_style,
            } => Shape::Arrow {
                from: start,
                to: end,
                color: style.color,
                width: style.width,
                style: arrow_style,
            },
            Draft::Line { start, end } => Shape::Line {
                from: start,
                to: end,
                color: style.color,
                width: style.width,
            },
            Draft::Blur { start, end, radius } => Shape::Blur {
                rect: Rect::from_points(start, end),
                radius,
            },
            Draft::Freehand { points } => Shape::Freehand {
                points,
                color: style.color,
                width: style.width,
            },
            Draft::Highlight { points, alpha } => Shape::Highlight {
                points,
                color: style.color,
                width: style.width.max(8),
                alpha,
            },
            Draft::Mosaic { cells, .. } if !cells.is_empty() => Shape::Mosaic { cells, grid },
            Draft::Mosaic { .. } => return None,
            Draft::Text { anchor } => Shape::Text {
                anchor,
                content: text.unwrap_or_default(),
                color: style.color,
                size: style.font_size,
            },
            Draft::Number {
                anchor,
                value,
                radius,
            } => Shape::Number {
                center: anchor,
                value,
                color: style.color,
                radius,
            },
        })
    }

    pub fn end_point(&self) -> Option<Point> {
        match self {
            Draft::Freehand { points } | Draft::Highlight { points, .. } => points.last().copied(),
            Draft::Mosaic { .. } | Draft::Text { .. } | Draft::Number { .. } => None,
            Draft::Rectangle { end, .. }
            | Draft::Ellipse { end, .. }
            | Draft::Arrow { end, .. }
            | Draft::Line { end, .. }
            | Draft::Blur { end, .. } => Some(*end),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_code_roundtrip() {
        for t in [
            Tool::Select,
            Tool::Rectangle,
            Tool::Ellipse,
            Tool::Arrow,
            Tool::Freehand,
            Tool::Mosaic,
            Tool::Text,
            Tool::Eraser,
            Tool::Line,
            Tool::Number,
            Tool::Highlight,
            Tool::Blur,
        ] {
            assert_eq!(Tool::from_code(t.code()), Some(t));
        }
        assert_eq!(Tool::from_code(99), None);
        assert_eq!(Tool::Number.is_click_only(), true);
        assert_eq!(Tool::Rectangle.is_click_only(), false);
    }

    #[test]
    fn erase_removes_whole_vector_stroke() {
        let mut layer = AnnotationLayer::new();
        layer.push(Shape::Rectangle {
            rect: Rect::from_xywh(10, 10, 50, 20),
            color: Rgba::WECHAT_RED,
            width: 2,
        });
        assert!(layer.erase_at(Point::new(20, 20), 6));
        assert!(layer.is_empty());
    }

    #[test]
    fn erase_only_removes_hit_mosaic_cells() {
        let grid = MosaicGrid::new(10, 1);
        let mut layer = AnnotationLayer::new();
        layer.push(Shape::Mosaic {
            cells: vec![Cell { col: 0, row: 0 }, Cell { col: 5, row: 0 }],
            grid,
        });
        assert!(layer.erase_at(Point::new(5, 5), 4));
        match &layer.shapes()[0] {
            Shape::Mosaic { cells, .. } => {
                assert_eq!(cells.len(), 1);
                assert_eq!(cells[0], Cell { col: 5, row: 0 });
            }
            _ => panic!("unexpected shape"),
        }
    }

    #[test]
    fn shape_at_prefers_topmost_and_replaces_text() {
        let mut layer = AnnotationLayer::new();
        layer.push(Shape::Text {
            anchor: Point::new(0, 0),
            content: "old".into(),
            color: Rgba::BLACK,
            size: 12,
        });
        assert_eq!(layer.shape_at(Point::new(5, 5), 4), Some(0));
        assert!(layer.replace(
            0,
            Shape::Text {
                anchor: Point::new(0, 0),
                content: "new".into(),
                color: Rgba::BLACK,
                size: 12,
            }
        ));
        match &layer.shapes()[0] {
            Shape::Text { content, .. } => assert_eq!(content, "new"),
            _ => panic!("unexpected shape"),
        }
        assert!(!layer.replace(
            9,
            Shape::Text {
                anchor: Point::ZERO,
                content: "x".into(),
                color: Rgba::BLACK,
                size: 12,
            }
        ));
    }

    #[test]
    fn number_draft_finishes_with_given_value() {
        let d = Draft::start(
            Tool::Number,
            Point::new(7, 8),
            MosaicGrid::default(),
            &Style::default(),
            3,
        )
        .unwrap();
        let shape = d
            .finish(&Style::default(), None, MosaicGrid::default())
            .unwrap();
        assert_eq!(
            shape,
            Shape::Number {
                center: Point::new(7, 8),
                value: 3,
                color: Rgba::WECHAT_RED,
                radius: 14,
            }
        );
    }

    #[test]
    fn freehand_draft_merges_one_stroke_as_one_shape() {
        let grid = MosaicGrid::default();
        let mut d =
            Draft::start(Tool::Freehand, Point::new(0, 0), grid, &Style::default(), 1).unwrap();
        for i in 1..10 {
            d.update_segment(Point::new(i - 1, 0), Point::new(i, 0), grid);
        }
        match d.finish(&Style::default(), None, grid).unwrap() {
            Shape::Freehand { points, .. } => assert_eq!(points.len(), 10),
            _ => panic!("unexpected shape"),
        }
    }

    #[test]
    fn snapshot_and_restore_roundtrip() {
        let mut layer = AnnotationLayer::new();
        layer.push(Shape::Arrow {
            from: Point::new(1, 2),
            to: Point::new(3, 4),
            color: Rgba::WHITE,
            width: 1,
            style: ArrowStyle::Double,
        });
        let snap = layer.snapshot();
        layer.clear();
        layer.restore(snap.clone());
        assert_eq!(layer.snapshot(), snap);
    }
}
