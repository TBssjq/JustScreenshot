//! # just-screenshot-core
//!
//! JustScreenshot 的零依赖截图编辑内核。
//!
//! 刻意保持**零外部依赖**：抓屏、窗口、热键、剪贴板、字体等平台能力全部由宿主层
//! 注入，core 只负责与平台无关的截图编辑语义。
//!
//! ```text
//!  宿主抓屏 ──> Frame ──> Selection ──> AnnotationLayer ──> render() ──> RGBA
//!                 │              │              │
//!          ScreenLayout   AmplifierView   History<Vec<Shape>>
//! ```

use std::fmt;

pub mod amplifier;
pub mod annotation;
pub mod display;
pub mod frame;
pub mod geometry;
pub mod history;
pub mod mosaic;
pub mod render;
pub mod selection;
pub mod window_pick;

pub use amplifier::{coordinate_text, sample as sample_amplifier, AmplifierConfig, AmplifierView};
pub use annotation::{AnnotationLayer, ArrowStyle, Draft, Shape, Style, Tool};
pub use display::{DisplayTile, ScreenLayout};
pub use frame::{Frame, Rgba};
pub use geometry::{CanvasMap, DisplayInfo, Handle, Point, Rect, ScaleFactor};
pub use history::History;
pub use mosaic::{dedup, Cell, MosaicGrid, MosaicLevel};
pub use render::{render, render_into, NoopTextRasterizer, TextRasterizer};
pub use selection::{Phase, Selection};
pub use window_pick::{
    candidates_at, maybe_snap_to_window, smallest_window_at, snap_expand, switch_level,
};

pub const VERSION: &str = "1.0.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreError {
    FrameLength { expected: usize, actual: usize },
    FrameTooLarge { width: u32, height: u32 },
    EmptySelection,
    InvalidToolCode(i32),
    OutOfBounds(Point),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::FrameLength { expected, actual } => write!(
                f,
                "RGBA buffer length mismatch: expected {expected} bytes, got {actual}"
            ),
            CoreError::FrameTooLarge { width, height } => {
                write!(f, "frame {width}x{height} is too large")
            }
            CoreError::EmptySelection => write!(f, "no active selection"),
            CoreError::InvalidToolCode(c) => write!(f, "unknown tool code {c}"),
            CoreError::OutOfBounds(p) => {
                write!(f, "point ({},{}) is outside the canvas", p.x, p.y)
            }
        }
    }
}

impl std::error::Error for CoreError {}

/// 一次完整截图会话的「编辑态」聚合，供 FFI / 宿主直接复用。
#[derive(Clone, Debug)]
pub struct Session {
    pub frame: Frame,
    pub selection: Selection,
    pub layer: AnnotationLayer,
    pub history: History<Vec<Shape>>,
    pub tool: Tool,
    pub style: Style,
    pub grid: MosaicGrid,
    pub mosaic_level: MosaicLevel,
    pub draft: Option<Draft>,
    pub last_pointer: Point,
    /// 序号标注的自动递增计数器（每次落笔 +1）
    pub next_number: u32,
}

impl Session {
    pub fn new(frame: Frame) -> Self {
        let bounds = Rect::from_xywh(0, 0, frame.width as i32, frame.height as i32);
        let grid = MosaicGrid::default();
        let mut style = Style::default();
        style.mosaic_block = grid.block;
        Self {
            frame,
            selection: Selection::new(bounds),
            layer: AnnotationLayer::new(),
            history: History::default(),
            tool: Tool::Select,
            style,
            grid,
            mosaic_level: MosaicLevel::Medium,
            draft: None,
            last_pointer: Point::ZERO,
            next_number: 1,
        }
    }

    /// 重新抓屏：换上新帧并把「一次截图会话」的状态清干净。
    ///
    /// 必须与 [`Session::new`] 保持一致，尤其是 `selection.bounds` 要跟着新帧
    /// 尺寸走、`tool` 要回到 [`Tool::Select`]。否则第二次起框选会被旧边界裁切、
    /// 或被残留的绘制工具当成画标注，表现得和第一次不一样。
    pub fn reset_frame(&mut self, frame: Frame) {
        let bounds = Rect::from_xywh(0, 0, frame.width as i32, frame.height as i32);
        self.frame = frame;
        self.selection = Selection::new(bounds);
        self.layer.clear();
        self.history.clear();
        self.tool = Tool::Select;
        self.draft = None;
        self.last_pointer = Point::ZERO;
        self.next_number = 1;
    }

    pub fn active_rect(&self) -> Rect {
        if self.selection.is_active() {
            self.selection.rect
        } else {
            self.selection.bounds()
        }
    }

