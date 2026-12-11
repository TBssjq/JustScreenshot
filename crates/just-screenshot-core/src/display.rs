//! 多屏 / 混合 DPI 布局（v2 修复上一版「副屏留透明缝隙」的问题）。
//!
//! 思路：以**主屏 scale** 建立统一的物理画布坐标系；每屏抓到的原始像素
//! 先按目标尺寸重采样，再贴到自己的物理原点。这样：
//! * 逻辑坐标 → 物理坐标只有一个统一公式，选区/标注不会错位；
//! * 副屏 scale 与主屏不同也不会留下未覆盖区域；
//! * 逐屏仍保留自己的 `scale`，供取色、DPI 提示等精细换算使用。

use crate::geometry::{DisplayInfo, Point, Rect, ScaleFactor};

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayTile {
    pub index: usize,
    pub name: String,
    /// 逻辑虚拟桌面坐标（逻辑桌面坐标语义，可能为负）
    pub logical: Rect,
    pub scale: ScaleFactor,
    /// 抓屏后端实际返回的物理像素尺寸
    pub captured: (u32, u32),
    /// 统一画布上的贴图原点（物理像素）
    pub physical_origin: Point,
    /// 统一画布上的贴图目标尺寸（物理像素）
    pub physical_size: (u32, u32),
}

impl DisplayTile {
    pub fn physical_rect(&self) -> Rect {
        Rect::from_xywh(
            self.physical_origin.x,
            self.physical_origin.y,
            self.physical_size.0 as i32,
            self.physical_size.1 as i32,
        )
    }

    pub fn scale_ratio(&self) -> f64 {
        self.scale.0
    }

