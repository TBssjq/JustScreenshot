//! 几何与坐标系统。
//!
//! 坐标约定（全局唯一约定，见 ARCHITECTURE.md）：
//! * `Point` / `Rect` 在 core 内一律表示**物理像素**、**虚拟桌面坐标系**（可含负坐标）。
//! * `Rect` 是半开区间 `[min, max)`，因此 `width = max.x - min.x`。
//! * UI 侧的逻辑点（egui point）由 `CanvasMap` 转换后再进入 core。

use std::cmp::{max, min};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const ZERO: Point = Point { x: 0, y: 0 };

    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }

    pub fn distance_sq(self, other: Self) -> i64 {
        let dx = i64::from(self.x) - i64::from(other.x);
        let dy = i64::from(self.y) - i64::from(other.y);
        dx * dx + dy * dy
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    pub const EMPTY: Rect = Rect {
        min: Point::ZERO,
        max: Point::ZERO,
    };

    pub const fn from_xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            min: Point::new(x, y),
            max: Point::new(x + width, y + height),
        }
    }

    /// 由任意两个角点构造（自动归一化，兼容从右下往左上拖拽）。
    pub fn from_points(a: Point, b: Point) -> Self {
        Self {
            min: Point::new(min(a.x, b.x), min(a.y, b.y)),
            max: Point::new(max(a.x, b.x), max(a.y, b.y)),
        }
    }

    pub fn width(self) -> i32 {
        (self.max.x - self.min.x).max(0)
    }

    pub fn height(self) -> i32 {
        (self.max.y - self.min.y).max(0)
    }

    pub fn is_empty(self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    pub fn area(self) -> i64 {
        i64::from(self.width()) * i64::from(self.height())
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y
    }

    pub fn intersects(self, other: Self) -> bool {
        !self.intersection(other).is_none()
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let r = Self {
            min: Point::new(max(self.min.x, other.min.x), max(self.min.y, other.min.y)),
            max: Point::new(min(self.max.x, other.max.x), min(self.max.y, other.max.y)),
        };
        if r.is_empty() {
            None
        } else {
            Some(r)
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            min: Point::new(min(self.min.x, other.min.x), min(self.min.y, other.min.y)),
            max: Point::new(max(self.max.x, other.max.x), max(self.max.y, other.max.y)),
        }
    }

    /// 裁剪到 bounds 内；完全在外部时返回 EMPTY。
    pub fn clamp_to(self, bounds: Self) -> Self {
        self.intersection(bounds).unwrap_or(Self::EMPTY)
    }

    pub fn translate(self, dx: i32, dy: i32) -> Self {
        Self {
            min: self.min.offset(dx, dy),
            max: self.max.offset(dx, dy),
        }
    }

    pub fn inset(self, d: i32) -> Self {
        Self {
            min: Point::new(self.min.x + d, self.min.y + d),
            max: Point::new(self.max.x - d, self.max.y - d),
        }
    }

    pub fn expand(self, d: i32) -> Self {
        self.inset(-d)
    }

    pub fn center(self) -> Point {
        Point::new(
            self.min.x + self.width() / 2,
            self.min.y + self.height() / 2,
        )
    }

    /// 绝对坐标 -> 选区局部坐标（所有 Shape 都以局部坐标存储）。
    pub fn local(self, p: Point) -> Point {
        Point::new(p.x - self.min.x, p.y - self.min.y)
    }

    /// 局部坐标 -> 绝对坐标。
    pub fn absolute(self, p: Point) -> Point {
        Point::new(p.x + self.min.x, p.y + self.min.y)
    }
}

/// 8 个缩放锚点 + 内部/外部命中结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    Nw,
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
    Inside,
    Outside,
}

impl Handle {
    pub fn is_resize(self) -> bool {
        !matches!(self, Handle::Inside | Handle::Outside)
    }
}

pub const HANDLE_HIT_PX: i32 = 9;
pub const MIN_SELECTION_PX: i32 = 8;

impl Rect {
    pub fn handles(self) -> [(Handle, Point); 8] {
        let (l, t, r, b) = (self.min.x, self.min.y, self.max.x, self.max.y);
        let (cx, cy) = (self.center().x, self.center().y);
        [
            (Handle::Nw, Point::new(l, t)),
            (Handle::N, Point::new(cx, t)),
            (Handle::Ne, Point::new(r, t)),
            (Handle::E, Point::new(r, cy)),
            (Handle::Se, Point::new(r, b)),
            (Handle::S, Point::new(cx, b)),
            (Handle::Sw, Point::new(l, b)),
            (Handle::W, Point::new(l, cy)),
        ]
    }