    // ------------------------------------------------------------------ 历史

    pub fn checkpoint(&mut self) {
        self.history.commit(self.layer.snapshot());
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo(self.layer.snapshot()) {
            Some(s) => {
                self.layer.restore(s);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo(self.layer.snapshot()) {
            Some(s) => {
                self.layer.restore(s);
                true
            }
            None => false,
        }
    }

    pub fn clear_annotations(&mut self) {
        self.checkpoint();
        self.layer.clear();
        self.next_number = 1;
    }

    pub fn cancel(&mut self) {
        self.draft = None;
        self.selection.cancel();
    }

    // ------------------------------------------------------------------ 样式

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.draft = None;
    }

    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    pub fn set_arrow_style(&mut self, style: ArrowStyle) {
        self.style.arrow_style = style;
    }

    /// 滚轮调笔宽（Flameshot 习惯）。delta>0 变粗。
    pub fn adjust_brush(&mut self, delta: i32) {
        let w = self.style.width as i32 + delta;
        self.style.width = w.clamp(1, 64) as u32;
    }

    pub fn set_mosaic_level(&mut self, level: MosaicLevel) {
        self.mosaic_level = level;
        self.grid = MosaicGrid::for_level(level);
        self.style.mosaic_block = self.grid.block;
    }

    // ------------------------------------------------------------------ 选区

    /// Ctrl+A：全屏选中。
    pub fn select_all(&mut self) {
        let bounds = self.selection.bounds();
        self.selection.set_rect(bounds);
    }

    /// 方向键像素级微调（Flameshot 习惯）。
    pub fn nudge(&mut self, dx: i32, dy: i32) {
        if !self.selection.is_active() {
            return;
        }
        let moved = self.selection.rect.translate(dx, dy);
        // set_rect 内部是「与 bounds 求交」，直接传越界矩形会把选区削小。
        // 微调应保持尺寸：把整个矩形推回边界内再交给 set_rect。
        let b = self.selection.bounds();
        let w = moved.width().min(b.width());
        let h = moved.height().min(b.height());
        let x = moved.min.x.clamp(b.min.x, (b.max.x - w).max(b.min.x));
        let y = moved.min.y.clamp(b.min.y, (b.max.y - h).max(b.min.y));
        self.selection.set_rect(Rect::from_xywh(x, y, w, h));
    }

    /// 窗口自动校准。
    pub fn snap_window(&mut self, windows: &[Rect], cursor: Point) -> bool {
        match smallest_window_at(windows, cursor) {
            Some(r) => {
                self.selection.set_rect(r);
                true
            }
            None => false,
        }
    }

    /// 滚轮切换窗口元素层级（PixPin 习惯）。
    pub fn switch_window_level(&mut self, windows: &[Rect], cursor: Point, delta: i32) -> bool {
        match switch_level(windows, cursor, Some(self.selection.rect), delta) {
            Some(r) => {
                self.selection.set_rect(r);
                true
            }
            None => false,
        }
    }

    // ------------------------------------------------------------------ 取色

    pub fn pick_color(&self, p: Point) -> Rgba {
        self.frame.pixel(p.x, p.y).unwrap_or(Rgba::TRANSPARENT)
    }

    pub fn color_hex_at(&self, p: Point) -> String {
        self.pick_color(p).to_hex()
    }

    // ------------------------------------------------------------------ 交互

    /// `text` 只在 Tool::Text / 双击编辑时传入。
    pub fn on_press(&mut self, p: Point, text: Option<String>) -> bool {
        self.last_pointer = p;
        if !self.tool.is_drawing() || !self.selection.is_active() {
            return self.selection.on_press(p);
        }
        let local = self.selection.rect.local(p);
        if self.tool == Tool::Eraser {
            self.checkpoint();
            let _ = self.layer.erase_at(local, self.style.width.max(6));
            return false;
        }
        let draft = Draft::start(self.tool, local, self.grid, &self.style, self.next_number);
        if self.tool.is_click_only() {
            if self.tool == Tool::Number {
                self.next_number += 1;
            }
            if let Some(d) = draft {
                self.commit_draft(d, text);
            }
            self.draft = None;
        } else {
            self.draft = draft;
        }
        false
    }

    pub fn on_move(&mut self, p: Point) {
        if let Some(d) = self.draft.as_mut() {
            let rect = self.selection.rect;
            let from = rect.local(self.last_pointer);
            let to = rect.local(p);
            d.update_segment(from, to, self.grid);
        } else {
            self.selection.on_move(p);
        }
        self.last_pointer = p;
    }

    pub fn on_release(&mut self) {
        if let Some(d) = self.draft.take() {
            self.commit_draft(d, None);
        } else {
            self.selection.on_release();
        }
    }

    fn commit_draft(&mut self, draft: Draft, text: Option<String>) {
        if let Some(shape) = draft.finish(&self.style, text, self.grid) {
            // 零尺寸草稿不入栈，避免 Ctrl+Z 出现「空气步骤」
            let empty = match &shape {
                Shape::Rectangle { rect, .. }
                | Shape::Ellipse { rect, .. }
                | Shape::Blur { rect, .. } => (*rect).is_empty(),
                Shape::Arrow { from, to, .. } | Shape::Line { from, to, .. } => from == to,
                _ => false,
            };
            if empty {
                return;
            }
            self.checkpoint();
            self.layer.push(shape);
        }
    }

    /// 双击文字标注重新编辑（QQ 截图习惯）。返回是否命中并替换。
    pub fn edit_text_at(&mut self, p: Point, new_content: &str) -> bool {
        if !self.selection.is_active() {
            return false;
        }
        let local = self.selection.rect.local(p);
        let Some(index) = self.layer.shape_at(local, 8) else {
            return false;
        };
        let Some(shape) = self.layer.shapes().get(index).cloned() else {
            return false;
        };
        let Shape::Text {
            anchor,
            color,
            size,
            ..
        } = shape
        else {
            return false;
        };
        self.checkpoint();
        self.layer.replace(
            index,
            Shape::Text {
                anchor,
                content: new_content.to_string(),
                color,
                size,
            },
        );
        true
    }

    pub fn existing_text_at(&self, p: Point) -> Option<String> {
        if !self.selection.is_active() {
            return None;
        }
        let local = self.selection.rect.local(p);
        let index = self.layer.shape_at(local, 8)?;
        match self.layer.shapes().get(index) {
            Some(Shape::Text { content, .. }) => Some(content.clone()),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ 输出

    pub fn render_result(&self, text: &dyn TextRasterizer) -> Result<Frame, CoreError> {
        let rect = self.selection.rect;
        if rect.is_empty() {
            return Err(CoreError::EmptySelection);
        }
        Ok(render(&self.frame, rect, self.layer.shapes(), text))
    }

    /// 与 `render_result` 相同，但把结果写入调用方复用的缓冲。
    pub fn render_result_into(
        &self,
        text: &dyn TextRasterizer,
        out: &mut Frame,
    ) -> Result<(), CoreError> {
        let rect = self.selection.rect;
        if rect.is_empty() {
            return Err(CoreError::EmptySelection);
        }
        render_into(out, &self.frame, rect, self.layer.shapes(), text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(Frame::filled(100, 100, Rgba::WHITE))
    }

    #[test]
    fn session_draw_undo_redo_end_to_end() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(10, 10, 60, 60));
        s.tool = Tool::Rectangle;
        s.on_press(Point::new(20, 20), None);
        s.on_move(Point::new(50, 40));
        s.on_release();
        assert_eq!(s.layer.len(), 1);
        assert!(s.undo());
        assert_eq!(s.layer.len(), 0);
        assert!(s.redo());
        assert_eq!(s.layer.len(), 1);
        let out = s.render_result(&NoopTextRasterizer).unwrap();
        assert_eq!((out.width, out.height), (60, 60));
    }

    #[test]
    fn number_tool_auto_increments() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(0, 0, 100, 100));
        s.set_tool(Tool::Number);
        s.on_press(Point::new(10, 10), None);
        s.on_press(Point::new(30, 10), None);
        assert_eq!(s.layer.len(), 2);
        assert_eq!(s.next_number, 3);
        match (&s.layer.shapes()[0], &s.layer.shapes()[1]) {
            (Shape::Number { value: a, .. }, Shape::Number { value: b, .. }) => {
                assert_eq!((*a, *b), (1, 2));
            }
            _ => panic!("expected numbers"),
        }
    }

