//! 马赛克网格。
//!
//! 设计要点：记录的是**格子坐标**而不是像素，因此撤销/重做/擦除/缩放都只操作
//! 少量整数；渲染时才回原图取色，天然避免「在已打码的图上二次打码」。

use std::collections::HashSet;

use crate::frame::{Frame, Rgba};
use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cell {
    pub col: i32,
    pub row: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MosaicGrid {
    /// 单个马赛克块边长（物理像素）。
    pub block: u32,
    /// 笔刷半径（物理像素），决定一次落笔覆盖多少格。
    pub brush: u32,
}

impl MosaicGrid {
    pub fn new(block: u32, brush: u32) -> Self {
        Self {
            block: block.max(2),
            brush: brush.max(1),
        }
    }

    pub fn cell_at(self, p: Point) -> Cell {
        let b = self.block as i32;
        Cell {
            col: p.x.div_euclid(b),
            row: p.y.div_euclid(b),
        }
    }

    /// 格子在选区局部坐标中的像素范围。
    pub fn cell_rect(self, cell: Cell) -> Rect {
        let b = self.block as i32;
        Rect::from_xywh(cell.col * b, cell.row * b, b, b)
    }

    /// 遍历笔刷覆盖的格子（圆内）。row/col 双重循环天然唯一，不需要去重。
    #[inline]
    fn for_each_cell_around(self, p: Point, visit: &mut impl FnMut(Cell)) {
        let radius = self.brush as i32;
        let r2 = i64::from(radius) * i64::from(radius);
        let c0 = self.cell_at(Point::new(p.x - radius, p.y - radius));
        let c1 = self.cell_at(Point::new(p.x + radius, p.y + radius));
        for row in c0.row..=c1.row {
            for col in c0.col..=c1.col {
                let cell = Cell { col, row };
                if self.cell_rect(cell).center().distance_sq(p) <= r2 {
                    visit(cell);
                }
            }
        }
    }

    /// 笔刷覆盖的格子（圆内），按插入顺序返回。
    pub fn cells_around(self, p: Point) -> Vec<Cell> {
        let mut out = Vec::new();
        self.for_each_cell_around(p, &mut |c| out.push(c));
        out
    }

    /// 把圆内格子写入已有集合；拖拽热路径用它避免临时 Vec/HashSet。
    pub(crate) fn cells_around_into(self, p: Point, out: &mut Vec<Cell>, seen: &mut HashSet<Cell>) {
        self.for_each_cell_around(p, &mut |c| {
            if seen.insert(c) {
                out.push(c);
            }
        });
    }

    /// 把一次拖拽轨迹转为去重后的格子列表；相邻点之间按半块步长插值，
    /// 避免鼠标移动过快时留下「虚线」。
    pub fn cells_for_stroke(self, points: &[Point]) -> Vec<Cell> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        self.cells_for_stroke_into(points, &mut out, &mut seen);
        out
    }

    /// `cells_for_stroke` 的原地版本：直接写入调用方的 cells/seen。
    pub(crate) fn cells_for_stroke_into(
        self,
        points: &[Point],
        out: &mut Vec<Cell>,
        seen: &mut HashSet<Cell>,
    ) {
        match points {
            [] => {}
            [only] => self.cells_around_into(*only, out, seen),
            [first, rest @ ..] => {
                self.cells_around_into(*first, out, seen);
                let mut prev = *first;
                for &next in rest {
                    let dx = next.x - prev.x;
                    let dy = next.y - prev.y;
                    let steps = ((dx.abs().max(dy.abs())) as f64 / (self.block as f64 / 2.0))
                        .ceil()
                        .max(1.0) as i32;
                    for s in 1..=steps {
                        let t = s as f64 / steps as f64;
                        let p = Point::new(
                            prev.x + (f64::from(dx) * t).round() as i32,
                            prev.y + (f64::from(dy) * t).round() as i32,
                        );
                        self.cells_around_into(p, out, seen);
                    }
                    prev = next;
                }
            }
        }
    }

    /// 回原图取该格的平均色（渲染时调用，绝不从已标注的图层取色）。
    pub fn sample(self, base: &Frame, selection: Rect, cell: Cell) -> Rgba {
        let local = self.cell_rect(cell);
        let abs = Rect::from_xywh(
            selection.min.x + local.min.x,
            selection.min.y + local.min.y,
            local.width(),
            local.height(),
        );
        base.average_color(abs)
    }
}