    /// 本机物理像素 / 统一画布像素的比例，>1 表示抓到的图会被缩小贴图。
    pub fn resample_ratio(&self) -> f64 {
        if self.physical_size.0 == 0 {
            return 1.0;
        }
        self.captured.0 as f64 / self.physical_size.0 as f64
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenLayout {
    pub tiles: Vec<DisplayTile>,
    /// 虚拟桌面左上角（逻辑坐标）
    pub logical_origin: Point,
    /// 统一画布使用的 scale（主屏）
    pub canvas_scale: ScaleFactor,
    pub width: u32,
    pub height: u32,
}

impl ScreenLayout {
    /// `captured_sizes` 与 `displays` 一一对应，来自抓屏后端。
    pub fn new(displays: &[DisplayInfo], captured_sizes: &[(u32, u32)]) -> Self {
        if displays.is_empty() {
            return Self {
                tiles: Vec::new(),
                logical_origin: Point::ZERO,
                canvas_scale: ScaleFactor::ONE,
                width: 0,
                height: 0,
            };
        }
        let mut bounds = Rect::EMPTY;
        for d in displays {
            bounds = bounds.union(d.logical_rect());
        }
        // 「主屏」是虚拟桌面原点 (0,0) 所在的那块，不一定是 displays[0]。
        // 若排布里没有原点屏（全部为负坐标），退而取缩放倍率最大的一块，
        // 保证统一画布不会比任何一块屏的物理像素更窄。
        let canvas_scale = displays
            .iter()
            .find(|d| d.origin == Point::ZERO)
            .map(|d| d.scale)
            .unwrap_or_else(|| {
                displays
                    .iter()
                    .max_by(|a, b| {
                        a.scale
                            .0
                            .partial_cmp(&b.scale.0)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|d| d.scale)
                    .unwrap_or(ScaleFactor::ONE)
            });
        let s = canvas_scale.0;
        let mut tiles = Vec::with_capacity(displays.len());
        let mut max_x = 0i32;
        let mut max_y = 0i32;
        for (i, d) in displays.iter().enumerate() {
            let origin = Point::new(
                ((d.origin.x - bounds.min.x) as f64 * s).round() as i32,
                ((d.origin.y - bounds.min.y) as f64 * s).round() as i32,
            );
            let captured = captured_sizes.get(i).copied().unwrap_or((
                ((d.size.0 as f64 * s).round() as u32).max(1),
                ((d.size.1 as f64 * s).round() as u32).max(1),
            ));
            let mut size = (
                ((d.size.0 as f64 * s).round() as u32).max(1),
                ((d.size.1 as f64 * s).round() as u32).max(1),
            );
            // `d.size` 是「抓到的物理尺寸 ÷ scale」四舍五入后的整数，再乘回 scale
            // 会引入 ±1px 的双舍入误差（例：2560x1600 @1.5 → 2561x1601），使本可
            // 零拷贝的单屏走重采样、导出尺寸多 1px。误差在 1px 内时直接采用抓到的
            // 物理尺寸，铺满面积不变。
            if captured.0 > 0
                && captured.1 > 0
                && captured.0.abs_diff(size.0) <= 1
                && captured.1.abs_diff(size.1) <= 1
            {
                size = captured;
            }
            max_x = max_x.max(origin.x + size.0 as i32);
            max_y = max_y.max(origin.y + size.1 as i32);
            tiles.push(DisplayTile {
                index: i,
                name: d.name.clone(),
                logical: d.logical_rect(),
                scale: d.scale,
                captured,
                physical_origin: origin,
                physical_size: size,
            });
        }
        Self {
            tiles,
            logical_origin: bounds.min,
            canvas_scale,
            width: max_x as u32,
            height: max_y as u32,
        }
    }

    pub fn canvas_rect(&self) -> Rect {
        Rect::from_xywh(0, 0, self.width as i32, self.height as i32)
    }

    /// 逻辑虚拟桌面坐标 → 统一画布物理坐标。
    pub fn logical_to_physical(&self, p: Point) -> Point {
        Point::new(
            self.canvas_scale
                .to_physical(f64::from(p.x - self.logical_origin.x)),
            self.canvas_scale
                .to_physical(f64::from(p.y - self.logical_origin.y)),
        )
    }

    /// 窗口内 UI 逻辑点 → 画布物理坐标。
    pub fn ui_to_physical(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.canvas_scale.to_physical(f64::from(x)),
            self.canvas_scale.to_physical(f64::from(y)),
        )
    }

    pub fn physical_to_ui(&self, p: Point) -> (f32, f32) {
        (
            self.canvas_scale.to_logical(p.x) as f32,
            self.canvas_scale.to_logical(p.y) as f32,
        )
    }

    /// 画布物理坐标落在哪块屏（用于取色 / DPI 提示）。
    pub fn tile_at_physical(&self, p: Point) -> Option<&DisplayTile> {
        self.tiles.iter().find(|t| t.physical_rect().contains(p))
    }

    /// 逻辑虚拟桌面坐标落在哪块屏。
    pub fn tile_at_logical(&self, p: Point) -> Option<&DisplayTile> {
        self.tiles.iter().find(|t| t.logical.contains(p))
    }

    /// 混合 DPI 下需要重采样的屏（captured 尺寸与目标不一致）。
    pub fn needs_resampling(&self) -> bool {
        self.tiles.iter().any(|t| t.captured != t.physical_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn displays() -> Vec<DisplayInfo> {
        vec![
            DisplayInfo {
                name: "left".into(),
                origin: Point::new(-1920, 0),
                size: (1920, 1080),
                scale: ScaleFactor::new(1.0),
            },
            DisplayInfo {
                name: "main".into(),
                origin: Point::new(0, 0),
                size: (1920, 1080),
                scale: ScaleFactor::new(2.0),
            },
        ]
    }

    #[test]
    fn uniform_canvas_has_no_unmapped_gaps() {
        // 主屏 2x、副屏 1x：抓到的物理尺寸各不相同
        let layout = ScreenLayout::new(&displays(), &[(1920, 1080), (3840, 2160)]);
        assert_eq!(layout.canvas_scale, ScaleFactor::new(2.0));
        assert_eq!((layout.width, layout.height), (7680, 2160));
        let left = &layout.tiles[0];
        let main = &layout.tiles[1];
        assert_eq!(left.physical_origin, Point::ZERO);
        assert_eq!(main.physical_origin, Point::new(3840, 0));
        // 副屏目标按统一 scale 放大到 3840x2160，重采样后刚好铺满，没有透明缝
        assert_eq!(left.physical_size, (3840, 2160));
        assert_eq!(main.physical_size, (3840, 2160));
        assert!(layout.needs_resampling());
        let covered: i64 = layout.tiles.iter().map(|t| t.physical_rect().area()).sum();
        assert_eq!(covered, layout.canvas_rect().area());
    }

    #[test]
    fn single_monitor_double_rounding_keeps_exact_captured_size() {
        // 2560x1600 @1.5：d.size 四舍五入成 1707x1067，再乘 1.5 会得到 2561x1601。
        // 应直接采用抓到的 2560x1600，保持零拷贝、导出尺寸精确。
        let displays = vec![DisplayInfo {
            name: "main".into(),
            origin: Point::ZERO,
            size: (1707, 1067),
            scale: ScaleFactor::new(1.5),
        }];
        let layout = ScreenLayout::new(&displays, &[(2560, 1600)]);
        assert_eq!(layout.tiles[0].physical_size, (2560, 1600));
        assert_eq!((layout.width, layout.height), (2560, 1600));
        assert!(!layout.needs_resampling());
        let covered: i64 = layout.tiles.iter().map(|t| t.physical_rect().area()).sum();
        assert_eq!(covered, layout.canvas_rect().area());
    }

    #[test]
    fn coordinate_mapping_and_tile_lookup() {
        let layout = ScreenLayout::new(&displays(), &[(1920, 1080), (3840, 2160)]);
        assert_eq!(
            layout.logical_to_physical(Point::new(-1920, 0)),
            Point::ZERO
        );
        assert_eq!(
            layout.logical_to_physical(Point::new(0, 0)),
            Point::new(3840, 0)
        );
        assert_eq!(layout.ui_to_physical(100.0, 50.0), Point::new(200, 100));
        assert_eq!(
            layout.tile_at_physical(Point::new(10, 10)).unwrap().name,
            "left"
        );
        assert_eq!(
            layout.tile_at_physical(Point::new(4000, 10)).unwrap().name,
            "main"
        );
        assert_eq!(
            layout.tile_at_logical(Point::new(-10, 10)).unwrap().name,
            "left"
        );
    }

    #[test]
    fn empty_layout_is_safe() {
        let layout = ScreenLayout::new(&[], &[]);
        assert_eq!((layout.width, layout.height), (0, 0));
        assert_eq!(
            layout.logical_to_physical(Point::new(3, 4)),
            Point::new(3, 4)
        );
    }
}