    #[test]
    fn text_can_be_edited_by_double_click() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(0, 0, 100, 100));
        s.set_tool(Tool::Text);
        s.on_press(Point::new(10, 10), Some("旧文字".into()));
        assert_eq!(
            s.existing_text_at(Point::new(14, 14)),
            Some("旧文字".into())
        );
        assert!(s.edit_text_at(Point::new(14, 14), "新文字"));
        assert_eq!(
            s.existing_text_at(Point::new(14, 14)),
            Some("新文字".into())
        );
        assert!(s.undo()); // 撤销这次编辑
        assert_eq!(
            s.existing_text_at(Point::new(14, 14)),
            Some("旧文字".into())
        );
    }

    #[test]
    fn clear_resets_number_sequence_and_is_undoable() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(0, 0, 100, 100));
        s.set_tool(Tool::Number);
        s.on_press(Point::new(5, 5), None);
        s.clear_annotations();
        assert_eq!(s.next_number, 1);
        assert!(s.undo());
        assert_eq!(s.layer.len(), 1);
    }

    #[test]
    fn select_all_nudge_and_brush_limits() {
        let mut s = session();
        s.select_all();
        assert_eq!(s.selection.rect, Rect::from_xywh(0, 0, 100, 100));
        s.nudge(1, 1);
        // 已经贴边，clamp 后仍在画布内
        assert_eq!(s.selection.rect.width(), 100);
        for _ in 0..100 {
            s.adjust_brush(1);
        }
        assert_eq!(s.style.width, 64);
        for _ in 0..100 {
            s.adjust_brush(-1);
        }
        assert_eq!(s.style.width, 1);
    }

    #[test]
    fn mosaic_level_changes_grid() {
        let mut s = session();
        s.set_mosaic_level(MosaicLevel::Coarse);
        assert_eq!(s.grid.block, 20);
        assert_eq!(s.style.mosaic_block, 20);
        s.set_mosaic_level(MosaicLevel::Fine);
        assert_eq!(s.grid.block, 6);
    }

    #[test]
    fn window_snap_and_level_switch() {
        let mut s = session();
        let windows = [
            Rect::from_xywh(0, 0, 100, 100),
            Rect::from_xywh(10, 10, 40, 40),
        ];
        assert!(s.snap_window(&windows, Point::new(20, 20)));
        assert_eq!(s.selection.rect, windows[1]);
        assert!(s.switch_window_level(&windows, Point::new(20, 20), 1));
        assert_eq!(s.selection.rect, windows[0]);
    }

    #[test]
    fn color_hex_and_rgb_text() {
        let mut s = session();
        s.frame.set_pixel(7, 9, Rgba::WECHAT_RED);
        assert_eq!(s.color_hex_at(Point::new(7, 9)), "#FA5151");
        assert_eq!(
            s.pick_color(Point::new(7, 9)).to_rgb_text(),
            "RGB:(250,81,81)"
        );
    }

    #[test]
    fn zero_size_rectangle_is_not_committed() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(0, 0, 50, 50));
        s.set_tool(Tool::Rectangle);
        s.on_press(Point::new(5, 5), None);
        s.on_release();
        assert_eq!(s.layer.len(), 0);
        assert!(!s.history.can_undo());
    }

    #[test]
    fn render_without_selection_is_an_error() {
        let s = session();
        assert!(matches!(
            s.render_result(&NoopTextRasterizer),
            Err(CoreError::EmptySelection)
        ));
    }

    #[test]
    fn cancel_resets_selection_and_draft() {
        let mut s = session();
        s.selection.set_rect(Rect::from_xywh(1, 1, 20, 20));
        s.set_tool(Tool::Freehand);
        s.on_press(Point::new(2, 2), None);
        assert!(s.draft.is_some());
        s.cancel();
        assert!(!s.selection.is_active());
        assert!(s.draft.is_none());
    }

    #[test]
    fn reset_frame_matches_new_session_for_fresh_selection() {
        // 模拟「第一次截屏用过绘制工具、画过标注」，然后重新抓一张不同尺寸的图
        let mut s = Session::new(Frame::filled(100, 100, Rgba::WHITE));
        s.selection.set_rect(Rect::from_xywh(10, 10, 60, 60));
        s.set_tool(Tool::Rectangle);
        s.on_press(Point::new(20, 20), None);
        s.on_move(Point::new(50, 40));
        s.on_release();
        assert_eq!(s.layer.len(), 1);

        // 重新抓屏：新帧 200x150，与 Session::new(同尺寸) 等价
        s.reset_frame(Frame::filled(200, 150, Rgba::WHITE));
        let fresh = Session::new(Frame::filled(200, 150, Rgba::WHITE));

        assert_eq!(s.selection.bounds(), fresh.selection.bounds());
        assert_eq!(s.selection.bounds(), Rect::from_xywh(0, 0, 200, 150));
        assert!(!s.selection.is_active());
        assert_eq!(s.tool, Tool::Select);
        assert!(s.draft.is_none());
        assert_eq!(s.layer.len(), 0);

        // 关键：能像第一次那样拖一个自定义尺寸的选区，不被旧边界裁切
        assert!(s.on_press(Point::new(20, 30), None));
        s.on_move(Point::new(180, 140));
        s.on_release();
        assert_eq!(s.selection.rect, Rect::from_xywh(20, 30, 160, 110));
    }
}
