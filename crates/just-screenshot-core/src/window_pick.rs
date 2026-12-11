//! 窗口自动校准：单击时吸附到最内层窗口，并支持滚轮切换元素层级。
//! 的「沿子窗口链下钻到最内层」语义，并加上 PixPin/Flameshot 的滚轮切层级。

use crate::geometry::{Point, Rect};

/// 返回包含光标的最小窗口矩形；没有命中时返回 None。
/// 嵌套窗口（如父窗口 + 子控件）会正确选中更小的那个。
pub fn smallest_window_at(windows: &[Rect], cursor: Point) -> Option<Rect> {
    candidates_at(windows, cursor).first().copied()
}

/// 按面积升序返回所有包含光标的窗口（小 → 大）。
/// 对宿主枚举到的窗口列表而言，这等价于 Win32
/// `ChildWindowFromPointEx` 沿子窗口链下钻得到的层级序列。
pub fn candidates_at(windows: &[Rect], cursor: Point) -> Vec<Rect> {
    let mut hits: Vec<Rect> = windows
        .iter()
        .filter(|r| !r.is_empty() && r.contains(cursor))
        .copied()
        .collect();
    hits.sort_by_key(|r| r.area());
    hits.dedup();
    hits
}

/// 滚轮切换窗口层级：`delta > 0` 向外扩一层（更大窗口），`< 0` 向内收一层。
/// 返回切换后的窗口矩形；没有可选层级时保持当前值。
pub fn switch_level(
    windows: &[Rect],
    cursor: Point,
    current: Option<Rect>,
    delta: i32,
) -> Option<Rect> {
    let levels = candidates_at(windows, cursor);
    if levels.is_empty() {
        return current;
    }
    let index = current
        .and_then(|c| levels.iter().position(|r| *r == c))
        .unwrap_or(0);
    // levels 按面积升序（小 → 大）：delta > 0 向外扩一层即索引 +1，
    // delta < 0 向内收一层即索引 -1。之前写成 -delta，方向正好反了。
    let next = (index as i32 + delta).clamp(0, levels.len() as i32 - 1) as usize;
    Some(levels[next])
}

/// 向外扩展 padding 后裁剪到 bounds（「窗口自动校准」的收尾步骤）。
pub fn snap_expand(rect: Rect, padding: i32, bounds: Rect) -> Rect {
    rect.expand(padding.max(0)).clamp_to(bounds)
}

/// 把自由框选吸附到窗口边界：光标落在窗口内且框选面积远大于窗口时，
/// 直接采用窗口矩形（QQ 截图的行为）。
pub fn maybe_snap_to_window(free: Rect, windows: &[Rect], cursor: Point, bounds: Rect) -> Rect {
    match smallest_window_at(windows, cursor) {
        Some(w) if free.area() > w.area() * 2 => w.clamp_to(bounds),
        _ => free.clamp_to(bounds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested() -> Vec<Rect> {
        vec![
            Rect::from_xywh(0, 0, 800, 600),
            Rect::from_xywh(100, 100, 400, 300),
            Rect::from_xywh(200, 150, 100, 80),
        ]
    }

    #[test]
    fn picks_innermost_window() {
        let w = nested();
        assert_eq!(smallest_window_at(&w, Point::new(250, 180)), Some(w[2]));
        assert_eq!(smallest_window_at(&w, Point::new(50, 50)), Some(w[0]));
        assert_eq!(smallest_window_at(&w, Point::new(900, 900)), None);
    }

    #[test]
    fn candidates_are_sorted_by_area() {
        let levels = candidates_at(&nested(), Point::new(250, 180));
        assert_eq!(levels.len(), 3);
        assert_eq!(levels[0], Rect::from_xywh(200, 150, 100, 80));
        assert!(levels[0].area() < levels[1].area());
        assert!(levels[1].area() < levels[2].area());
    }

    #[test]
    fn wheel_switches_levels_in_both_directions() {
        let w = nested();
        let p = Point::new(250, 180);
        let inner = smallest_window_at(&w, p);
        assert_eq!(inner, Some(w[2]));
        let outer = switch_level(&w, p, inner, 1);
        assert_eq!(outer, Some(w[1]));
        let outermost = switch_level(&w, p, outer, 1);
        assert_eq!(outermost, Some(w[0]));
        // 再向外也不越界
        assert_eq!(switch_level(&w, p, outermost, 5), Some(w[0]));
        assert_eq!(switch_level(&w, p, outermost, -5), Some(w[2]));
    }

    #[test]
    fn expand_is_clamped_to_screen() {
        let bounds = Rect::from_xywh(0, 0, 100, 100);
        let r = Rect::from_xywh(95, 95, 5, 5);
        assert_eq!(snap_expand(r, 10, bounds), Rect::from_xywh(85, 85, 15, 15));
        assert_eq!(
            maybe_snap_to_window(
                Rect::from_xywh(0, 0, 100, 100),
                &[Rect::from_xywh(10, 10, 20, 20)],
                Point::new(15, 15),
                bounds,
            ),
            Rect::from_xywh(10, 10, 20, 20)
        );
    }
}
