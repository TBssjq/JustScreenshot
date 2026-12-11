//! 选区状态机：按下 -> 拖拽 / 移动 / 缩放 -> 锁定 -> 编辑。

use crate::geometry::{Handle, Point, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Dragging,
    Selected,
    Moving,
    Resizing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub rect: Rect,
    pub phase: Phase,
    bounds: Rect,
    anchor: Point,
    grab: Point,
    handle: Handle,
}

impl Selection {
    pub fn new(bounds: Rect) -> Self {
        Self {
            rect: Rect::EMPTY,
            phase: Phase::Idle,
            bounds,
            anchor: Point::ZERO,
            grab: Point::ZERO,
            handle: Handle::Outside,
        }
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    pub fn is_active(&self) -> bool {
        !self.rect.is_empty()
    }

    pub fn set_rect(&mut self, rect: Rect) {
        self.rect = rect.clamp_to(self.bounds);
        if !self.rect.is_empty() {
            self.phase = Phase::Selected;
        }
    }

    pub fn cancel(&mut self) {
        self.rect = Rect::EMPTY;
        self.phase = Phase::Idle;
        self.handle = Handle::Outside;
    }

    /// 鼠标按下。返回 true 表示本次按下开始了一次新的框选（宿主应清空上一次编辑草稿）。
    pub fn on_press(&mut self, p: Point) -> bool {
        let p = clamp_point(p, self.bounds);
        if self.rect.is_empty() {
            self.start_new(p);
            return true;
        }
        // 带 guard 的 match 分支不参与穷尽性检查，所以把 is_resize() 提到
        // 外层 if，内层 match 用 `_` 兜底（Outside 与任何未来新增的 handle
        // 都按「在框外按下 → 重新框选」处理），编译器才能确认穷尽。
        let h = self.rect.hit_test(p);
        if h.is_resize() {
            self.phase = Phase::Resizing;
            self.handle = h;
            self.anchor = p;
            false
        } else {
            match h {
                Handle::Inside => {
                    self.phase = Phase::Moving;
                    self.grab = p;
                    self.handle = Handle::Inside;
                    false
                }
                _ => {
                    self.start_new(p);
                    true
                }
            }
        }
    }

    fn start_new(&mut self, p: Point) {
        self.rect = Rect::from_points(p, p);
        self.anchor = p;
        self.grab = p;
        self.phase = Phase::Dragging;
        self.handle = Handle::Outside;
    }

    pub fn on_move(&mut self, p: Point) {
        let p = clamp_point(p, self.bounds);
        match self.phase {
            Phase::Dragging => {
                self.rect = Rect::from_points(self.anchor, p).clamp_to(self.bounds);
            }
            Phase::Moving => {
                let dx = p.x - self.grab.x;
                let dy = p.y - self.grab.y;
                let moved = self.rect.translate(dx, dy);
                // 整体平移时保持尺寸，越界则把矩形推回可视区
                let clamped = Rect::from_xywh(
                    moved
                        .min
                        .x
                        .max(self.bounds.min.x)
                        .min(self.bounds.max.x - self.rect.width()),
                    moved
                        .min
                        .y
                        .max(self.bounds.min.y)
                        .min(self.bounds.max.y - self.rect.height()),
                    self.rect.width(),
                    self.rect.height(),
                );
                self.rect = clamped;
                self.grab = p;
            }
            Phase::Resizing => {
                self.rect = self.rect.resize_by(self.handle, p).clamp_to(self.bounds);
            }
            Phase::Idle | Phase::Selected => {}
        }
    }

    /// 鼠标释放，返回当前稳定的选区（若有）。
    pub fn on_release(&mut self) -> Option<Rect> {
        match self.phase {
            Phase::Dragging | Phase::Moving | Phase::Resizing => {
                self.phase = if self.rect.is_empty() {
                    Phase::Idle
                } else {
                    Phase::Selected
                };
                self.handle = Handle::Outside;
            }
            _ => {}
        }
        if self.rect.is_empty() {
            None
        } else {
            Some(self.rect)
        }
    }
}

fn clamp_point(p: Point, bounds: Rect) -> Point {
    Point::new(
        p.x.max(bounds.min.x).min(bounds.max.x - 1),
        p.y.max(bounds.min.y).min(bounds.max.y - 1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_xywh(0, 0, 1000, 800)
    }

    #[test]
    fn drag_from_bottom_right_still_normalizes() {
        let mut s = Selection::new(screen());
        assert!(s.on_press(Point::new(400, 300)));
        s.on_move(Point::new(100, 80));
        assert_eq!(s.on_release(), Some(Rect::from_xywh(100, 80, 300, 220)));
        assert_eq!(s.phase, Phase::Selected);
    }

    #[test]
    fn zero_size_drag_is_cancelled() {
        let mut s = Selection::new(screen());
        s.on_press(Point::new(10, 10));
        assert_eq!(s.on_release(), None);
        assert_eq!(s.phase, Phase::Idle);
    }

    #[test]
    fn moving_selection_stays_inside_screen() {
        let mut s = Selection::new(screen());
        s.set_rect(Rect::from_xywh(100, 100, 200, 100));
        // 命中内部
        assert!(!s.on_press(Point::new(150, 150)));
        assert_eq!(s.phase, Phase::Moving);
        s.on_move(Point::new(5000, 5000));
        s.on_release();
        assert!(screen().contains(s.rect.min));
        assert!(screen().contains(Point::new(s.rect.max.x - 1, s.rect.max.y - 1)));
        assert_eq!((s.rect.width(), s.rect.height()), (200, 100));
    }

    #[test]
    fn resizing_from_handle_keeps_minimum_size() {
        let mut s = Selection::new(screen());
        s.set_rect(Rect::from_xywh(100, 100, 200, 100));
        s.on_press(Point::new(300, 200)); // Se
        assert_eq!(s.phase, Phase::Resizing);
        s.on_move(Point::new(100, 100));
        s.on_release();
        assert!(s.rect.width() >= 8 && s.rect.height() >= 8);
    }

    #[test]
    fn pressing_outside_starts_fresh_selection() {
        let mut s = Selection::new(screen());
        s.set_rect(Rect::from_xywh(100, 100, 200, 100));
        assert!(s.on_press(Point::new(700, 600)));
        s.on_move(Point::new(800, 700));
        assert_eq!(s.on_release(), Some(Rect::from_xywh(700, 600, 100, 100)));
    }
}
