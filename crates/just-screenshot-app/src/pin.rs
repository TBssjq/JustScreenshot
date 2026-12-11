//! 贴图（Pin）窗口：Snipaste / PixPin 的招牌能力。
//!
//! 用 egui 的 immediate 多视口实现多个独立置顶无边框小窗：拖动、滚轮缩放、
//! 鼠标穿透、复制原图、关闭。预览与导出用的是同一个 `render()` 结果。

use egui::{
    Color32, Context, Pos2, Rect as ERect, StrokeKind, TextureHandle, ViewportBuilder,
    ViewportCommand, ViewportId,
};
use std::cell::RefCell;
use std::rc::Rc;

use crate::ui::Theme;

pub struct PinWindow {
    pub id: u64,
    pub title: String,
    pub texture: Option<TextureHandle>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub passthrough: bool,
    pub visible: bool,
    pub frame_rgba: Vec<u8>,
}

impl PinWindow {
    pub fn new(id: u64, width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            id,
            title: format!("OE 贴图 #{id}"),
            texture: None,
            width,
            height,
            scale: 1.0,
            passthrough: false,
            visible: true,
            frame_rgba: rgba,
        }
    }

    pub fn display_size(&self) -> egui::Vec2 {
        egui::vec2(
            (self.width as f32 * self.scale).max(48.0),
            (self.height as f32 * self.scale).max(32.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinAction {
    Close(u64),
    Copy(u64),
    TogglePassthrough(u64),
    Scale(u64, f32),
}

pub fn render(ctx: &Context, pins: &mut [PinWindow], t: &Theme) -> Vec<PinAction> {
    let actions: Rc<RefCell<Vec<PinAction>>> = Rc::new(RefCell::new(Vec::new()));
    for pin in pins.iter() {
        if !pin.visible {
            continue;
        }
        let id = pin.id;
        let title = pin.title.clone();
        let tex = pin.texture.clone();
        let size = pin.display_size();
        let passthrough = pin.passthrough;
        let acts = actions.clone();
        let border = t.accent;

        // 版本提示：若 egui 0.35 没有 with_mouse_passthrough，删掉这一行即可，
        // 其余行为不受影响。
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_decorations(false)
            .with_always_on_top()
            .with_transparent(true)
            .with_resizable(true)
            .with_inner_size([size.x + 12.0, size.y + 40.0])
            .with_mouse_passthrough(passthrough);

        ctx.show_viewport_immediate(ViewportId::from_hash_of(id), builder, move |ctx, _class| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let hovered = ui.input(|i| i.pointer.hover_pos().is_some());
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                if wheel.abs() > 0.1 {
                    acts.borrow_mut()
                        .push(PinAction::Scale(id, wheel.signum() * 0.1));
                }

                if hovered && !passthrough {
                    ui.horizontal(|ui| {
                        if ui.small_button("X").on_hover_text("关闭").clicked() {
                            acts.borrow_mut().push(PinAction::Close(id));
                        }
                        if ui.small_button("C").on_hover_text("复制原图").clicked() {
                            acts.borrow_mut().push(PinAction::Copy(id));
                        }
                        if ui.small_button("P").on_hover_text("鼠标穿透").clicked() {
                            acts.borrow_mut().push(PinAction::TogglePassthrough(id));
                        }
                        if ui.small_button("-").on_hover_text("缩小").clicked() {
                            acts.borrow_mut().push(PinAction::Scale(id, -0.1));
                        }
                        if ui.small_button("+").on_hover_text("放大").clicked() {
                            acts.borrow_mut().push(PinAction::Scale(id, 0.1));
                        }
                    });
                }

                if let Some(tex) = &tex {
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
                    if resp.drag_started() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    let uv = ERect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
                    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                    ui.painter().rect_stroke(
                        rect,
                        crate::ui::cr(0),
                        egui::Stroke::new(1.0, border),
                        StrokeKind::Middle,
                    );
                }
            });
        });
    }
    let result = std::mem::take(&mut *actions.borrow_mut());
    result
}

pub fn apply(pins: &mut Vec<PinWindow>, actions: Vec<PinAction>) {
    for action in actions {
        match action {
            PinAction::Close(id) => {
                if let Some(p) = pins.iter_mut().find(|p| p.id == id) {
                    p.visible = false;
                }
            }
            PinAction::TogglePassthrough(id) => {
                if let Some(p) = pins.iter_mut().find(|p| p.id == id) {
                    p.passthrough = !p.passthrough;
                }
            }
            PinAction::Scale(id, delta) => {
                if let Some(p) = pins.iter_mut().find(|p| p.id == id) {
                    p.scale = (p.scale + delta).clamp(0.2, 4.0);
                }
            }
            PinAction::Copy(_) => {}
        }
    }
    pins.retain(|p| p.visible);
}