/// QQ 截图的三级模糊强度：细 / 中 / 粗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MosaicLevel {
    Fine,
    Medium,
    Coarse,
}

impl MosaicLevel {
    pub const ALL: [MosaicLevel; 3] = [MosaicLevel::Fine, MosaicLevel::Medium, MosaicLevel::Coarse];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(2)]
    }

    pub fn index(self) -> usize {
        match self {
            MosaicLevel::Fine => 0,
            MosaicLevel::Medium => 1,
            MosaicLevel::Coarse => 2,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            MosaicLevel::Fine => "细",
            MosaicLevel::Medium => "中",
            MosaicLevel::Coarse => "粗",
        }
    }
}

impl MosaicGrid {
    /// 三级强度对应的块边长与笔刷半径。
    pub fn for_level(level: MosaicLevel) -> Self {
        match level {
            MosaicLevel::Fine => Self::new(6, 6),
            MosaicLevel::Medium => Self::new(12, 12),
            MosaicLevel::Coarse => Self::new(20, 18),
        }
    }
}

impl Default for MosaicGrid {
    fn default() -> Self {
        Self::for_level(MosaicLevel::Medium)
    }
}

pub fn dedup(cells: impl IntoIterator<Item = Cell>) -> Vec<Cell> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for c in cells {
        if seen.insert(c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    #[test]
    fn cell_snaps_to_grid_including_negative_coords() {
        let g = MosaicGrid::new(10, 1);
        assert_eq!(g.cell_at(Point::new(13, 27)), Cell { col: 1, row: 2 });
        assert_eq!(g.cell_at(Point::new(-1, -13)), Cell { col: -1, row: -2 });
        assert_eq!(
            g.cell_rect(Cell { col: 1, row: 2 }),
            Rect::from_xywh(10, 20, 10, 10)
        );
    }

    #[test]
    fn repeated_strokes_deduplicate_cells() {
        let g = MosaicGrid::new(10, 3);
        let p = Point::new(15, 15);
        let a = g.cells_for_stroke(&[p]);
        let b = g.cells_for_stroke(&[p, p, p]);
        assert_eq!(a, b);
        assert!(a.len() <= 4);
    }

    #[test]
    fn fast_drag_is_interpolated_without_gaps() {
        let g = MosaicGrid::new(10, 1);
        let cells = g.cells_for_stroke(&[Point::new(5, 5), Point::new(205, 5)]);
        assert!(cells.len() >= 20, "cells={}", cells.len());
        assert!(cells.contains(&Cell { col: 10, row: 0 }));
        assert_eq!(cells.len(), dedup(cells.clone()).len());
    }

    #[test]
    fn three_levels_have_increasing_block_size() {
        let sizes: Vec<u32> = MosaicLevel::ALL
            .iter()
            .map(|l| MosaicGrid::for_level(*l).block)
            .collect();
        assert_eq!(sizes, vec![6, 12, 20]);
        assert_eq!(MosaicLevel::from_index(9), MosaicLevel::Coarse);
        assert_eq!(MosaicLevel::Coarse.index(), 2);
        assert_eq!(MosaicLevel::Fine.label_zh(), "细");
    }

    #[test]
    fn sample_uses_original_pixels_not_previous_mosaic() {
        let mut base = Frame::new(40, 10);
        for y in 0..10 {
            for x in 0..20 {
                base.set_pixel(x, y, Rgba::rgb(200, 0, 0));
            }
            for x in 20..40 {
                base.set_pixel(x, y, Rgba::rgb(0, 0, 200));
            }
        }
        let g = MosaicGrid::new(10, 1);
        assert_eq!(
            g.sample(
                &base,
                Rect::from_xywh(0, 0, 40, 10),
                Cell { col: 0, row: 0 }
            ),
            Rgba::rgb(200, 0, 0)
        );
        assert_eq!(
            g.sample(
                &base,
                Rect::from_xywh(0, 0, 40, 10),
                Cell { col: 2, row: 0 }
            ),
            Rgba::rgb(0, 0, 200)
        );
    }
}