    pub fn hit_test(self, p: Point) -> Handle {
        for (handle, hp) in self.handles() {
            let box_ = Rect::from_xywh(
                hp.x - HANDLE_HIT_PX,
                hp.y - HANDLE_HIT_PX,
                HANDLE_HIT_PX * 2,
                HANDLE_HIT_PX * 2,
            );
            if box_.contains(p) {
                return handle;
            }
        }
        if self.contains(p) {
            Handle::Inside
        } else {
            Handle::Outside
        }
    }

    /// 拖动某个锚点到 `to` 后的新矩形（固定对角）。
    pub fn resize_by(self, handle: Handle, to: Point) -> Self {
        let (l, t, r, b) = (self.min.x, self.min.y, self.max.x, self.max.y);
        let (a, c) = match handle {
            Handle::Nw => (to, Point::new(r, b)),
            Handle::N => (Point::new(l, to.y), Point::new(r, b)),
            Handle::Ne => (Point::new(l, to.y), Point::new(to.x, b)),
            Handle::E => (Point::new(l, t), Point::new(to.x, b)),
            Handle::Se => (Point::new(l, t), to),
            Handle::S => (Point::new(l, t), Point::new(r, to.y)),
            Handle::Sw => (Point::new(to.x, t), Point::new(r, to.y)),
            Handle::W => (Point::new(to.x, t), Point::new(r, b)),
            Handle::Inside | Handle::Outside => (self.min, self.max),
        };
        let mut out = Rect::from_points(a, c);
        if out.width() < MIN_SELECTION_PX {
            out.max.x = out.min.x + MIN_SELECTION_PX;
        }
        if out.height() < MIN_SELECTION_PX {
            out.max.y = out.min.y + MIN_SELECTION_PX;
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleFactor(pub f64);

impl ScaleFactor {
    pub const ONE: Self = ScaleFactor(1.0);

    pub fn new(v: f64) -> Self {
        Self(if v.is_finite() && v > 0.0 { v } else { 1.0 })
    }

    pub fn to_physical(self, logical: f64) -> i32 {
        (logical * self.0).round() as i32
    }

    pub fn to_logical(self, physical: i32) -> f64 {
        f64::from(physical) / self.0
    }
}

impl Default for ScaleFactor {
    fn default() -> Self {
        Self::ONE
    }
}

/// 一块显示器的信息。`origin` / `size` 是逻辑坐标（为逻辑桌面坐标）。
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub name: String,
    pub origin: Point,
    pub size: (i32, i32),
    pub scale: ScaleFactor,
}

impl DisplayInfo {
    pub fn logical_rect(&self) -> Rect {
        Rect::from_xywh(self.origin.x, self.origin.y, self.size.0, self.size.1)
    }
}

/// 多屏拼接用的坐标映射表。
///
/// 已知限制：混合 DPI（不同显示器 scale 不同）时统一采用主屏 scale 建立画布，
/// 副屏按其**实际抓取到的物理尺寸**贴图，可能留下未覆盖区域。严格方案见
/// ARCHITECTURE.md「已知限制」。
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasMap {
    /// 虚拟桌面左上角（逻辑坐标，可能为负）。
    pub logical_origin: Point,
    pub scale: ScaleFactor,
    pub width: u32,
    pub height: u32,
}

impl CanvasMap {
    pub fn new(displays: &[DisplayInfo]) -> Self {
        if displays.is_empty() {
            return Self {
                logical_origin: Point::ZERO,
                scale: ScaleFactor::ONE,
                width: 0,
                height: 0,
            };
        }
        let mut bounds = Rect::EMPTY;
        for d in displays {
            bounds = bounds.union(d.logical_rect());
        }
        let scale = displays[0].scale;
        let w = scale.to_physical(f64::from(bounds.width())) as u32;
        let h = scale.to_physical(f64::from(bounds.height())) as u32;
        Self {
            logical_origin: bounds.min,
            scale,
            width: w,
            height: h,
        }
    }

    pub fn canvas_rect(&self) -> Rect {
        Rect::from_xywh(0, 0, self.width as i32, self.height as i32)
    }

    /// 逻辑虚拟桌面坐标 -> 物理画布坐标。
    pub fn logical_to_physical(&self, p: Point) -> Point {
        Point::new(
            self.scale
                .to_physical(f64::from(p.x - self.logical_origin.x)),
            self.scale
                .to_physical(f64::from(p.y - self.logical_origin.y)),
        )
    }

    /// egui 逻辑点（窗口内坐标）-> 物理画布坐标。
    pub fn ui_to_physical(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.scale.to_physical(f64::from(x)),
            self.scale.to_physical(f64::from(y)),
        )
    }

    pub fn physical_to_ui(&self, p: Point) -> (f32, f32) {
        (
            self.scale.to_logical(p.x) as f32,
            self.scale.to_logical(p.y) as f32,
        )
    }

    pub fn display_origin_physical(&self, d: &DisplayInfo) -> Point {
        self.logical_to_physical(d.origin)
    }
}

pub fn virtual_desktop(displays: &[DisplayInfo]) -> Rect {
    let mut out = Rect::EMPTY;
    for d in displays {
        out = out.union(d.logical_rect());
    }
    out
}

pub fn display_at(displays: &[DisplayInfo], p: Point) -> Option<usize> {
    displays.iter().position(|d| d.logical_rect().contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_normalizes_reverse_drag() {
        let r = Rect::from_points(Point::new(120, 90), Point::new(20, 10));
        assert_eq!(r, Rect::from_xywh(20, 10, 100, 80));
        assert_eq!(r.width(), 100);
        assert_eq!(r.height(), 80);
    }

    #[test]
    fn half_open_containment() {
        let r = Rect::from_xywh(10, 10, 10, 10);
        assert!(r.contains(Point::new(10, 10)));
        assert!(r.contains(Point::new(19, 19)));
        assert!(!r.contains(Point::new(20, 20)));
    }

    #[test]
    fn intersection_clamps_to_bounds() {
        let bounds = Rect::from_xywh(0, 0, 100, 100);
        let r = Rect::from_xywh(-20, 50, 60, 90);
        assert_eq!(r.clamp_to(bounds), Rect::from_xywh(0, 50, 40, 50));
        assert_eq!(
            Rect::from_xywh(200, 200, 10, 10).clamp_to(bounds),
            Rect::EMPTY
        );
    }

    #[test]
    fn union_handles_negative_coordinates() {
        let a = Rect::from_xywh(-1920, 0, 1920, 1080);
        let b = Rect::from_xywh(0, 0, 2560, 1440);
        let v = virtual_desktop(&[
            DisplayInfo {
                name: "left".into(),
                origin: a.min,
                size: (a.width(), a.height()),
                scale: ScaleFactor::ONE,
            },
            DisplayInfo {
                name: "right".into(),
                origin: b.min,
                size: (b.width(), b.height()),
                scale: ScaleFactor::ONE,
            },
        ]);
        assert_eq!(v, Rect::from_xywh(-1920, 0, 4480, 1440));
    }

    #[test]
    fn resize_keeps_opposite_corner() {
        let r = Rect::from_xywh(10, 10, 100, 100);
        assert_eq!(
            r.resize_by(Handle::Se, Point::new(200, 150)),
            Rect::from_xywh(10, 10, 190, 140)
        );
        assert_eq!(
            r.resize_by(Handle::Nw, Point::new(30, 40)),
            Rect::from_xywh(30, 40, 80, 70)
        );
        // 拖过头会自动翻转，且不会小于最小尺寸
        let flipped = r.resize_by(Handle::Se, Point::new(-50, -50));
        assert_eq!(flipped, Rect::from_xywh(-50, -50, 60, 60));
    }

    #[test]
    fn hit_test_prioritizes_handles() {
        let r = Rect::from_xywh(100, 100, 200, 100);
        assert_eq!(r.hit_test(Point::new(100, 100)), Handle::Nw);
        assert_eq!(r.hit_test(Point::new(300, 200)), Handle::Se);
        assert_eq!(r.hit_test(Point::new(150, 150)), Handle::Inside);
        assert_eq!(r.hit_test(Point::new(0, 0)), Handle::Outside);
    }

    #[test]
    fn canvas_map_maps_negative_origin_and_hidpi() {
        let displays = vec![
            DisplayInfo {
                name: "main".into(),
                origin: Point::new(-1920, 0),
                size: (1920, 1080),
                scale: ScaleFactor::new(2.0),
            },
            DisplayInfo {
                name: "ext".into(),
                origin: Point::new(0, 0),
                size: (1920, 1080),
                scale: ScaleFactor::new(2.0),
            },
        ];
        let map = CanvasMap::new(&displays);
        assert_eq!((map.width, map.height), (7680, 2160));
        assert_eq!(map.logical_to_physical(Point::new(-1920, 0)), Point::ZERO);
        assert_eq!(
            map.logical_to_physical(Point::new(0, 0)),
            Point::new(3840, 0)
        );
        assert_eq!(map.ui_to_physical(100.0, 50.0), Point::new(200, 100));
        assert_eq!(display_at(&displays, Point::new(-100, 10)), Some(0));
    }
}
