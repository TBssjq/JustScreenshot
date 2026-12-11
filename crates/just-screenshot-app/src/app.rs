//! 全屏覆盖层应用：自由框选 + 12 种标注 + 微信风格 UI + 完整交互。
//!
//! 对齐主流截图工具的成熟体验：全屏遮罩、右键取消、复制到剪贴板、保存图片，
//! 以及滚轮调粗细、序号、贴图、取色、方向键微调等交互。

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, ColorImage, FontId, Id, LayerId, Order, Pos2, Rect as ERect, Stroke,
    StrokeKind, TextureHandle, TextureOptions, UiBuilder,
};
use just_screenshot_core::*;

use crate::capture::Desktop;
use crate::config::Config;
use crate::hotkey::{HotkeyAction, Hotkeys};
use crate::ipc::SingleInstance;
use crate::pin::{PinAction, PinWindow};
use crate::tray::{Tray, TrayAction};
use crate::ui::{icon_button, panel, ButtonResult, Icon, Theme};
use crate::{capture, clipboard, export, pin, settings, text::SystemFontText};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Finish {
    Copy,
    Save,
    Pin,
    Close,
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // Settings / About / CloseAbout 由托盘与关于视口直接处理
enum UiAction {
    Tool(Tool),
    Undo,
    Redo,
    Clear,
    Copy,
    Save,
    Pin,
    Close,
    Done,
    Color(String),
    Width(u32),
    MosaicLevel(usize),
    ArrowStyle(ArrowStyle),
    Settings,
    About,
    ToggleOptions,
    CommitText,
    CloseAbout,
}

#[derive(Clone, Debug)]
struct TextEdit {
    anchor: Point,
    buffer: String,
    edit_existing: bool,
}

pub struct ScreenshotApp {
    desktop: Desktop,
    session: Session,
    font: SystemFontText,
    config: Config,
    settings_draft: Rc<RefCell<Config>>,
    theme: Theme,
    hotkeys: Option<Hotkeys>,
    tray: Option<Tray>,
    ipc: Option<SingleInstance>,

    pins: Vec<PinWindow>,
    next_pin_id: u64,

    screen_tex: Option<TextureHandle>,
    edit_tex: Option<TextureHandle>,
    amp_tex: Option<TextureHandle>,
    edit_dirty: bool,
    /// 最近一次编辑预览的像素；复用同一块 Vec，避免每次编辑重新分配整帧。
    edit_frame: Frame,

    /// 画布物理坐标下的窗口矩形与标题（窗口自动校准 / 滚轮切层级）
    windows: Vec<(Rect, String)>,
    last_amp: Option<AmplifierView>,
    text_edit: Option<TextEdit>,
    last_tool: Tool,

    status: String,
    hidden: bool,
    quit: bool,
    show_settings: bool,
    show_about: bool,
    show_options: bool,
    hex_input: String,
    last_click: Option<(Instant, Pos2)>,
}

impl ScreenshotApp {
    pub fn new(
        _cc: &eframe::CreationContext<'_>,
        mut desktop: Desktop,
        config: Config,
        hotkeys: Option<Hotkeys>,
        tray: Option<Tray>,
        ipc: Option<SingleInstance>,
    ) -> anyhow::Result<Self> {
        let frame = std::mem::take(&mut desktop.frame);
        let windows = capture::enumerate_windows(&desktop.layout);
        let mut session = Session::new(frame);
        // 应用配置
        if let Some(c) = Rgba::from_hex(&config.color_hex) {
            session.style.color = c;
        }
        session.style.width = config.brush_width.clamp(1, 64);
        session.set_mosaic_level(MosaicLevel::from_index(config.mosaic_level as usize));

        Ok(Self {
            desktop,
            session,
            font: SystemFontText::load(),
            settings_draft: Rc::new(RefCell::new(config.clone())),
            theme: Theme::from_config(&config),
            hotkeys,
            tray,
            ipc,
            pins: Vec::new(),
            next_pin_id: 1,
            screen_tex: None,
            edit_tex: None,
            amp_tex: None,
            edit_dirty: true,
            edit_frame: Frame::new(0, 0),
            windows,
            last_amp: None,
            text_edit: None,
            last_tool: Tool::Select,
            status: config.tr("ready").to_string(),
            hidden: false,
            quit: false,
            show_settings: false,
            show_about: false,
            show_options: false,
            hex_input: config.color_hex.clone(),
            last_click: None,
            config,
        })
    }

    // ------------------------------------------------------------------ 纹理

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.screen_tex.is_none() {
            let f = &self.session.frame;
            let img = ColorImage::from_rgba_unmultiplied(
                [f.width as usize, f.height as usize],
                f.as_bytes(),
            );
            self.screen_tex =
                Some(ctx.load_texture("just-screenshot-screen", img, TextureOptions::default()));
        }
        if self.edit_dirty {
            if self
                .session
                .render_result_into(&self.font, &mut self.edit_frame)
                .is_ok()
            {
                let img = ColorImage::from_rgba_unmultiplied(
                    [
                        self.edit_frame.width as usize,
                        self.edit_frame.height as usize,
                    ],
                    self.edit_frame.as_bytes(),
                );
                match self.edit_tex.as_mut() {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => {
                        self.edit_tex = Some(ctx.load_texture(
                            "just-screenshot-edit",
                            img,
                            TextureOptions::LINEAR,
                        ))
                    }
                }
            } else {
                // 空选区等错误：丢弃旧缓存，finish 时会重新报错而不是复制旧图。
                self.edit_frame = Frame::new(0, 0);
            }
            self.edit_dirty = false;
        }
        self.ensure_pin_textures(ctx);
    }

    /// 贴图纹理可能在没有主视口时创建（创建后立即隐藏），所以独立成可主动调用的路径。
    fn ensure_pin_textures(&mut self, ctx: &egui::Context) {
        for p in &mut self.pins {
            if p.texture.is_none() {
                let img = ColorImage::from_rgba_unmultiplied(
                    [p.width as usize, p.height as usize],
                    &p.frame_rgba,
                );
                p.texture = Some(ctx.load_texture(
                    format!("just-screenshot-pin-{}", p.id),
                    img,
                    TextureOptions::LINEAR,
                ));
            }
        }
    }

    fn upload_amp_texture(&mut self, ctx: &egui::Context, amp: &AmplifierView) {
        let f = &amp.zoomed;
        let img =
            ColorImage::from_rgba_unmultiplied([f.width as usize, f.height as usize], f.as_bytes());
        match self.amp_tex.clone() {
            Some(mut t) => t.set(img, TextureOptions::NEAREST),
            None => {
                self.amp_tex =
                    Some(ctx.load_texture("just-screenshot-amp", img, TextureOptions::NEAREST))
            }
        }
    }

    // ------------------------------------------------------------------ 外部事件

    fn poll_external(&mut self, ctx: &egui::Context) {
        let mut acts: Vec<HotkeyAction> = Vec::new();
        if let Some(h) = &self.hotkeys {
            acts.extend(h.poll());
        }
        if let Some(t) = &self.tray {
            for a in t.poll() {
                match a {
                    TrayAction::Capture => acts.push(HotkeyAction::Capture),
                    TrayAction::Pin => acts.push(HotkeyAction::Pin),
                    TrayAction::Settings => self.open_settings(),
                    TrayAction::About => self.show_about = true,
                    TrayAction::Quit => self.quit = true,
                }
            }
        }
        if self.ipc.as_ref().is_some_and(|i| i.poll()) {
            acts.push(HotkeyAction::Capture);
        }
        for a in acts {
            match a {
                HotkeyAction::Capture => self.recapture(ctx),
                HotkeyAction::Pin => {
                    if self.hidden {
                        self.recapture(ctx);
                    } else {
                        self.finish(ctx, Finish::Pin);
                    }
                }
                HotkeyAction::Color => self.copy_color_at_pointer(),
            }
        }
    }

    fn open_settings(&mut self) {
        *self.settings_draft.borrow_mut() = self.config.clone();
        self.show_settings = true;
    }

    fn recapture(&mut self, ctx: &egui::Context) {
        match capture::grab_virtual_desktop() {
            Ok(mut d) => {
                // 与 Session::new 一致地清空一次截图会话的状态（含 selection.bounds
                // 与 tool），保证重新截屏后能像第一次那样在任意位置自由框选。
                self.session.reset_frame(std::mem::take(&mut d.frame));
                self.desktop = d;
                self.windows = capture::enumerate_windows(&self.desktop.layout);
                self.screen_tex = None;
                self.edit_tex = None;
                self.edit_frame = Frame::new(0, 0);
                self.edit_dirty = true;
                self.last_amp = None;
                self.amp_tex = None;
                self.text_edit = None;
                self.last_tool = Tool::Select;
                self.show_options = false;
                self.hidden = false;
                self.status = self.config.tr("recaptured").to_string();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.request_repaint();
            }
            Err(e) => self.status = format!("重新抓屏失败：{e}"),
        }
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        self.status = self.config.tr("hidden").to_string();
        // 必须真正隐藏窗口：实测这台机器上 eframe 的「透明 + 鼠标穿透」并不能
        // 透出桌面（清屏色是混到白色窗口背景上的），若窗口还留在屏幕上，
        // 隐藏态会盖满默认清屏灰/白，看起来就是「整屏发灰」。
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        ctx.request_repaint_after(Duration::from_millis(150));
    }

    fn copy_color_at_pointer(&mut self) {
        let p = self
            .last_amp
            .as_ref()
            .map(|a| a.cursor)
            .unwrap_or(Point::ZERO);
        let hex = self.session.color_hex_at(p);
        match clipboard::copy_text(&hex) {
            Ok(()) => self.status = format!("{} {hex}", self.config.tr("color_copied")),
            Err(e) => self.status = e.to_string(),
        }
    }

    // ------------------------------------------------------------------ 结果输出

    fn finish(&mut self, ctx: &egui::Context, how: Finish) {
        if how == Finish::Close {
            self.hide(ctx);
            return;
        }
        // 预览刚渲染过的像素直接复用；只有编辑后又需要输出时才重渲一次。
        if self.edit_dirty || self.edit_frame.is_empty() {
            if let Err(e) = self
                .session
                .render_result_into(&self.font, &mut self.edit_frame)
            {
                self.status = e.to_string();
                return;
            }
            self.edit_dirty = false;
        }
        let result: anyhow::Result<String> = match how {
            Finish::Copy => {
                clipboard::copy_rgba(&self.edit_frame).map(|_| self.config.tr("copied").to_string())
            }
            Finish::Save => export::save(&self.edit_frame, &self.config)
                .map(|p| format!("{} {}", self.config.tr("saved"), p.display())),
            Finish::Pin => {
                let id = self.next_pin_id;
                self.next_pin_id += 1;
                let frame = std::mem::take(&mut self.edit_frame);
                self.edit_dirty = true;
                self.pins
                    .push(PinWindow::new(id, frame.width, frame.height, frame.data));
                self.ensure_pin_textures(ctx);
                Ok("贴图已创建".into())
            }
            Finish::Close => return,
        };
        match result {
            Ok(msg) => {
                self.status = msg;
                self.hide(ctx);
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    // ------------------------------------------------------------------ 输入

    fn handle_input(&mut self, ctx: &egui::Context, i: Input) {
        // 纹理铺满 content_rect，所有 UI 点 → 物理像素 都走这个换算
        let map = CanvasMap::new(ctx, &self.session.frame);
        // 1) 退出 / 取消
        if i.escape {
            if self.text_edit.take().is_some() {
                self.edit_dirty = true;
            } else if self.session.selection.is_active() {
                self.session.cancel();
                self.status = self.config.tr("cancelled").to_string();
                self.edit_dirty = true;
            } else {
                self.hide(ctx);
            }
            return;
        }
        if i.secondary {
            if self.session.selection.is_active() {
                self.session.cancel();
                self.status = self.config.tr("cancelled").to_string();
                self.edit_dirty = true;
            } else {
                self.hide(ctx);
            }
            return;
        }

        // 2) 文字输入提交 / 换行
        if let Some(st) = self.text_edit.as_mut() {
            if i.enter && i.shift {
                st.buffer.push('\n');
                return;
            }
            if i.enter {
                self.commit_text_edit();
                return;
            }
        } else if i.enter && self.session.selection.is_active() {
            self.finish(ctx, Finish::Copy);
            return;
        }

        // 3) 编辑快捷键
        if i.ctrl_a {
            self.session.select_all();
            self.edit_dirty = true;
            return;
        }
        if i.ctrl_z || i.backspace {
            if self.session.undo() {
                self.edit_dirty = true;
            }
            return;
        }
        if i.ctrl_y {
            if self.session.redo() {
                self.edit_dirty = true;
            }
            return;
        }
        if i.ctrl_s {
            self.finish(ctx, Finish::Save);
            return;
        }
        if i.ctrl_c {
            if self.session.selection.is_active() {
                self.finish(ctx, Finish::Copy);
            } else {
                self.copy_color_at_pointer();
            }
            return;
        }
        if i.key_c && !self.session.selection.is_active() {
            self.copy_color_at_pointer();
            return;
        }
        if i.arrows != (0, 0) {
            let step = if i.shift { 10 } else { 1 };
            self.session.nudge(i.arrows.0 * step, i.arrows.1 * step);
            self.edit_dirty = true;
        }
        if i.wheel.abs() > 0.1 {
            let d = i.wheel.signum() as i32;
            if !self.session.selection.is_active() && !self.windows.is_empty() {
                if let Some(p) = i.hover {
                    let phys = map.to_physical(p.x, p.y);
                    let rects: Vec<Rect> = self.windows.iter().map(|(r, _)| *r).collect();
                    self.session.switch_window_level(&rects, phys, d);
                    self.edit_dirty = true;
                }
            } else {
                self.session.adjust_brush(d);
                self.config.brush_width = self.session.style.width;
            }
        }
        if let Some(t) = i.tool_key {
            self.last_tool = t;
            self.session.set_tool(t);
        }
        if let Some(s) = i.arrow_style {
            self.session.set_arrow_style(s);
        }

        // 4) 双击已有文字 → 重新编辑
        if let Some(p) = i.double_click {
            let phys = map.to_physical(p.x, p.y);
            if let Some(content) = self.session.existing_text_at(phys) {
                self.text_edit = Some(TextEdit {
                    anchor: phys,
                    buffer: content,
                    edit_existing: true,
                });
                return;
            }
        }

        // 5) 指针 → 选区 / 标注
        if let Some(p) = i.hover {
            let phys = map.to_physical(p.x, p.y);

            // 放大取色器始终跟随指针（采样的是截图内容，与是否悬停在 UI 上无关）
            if self.last_amp.as_ref().map(|a| a.cursor) != Some(phys) {
                let amp = sample_amplifier(
                    &self.session.frame,
                    phys,
                    Some(self.session.selection.rect),
                    &AmplifierConfig::default(),
                );
                self.upload_amp_texture(ctx, &amp);
                self.last_amp = Some(amp);
            }

            // 指针落在 egui 控件（工具栏 / 选项面板 / 文字输入框）上时，
            // 不能把这次按下当成画布交互：否则点不到「取消 / 确定」，
            // 点文字输入框还会把正在编辑的草稿替换成新的空草稿。
            let over_widget = self.text_edit.is_some() || ctx.is_pointer_over_egui();
            // 已经开始的画布交互（拖选区 / 画笔 / 马赛克）要继续走完 move/release，
            // 即使指针中途划到工具栏上也不能断掉。
            let canvas_active =
                self.session.draft.is_some() || self.session.selection.phase == Phase::Dragging;

            if i.pressed {
                if over_widget {
                    // 交给 egui 控件处理，画布不响应
                } else if self.session.tool == Tool::Text && self.session.selection.is_active() {
                    self.text_edit = Some(TextEdit {
                        anchor: phys,
                        buffer: String::new(),
                        edit_existing: false,
                    });
                } else {
                    self.session.on_press(phys, None);
                    self.edit_dirty = true;
                }
            } else if i.released {
                if canvas_active {
                    // 单击（几乎没拖动）时尝试窗口自动校准
                    let was_dragging = self.session.selection.phase == Phase::Dragging;
                    self.session.on_release();
                    if was_dragging
                        && self.session.selection.rect.area() < 64
                        && !self.windows.is_empty()
                    {
                        let rects: Vec<Rect> = self.windows.iter().map(|(r, _)| *r).collect();
                        self.session.snap_window(&rects, phys);
                    }
                    self.edit_dirty = true;
                }
            } else if canvas_active || !over_widget {
                self.session.on_move(phys);
            }
        }
    }

    fn commit_text_edit(&mut self) {
        let Some(st) = self.text_edit.take() else {
            return;
        };
        if st.buffer.trim().is_empty() {
            self.edit_dirty = true;
            return;
        }
        if st.edit_existing {
            self.session.edit_text_at(st.anchor, &st.buffer);
        } else {
            self.session.set_tool(Tool::Text);
            self.session.on_press(st.anchor, Some(st.buffer));
            self.session.set_tool(self.last_tool);
        }
        self.edit_dirty = true;
    }

    // ------------------------------------------------------------------ 绘制

    fn draw(&mut self, ctx: &egui::Context) {
        let t = self.theme.clone();
        let screen = ctx.content_rect();
        let map = CanvasMap::new(ctx, &self.session.frame);
        let painter = ctx.layer_painter(LayerId::new(
            Order::Background,
            Id::new("just-screenshot-overlay"),
        ));
        let uv = ERect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));

        if let Some(tex) = &self.screen_tex {
            painter.image(tex.id(), screen, uv, Color32::WHITE);
        }
        // 选区外遮罩（微信约 48% ≈ 122/255）
        painter.rect_filled(
            screen,
            crate::ui::cr(0),
            Color32::from_black_alpha(t.dim_alpha),
        );

        let sel = self.session.selection.rect;
        let sel_ui = if sel.is_empty() {
            None
        } else {
            let (x0, y0) = map.to_ui(sel.min);
            let (x1, y1) = map.to_ui(sel.max);
            Some(ERect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)))
        };

        if let Some(r) = sel_ui {
            // 选区内恢复亮部 + 叠加标注预览（与导出同一管线）
            if let Some(tex) = &self.screen_tex {
                let w = self.session.frame.width.max(1) as f32;
                let h = self.session.frame.height.max(1) as f32;
                let sub_uv = ERect::from_min_max(
                    Pos2::new(sel.min.x as f32 / w, sel.min.y as f32 / h),
                    Pos2::new(sel.max.x as f32 / w, sel.max.y as f32 / h),
                );
                painter.image(tex.id(), r, sub_uv, Color32::WHITE);
            }
            if let Some(edit) = &self.edit_tex {
                painter.image(edit.id(), r, uv, Color32::WHITE);
            }
            // 2px 实心绿边框（微信 #00C375）
            painter.rect_stroke(
                r,
                crate::ui::cr(0),
                Stroke::new(2.0, t.accent),
                StrokeKind::Middle,
            );
            // 流动的白色蚂蚁线，提升精致感
            draw_marching_ants(&painter, r, ctx.cumulative_frame_nr() as f32 * 0.5);
            // 9×9 实心绿控制点
            for (_, hp) in sel.handles() {
                let (x, y) = map.to_ui(hp);
                painter.rect_filled(
                    ERect::from_center_size(Pos2::new(x, y), egui::vec2(9.0, 9.0)),
                    crate::ui::cr(0),
                    t.accent,
                );
            }
            // 尺寸标签：白字 + 轻黑阴影，浮在选区左上角
            let label = format!("{} x {}", sel.width(), sel.height());
            let lp = Pos2::new(r.left(), (r.top() - 22.0).max(4.0));
            painter.text(
                lp + egui::vec2(1.0, 1.0),
                Align2::LEFT_TOP,
                &label,
                FontId::proportional(12.5),
                Color32::from_black_alpha(170),
            );
            painter.text(
                lp,
                Align2::LEFT_TOP,
                &label,
                FontId::proportional(12.5),
                Color32::WHITE,
            );
        }

        // 放大取色器（对齐 122×90 / 30×22 / 青色十字准星 / 双层边框）
        if let Some(amp) = &self.last_amp {
            draw_amplifier(&painter, &t, amp, &map, &self.amp_tex);
        }

        // 状态胶囊 + 快捷键提示
        let status_rect = ERect::from_min_size(
            Pos2::new(12.0, 12.0),
            egui::vec2(
                (self.status.chars().count() as f32 * 7.2 + 20.0).min(screen.width() - 24.0),
                26.0,
            ),
        );
        crate::ui::capsule(&painter, status_rect, t.panel_bg);
        painter.text(
            status_rect.left_top() + egui::vec2(10.0, 13.0),
            Align2::LEFT_CENTER,
            &self.status,
            FontId::proportional(11.5),
            t.panel_text,
        );
        let hint = self.config.tr("hint_keys");
        painter.text(
            Pos2::new(screen.right() - 12.0, 16.0),
            Align2::RIGHT_TOP,
            hint,
            FontId::proportional(10.5),
            Color32::from_rgba_unmultiplied(255, 255, 255, 190),
        );

        // 工具栏 / 选项面板 / 文字输入框（都收集动作，闭包结束后再改状态）
        let mut actions: Vec<UiAction> = Vec::new();
        if let Some(r) = sel_ui {
            let pos = Pos2::new(
                r.left().max(8.0),
                (r.bottom() + 10.0).min(screen.bottom() - 56.0).max(8.0),
            );
            draw_toolbar(ctx, pos, &t, &self.config, &self.session, &mut actions);
            if self.show_options {
                draw_options(
                    ctx,
                    Pos2::new(
                        pos.x,
                        (pos.y + t.toolbar_h + 6.0).min(screen.bottom() - 190.0),
                    ),
                    &t,
                    &self.config,
                    &mut self.hex_input,
                    &self.session,
                    &mut actions,
                );
            }
        }
        let text_pos = self.text_edit.as_ref().map(|st| {
            let (x, y) = map.to_ui(st.anchor);
            Pos2::new(x, y)
        });
        if let Some(pos) = text_pos {
            draw_text_input(ctx, pos, &t, &mut self.text_edit, &mut actions);
        }

        // 设置 / 关于视口
        if self.show_settings {
            let applied = settings::show_settings(ctx, true, self.settings_draft.clone(), &t);
            if applied {
                self.config = self.settings_draft.borrow().clone();
                if let Err(e) = self.config.save() {
                    self.status = format!("配置保存失败：{e}");
                }
                self.theme = Theme::from_config(&self.config);
                if let Some(c) = Rgba::from_hex(&self.config.color_hex) {
                    self.session.style.color = c;
                }
                self.session.style.width = self.config.brush_width.clamp(1, 64);
                self.session
                    .set_mosaic_level(MosaicLevel::from_index(self.config.mosaic_level as usize));
                self.show_settings = false;
                self.edit_dirty = true;
            }
        } else {
            let _ = settings::show_settings(ctx, false, self.settings_draft.clone(), &t);
        }
        if settings::show_about(ctx, self.show_about, &t) {
            self.show_about = false;
        }

        // 贴图视口
        let pin_actions = pin::render(ctx, &mut self.pins, &t);
        for a in &pin_actions {
            if let PinAction::Copy(id) = a {
                if let Some(p) = self.pins.iter().find(|p| p.id == *id) {
                    let _ = clipboard::copy_rgba_raw(p.width, p.height, &p.frame_rgba);
                }
            }
        }
        pin::apply(&mut self.pins, pin_actions);

        self.apply_actions(actions, ctx);
    }

    fn apply_actions(&mut self, actions: Vec<UiAction>, ctx: &egui::Context) {
        for a in actions {
            match a {
                UiAction::Tool(tool) => {
                    if tool == Tool::Text {
                        self.last_tool = Tool::Select;
                    }
                    self.session.set_tool(tool);
                }
                UiAction::Undo => {
                    if self.session.undo() {
                        self.edit_dirty = true;
                    }
                }
                UiAction::Redo => {
                    if self.session.redo() {
                        self.edit_dirty = true;
                    }
                }
                UiAction::Clear => {
                    self.session.clear_annotations();
                    self.edit_dirty = true;
                }
                UiAction::Copy | UiAction::Done => self.finish(ctx, Finish::Copy),
                UiAction::Save => self.finish(ctx, Finish::Save),
                UiAction::Pin => self.finish(ctx, Finish::Pin),
                UiAction::Close => self.hide(ctx),
                UiAction::Color(hex) => {
                    if let Some(c) = Rgba::from_hex(&hex) {
                        self.session.style.color = c;
                        self.config.color_hex = hex.clone();
                        self.hex_input = hex;
                        self.edit_dirty = true;
                    }
                }
                UiAction::Width(w) => {
                    self.session.style.width = w.clamp(1, 64);
                    self.config.brush_width = self.session.style.width;
                }
                UiAction::MosaicLevel(i) => {
                    self.session.set_mosaic_level(MosaicLevel::from_index(i));
                    self.config.mosaic_level = i as u8;
                    self.edit_dirty = true;
                }
                UiAction::ArrowStyle(s) => self.session.set_arrow_style(s),
                UiAction::Settings => self.open_settings(),
                UiAction::About => self.show_about = true,
                UiAction::ToggleOptions => self.show_options = !self.show_options,
                UiAction::CommitText => self.commit_text_edit(),
                UiAction::CloseAbout => self.show_about = false,
            }
        }
    }
}

impl eframe::App for ScreenshotApp {
    /// 透明覆盖层必须把清屏色设为全透明。
    ///
    /// eframe 默认清屏色是 `RGBA(12,12,12,180)` 半透明深灰（见 eframe `epi.rs`），
    /// 隐藏态下不再绘制截图时这层灰会盖满全屏，看起来就是「整屏发灰」。
    /// 有截图内容时纹理铺满整个 content_rect，清屏色被完全覆盖，返回透明也无影响。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // 透明覆盖层：清屏色全透明，避免 eframe 默认的半透明灰露出来。
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 常驻托盘：隐藏主视口后仍保持低频重绘，用于轮询热键 / 托盘 / IPC。
        // 注意：eframe 0.35 明确禁止在 logic 里画 UI，这里只做状态与轮询。
        ctx.request_repaint_after(Duration::from_millis(150));
        if self.quit {
            for p in &self.pins {
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of(p.id),
                    egui::ViewportCommand::Close,
                );
            }
            if self.show_settings {
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("just-screenshot-settings-viewport"),
                    egui::ViewportCommand::Close,
                );
            }
            if self.show_about {
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::from_hash_of("just-screenshot-about-viewport"),
                    egui::ViewportCommand::Close,
                );
            }
            self.pins.clear();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.poll_external(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx();
        if self.hidden {
            // 覆盖层隐藏时只维持贴图 / 设置 / 关于这些附加视口。
            self.ensure_pin_textures(ctx);
            let t = self.theme.clone();
            let pin_actions = pin::render(ctx, &mut self.pins, &t);
            pin::apply(&mut self.pins, pin_actions);
            if settings::show_settings(ctx, self.show_settings, self.settings_draft.clone(), &t) {
                self.config = self.settings_draft.borrow().clone();
                if let Err(e) = self.config.save() {
                    log::warn!("配置保存失败：{e}");
                }
                self.theme = Theme::from_config(&self.config);
                self.show_settings = false;
            }
            if settings::show_about(ctx, self.show_about, &t) {
                self.show_about = false;
            }
            return;
        }
        self.ensure_textures(ctx);
        let input = read_input(ctx, &mut self.last_click);
        self.handle_input(ctx, input);
        self.draw(ctx);
    }
}

// ---------------------------------------------------------------------------
// 输入读取
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Input {
    hover: Option<Pos2>,
    pressed: bool,
    released: bool,
    secondary: bool,
    double_click: Option<Pos2>,
    escape: bool,
    enter: bool,
    shift: bool,
    ctrl_a: bool,
    ctrl_c: bool,
    ctrl_s: bool,
    ctrl_z: bool,
    ctrl_y: bool,
    backspace: bool,
    key_c: bool,
    wheel: f32,
    arrows: (i32, i32),
    tool_key: Option<Tool>,
    arrow_style: Option<ArrowStyle>,
}

/// 「画布物理像素 ↔ 窗口 UI 点」的换算。
///
/// 截图纹理是铺满 `ctx.content_rect()` 绘制的，所以换算比例由
/// **帧尺寸 ÷ content_rect 尺寸** 得出。不能用 `ScreenLayout::canvas_scale`：
/// 后者来自 xcap 上报的 DPI，与 egui 的 `pixels_per_point` 不保证一致。
/// 尤其是首次抓屏发生在 `run_native` 之前（进程尚未设置 DPI 感知，xcap 走 fallback）、
/// 第二次 `recapture` 时窗口已存在且 DPI 感知已设置，两次拿到的缩放值不同，
/// 会让预览与实际位置产生偏移。
#[derive(Clone, Copy)]
struct CanvasMap {
    origin: Pos2,
    sx: f32, // UI 点 → 物理像素
    sy: f32,
}

impl CanvasMap {
    fn new(ctx: &egui::Context, frame: &Frame) -> Self {
        Self::from_content_rect(ctx.content_rect(), frame)
    }

    fn from_content_rect(r: ERect, frame: &Frame) -> Self {
        Self {
            origin: r.min,
            sx: frame.width.max(1) as f32 / r.width().max(1.0),
            sy: frame.height.max(1) as f32 / r.height().max(1.0),
        }
    }

    fn to_physical(&self, x: f32, y: f32) -> Point {
        Point::new(
            (((x - self.origin.x) * self.sx).round()) as i32,
            (((y - self.origin.y) * self.sy).round()) as i32,
        )
    }

    fn to_ui(&self, p: Point) -> (f32, f32) {
        (
            self.origin.x + p.x as f32 / self.sx,
            self.origin.y + p.y as f32 / self.sy,
        )
    }

    fn to_ui_len(&self, phys: i32) -> f32 {
        phys as f32 / self.sy
    }
}

fn read_input(ctx: &egui::Context, last_click: &mut Option<(Instant, Pos2)>) -> Input {
    ctx.input(|i| {
        let cmd = i.modifiers.command;
        let mut out = Input {
            hover: i.pointer.hover_pos(),
            pressed: i.pointer.primary_pressed(),
            released: i.pointer.primary_released(),
            secondary: i.pointer.secondary_clicked(),
            escape: i.key_pressed(egui::Key::Escape),
            enter: i.key_pressed(egui::Key::Enter),
            shift: i.modifiers.shift,
            ctrl_a: cmd && i.key_pressed(egui::Key::A),
            ctrl_c: cmd && i.key_pressed(egui::Key::C),
            ctrl_s: cmd && i.key_pressed(egui::Key::S),
            ctrl_z: cmd && i.key_pressed(egui::Key::Z),
            ctrl_y: cmd && i.key_pressed(egui::Key::Y),
            backspace: i.key_pressed(egui::Key::Backspace),
            key_c: !cmd && i.key_pressed(egui::Key::C),
            wheel: i.smooth_scroll_delta.y,
            arrows: (
                i.key_pressed(egui::Key::ArrowRight) as i32
                    - i.key_pressed(egui::Key::ArrowLeft) as i32,
                i.key_pressed(egui::Key::ArrowDown) as i32
                    - i.key_pressed(egui::Key::ArrowUp) as i32,
            ),
            ..Default::default()
        };
        if !cmd {
            out.tool_key = if i.key_pressed(egui::Key::R) {
                Some(Tool::Rectangle)
            } else if i.key_pressed(egui::Key::O) {
                Some(Tool::Ellipse)
            } else if i.key_pressed(egui::Key::A) {
                Some(Tool::Arrow)
            } else if i.key_pressed(egui::Key::B) {
                Some(Tool::Freehand)
            } else if i.key_pressed(egui::Key::M) {
                Some(Tool::Mosaic)
            } else if i.key_pressed(egui::Key::T) {
                Some(Tool::Text)
            } else if i.key_pressed(egui::Key::N) {
                Some(Tool::Number)
            } else if i.key_pressed(egui::Key::H) {
                Some(Tool::Highlight)
            } else if i.key_pressed(egui::Key::G) {
                Some(Tool::Blur)
            } else if i.key_pressed(egui::Key::L) {
                Some(Tool::Line)
            } else if i.key_pressed(egui::Key::X) {
                Some(Tool::Eraser)
            } else if i.key_pressed(egui::Key::V) {
                Some(Tool::Select)
            } else {
                None
            };
        }
        if out.pressed {
            if let Some(p) = out.hover {
                let now = Instant::now();
                if let Some((when, prev)) = *last_click {
                    if now.duration_since(when) < Duration::from_millis(320)
                        && (p - prev).length() < 8.0
                    {
                        out.double_click = Some(p);
                        *last_click = None;
                    } else {
                        *last_click = Some((now, p));
                    }
                } else {
                    *last_click = Some((now, p));
                }
            }
        }
        out
    })
}

// ---------------------------------------------------------------------------
// 自绘组件
// ---------------------------------------------------------------------------

fn draw_marching_ants(p: &egui::Painter, r: ERect, phase: f32) {
    let dash = 7.0f32;
    let gap = 6.0f32;
    let stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 170));
    let edges = [
        (r.left_top(), r.right_top(), true),
        (r.right_bottom(), r.left_bottom(), true),
        (r.left_bottom(), r.left_top(), false),
        (r.right_top(), r.right_bottom(), false),
    ];
    for (a, b, horizontal) in edges {
        let len = if horizontal {
            (b.x - a.x).abs()
        } else {
            (b.y - a.y).abs()
        };
        if len <= 0.0 {
            continue;
        }
        let mut d = -(phase % (dash + gap));
        while d < len {
            let s = d.max(0.0);
            let e = (d + dash).min(len);
            if e > s {
                let (p1, p2) = if horizontal {
                    (
                        Pos2::new(a.x + s * (b.x - a.x).signum(), a.y),
                        Pos2::new(a.x + e * (b.x - a.x).signum(), a.y),
                    )
                } else {
                    (
                        Pos2::new(a.x, a.y + s * (b.y - a.y).signum()),
                        Pos2::new(a.x, a.y + e * (b.y - a.y).signum()),
                    )
                };
                p.line_segment([p1, p2], stroke);
            }
            d += dash + gap;
        }
    }
}

fn draw_amplifier(
    p: &egui::Painter,
    t: &Theme,
    amp: &AmplifierView,
    map: &CanvasMap,
    tex: &Option<TextureHandle>,
) {
    let (x0, y0) = map.to_ui(amp.placement.min);
    let (x1, y1) = map.to_ui(amp.placement.max);
    let outer = ERect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
    let info_top = y1 - map.to_ui_len(22);
    let image_rect = ERect::from_min_max(outer.left_top(), Pos2::new(x1, info_top));

    // 暗色玻璃面板 + 黑色外框 + 白色内框（双层边框）
    p.rect_filled(outer, crate::ui::cr(6), t.panel_bg);
    p.rect_stroke(
        outer,
        crate::ui::cr(6),
        Stroke::new(2.0, Color32::BLACK),
        StrokeKind::Middle,
    );
    p.rect_stroke(
        outer.shrink(2.0),
        crate::ui::cr(4),
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Middle,
    );

    if let Some(tex) = tex {
        let uv = ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(tex.id(), image_rect, uv, Color32::WHITE);
    }
    // 青色十字准星 rgba(0,180,255,180) 4px，对齐
    let cross = egui::vec2(
        (amp.crosshair.x as f32) * image_rect.width() / amp.zoomed.width.max(1) as f32,
        (amp.crosshair.y as f32) * image_rect.height() / amp.zoomed.height.max(1) as f32,
    );
    let c = Color32::from_rgba_unmultiplied(
        amp.crosshair_color.r,
        amp.crosshair_color.g,
        amp.crosshair_color.b,
        amp.crosshair_color.a,
    );
    let cross_stroke = Stroke::new(3.0, c);
    p.line_segment(
        [
            Pos2::new(image_rect.center().x, image_rect.top() + 2.0),
            Pos2::new(image_rect.center().x, image_rect.bottom() - 2.0),
        ],
        cross_stroke,
    );
    p.line_segment(
        [
            Pos2::new(image_rect.left() + 2.0, image_rect.center().y),
            Pos2::new(image_rect.right() - 2.0, image_rect.center().y),
        ],
        cross_stroke,
    );
    let _ = cross;

    // 色卡 swatch
    let sw = ERect::from_min_size(
        Pos2::new(outer.left() + 5.0, info_top + 4.0),
        egui::vec2(12.0, 12.0),
    );
    p.rect_filled(
        sw,
        crate::ui::cr(2),
        Color32::from_rgb(amp.center_color.r, amp.center_color.g, amp.center_color.b),
    );
    p.rect_stroke(
        sw,
        crate::ui::cr(2),
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Middle,
    );

    let line1 = format!("{} {}", amp.rgb_text, amp.hex_text);
    let line2 = format!("{}  {}", amp.size_text, amp.coord_text);
    p.text(
        Pos2::new(outer.left() + 22.0, info_top + 4.0),
        Align2::LEFT_TOP,
        line1,
        FontId::proportional(10.0),
        Color32::WHITE,
    );
    p.text(
        Pos2::new(outer.left() + 22.0, info_top + 13.0),
        Align2::LEFT_TOP,
        line2,
        FontId::proportional(9.0),
        Color32::from_rgba_unmultiplied(220, 220, 220, 235),
    );
}

fn tool_buttons(cfg: &Config) -> Vec<(Tool, Icon, &'static str)> {
    let mut v = vec![
        (Tool::Select, Icon::Select, "选择 / V"),
        (Tool::Rectangle, Icon::Rectangle, "矩形 / R"),
        (Tool::Ellipse, Icon::Ellipse, "椭圆 / O"),
        (Tool::Arrow, Icon::Arrow, "箭头 / A"),
        (Tool::Freehand, Icon::Freehand, "画笔 / B"),
        (Tool::Mosaic, Icon::Mosaic, "马赛克 / M"),
        (Tool::Text, Icon::Text, "文字 / T"),
    ];
    if cfg.show_line {
        v.push((Tool::Line, Icon::Line, "直线 / L"));
    }
    if cfg.show_number {
        v.push((Tool::Number, Icon::Number, "序号 / N（自动递增）"));
    }
    if cfg.show_highlight {
        v.push((Tool::Highlight, Icon::Highlight, "荧光笔 / H"));
    }
    if cfg.show_blur {
        v.push((Tool::Blur, Icon::Blur, "模糊 / G"));
    }
    if cfg.show_eraser {
        v.push((Tool::Eraser, Icon::Eraser, "擦除 / X"));
    }
    v
}

fn draw_toolbar(
    ctx: &egui::Context,
    pos: Pos2,
    t: &Theme,
    cfg: &Config,
    session: &Session,
    actions: &mut Vec<UiAction>,
) {
    let buttons = tool_buttons(cfg);
    let n = buttons.len() as f32;
    // 工具 + 3 操作 + 4 选项 + 4 输出 = 工具数 + 11 个按钮，另加 3 条分隔线
    let width = (n + 11.0) * 36.0 + 3.0 * 9.0 + 14.0;
    egui::Area::new(Id::new("just-screenshot-toolbar"))
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (outer, _) =
                ui.allocate_exact_size(egui::vec2(width, t.toolbar_h), egui::Sense::hover());
            panel(ui.painter(), outer, t);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(outer.shrink(6.0))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 2.0;
            for (tool, icon, tip) in buttons {
                let selected = session.tool == tool;
                tb(
                    &mut child,
                    icon,
                    tip,
                    selected,
                    true,
                    t,
                    Some(UiAction::Tool(tool)),
                    actions,
                );
            }
            crate::ui::divider(&mut child, t);
            tb(
                &mut child,
                Icon::Undo,
                cfg.tr("undo"),
                false,
                session.history.can_undo(),
                t,
                Some(UiAction::Undo),
                actions,
            );
            tb(
                &mut child,
                Icon::Redo,
                cfg.tr("redo"),
                false,
                session.history.can_redo(),
                t,
                Some(UiAction::Redo),
                actions,
            );
            tb(
                &mut child,
                Icon::Clear,
                cfg.tr("clear"),
                false,
                !session.layer.is_empty(),
                t,
                Some(UiAction::Clear),
                actions,
            );
            crate::ui::divider(&mut child, t);
            tb(
                &mut child,
                Icon::Color,
                cfg.tr("color"),
                false,
                true,
                t,
                Some(UiAction::ToggleOptions),
                actions,
            );
            tb(
                &mut child,
                Icon::Brush,
                cfg.tr("brush"),
                false,
                true,
                t,
                Some(UiAction::ToggleOptions),
                actions,
            );
            tb(
                &mut child,
                Icon::MosaicLevel,
                cfg.tr("mosaic_level"),
                false,
                true,
                t,
                Some(UiAction::ToggleOptions),
                actions,
            );
            tb(
                &mut child,
                Icon::ArrowStyle,
                cfg.tr("arrow_style"),
                false,
                true,
                t,
                Some(UiAction::ToggleOptions),
                actions,
            );
            crate::ui::divider(&mut child, t);
            tb(
                &mut child,
                Icon::Save,
                cfg.tr("save"),
                false,
                true,
                t,
                Some(UiAction::Save),
                actions,
            );
            tb(
                &mut child,
                Icon::Pin,
                cfg.tr("pin"),
                false,
                true,
                t,
                Some(UiAction::Pin),
                actions,
            );
            tb(
                &mut child,
                Icon::Close,
                cfg.tr("close"),
                false,
                true,
                t,
                Some(UiAction::Close),
                actions,
            );
            tb(
                &mut child,
                Icon::Done,
                cfg.tr("done"),
                false,
                true,
                t,
                Some(UiAction::Done),
                actions,
            );
        });
}

#[allow(clippy::too_many_arguments)]
fn tb(
    ui: &mut egui::Ui,
    icon: Icon,
    tip: &str,
    selected: bool,
    enabled: bool,
    t: &Theme,
    act: Option<UiAction>,
    actions: &mut Vec<UiAction>,
) {
    let r: ButtonResult = icon_button(ui, icon, tip, selected, enabled, t);
    if r.clicked {
        if let Some(a) = act {
            actions.push(a);
        }
    }
}

fn draw_options(
    ctx: &egui::Context,
    pos: Pos2,
    t: &Theme,
    cfg: &Config,
    hex_input: &mut String,
    session: &Session,
    actions: &mut Vec<UiAction>,
) {
    egui::Area::new(Id::new("just-screenshot-options"))
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(egui::vec2(286.0, 172.0), egui::Sense::hover());
            panel(ui.painter(), outer, t);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(outer.shrink(8.0))
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            child.spacing_mut().item_spacing.y = 5.0;

            child.label(
                egui::RichText::new(cfg.tr("color"))
                    .size(11.0)
                    .color(t.panel_text_dim),
            );
            child.horizontal(|ui| {
                for c in &t.palette {
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                    ui.painter().rect_filled(r, crate::ui::cr(4), *c);
                    ui.painter().rect_stroke(
                        r,
                        crate::ui::cr(4),
                        Stroke::new(1.0, Color32::from_black_alpha(60)),
                        StrokeKind::Middle,
                    );
                    if resp.clicked() {
                        let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                        actions.push(UiAction::Color(hex));
                    }
                }
            });
            child.horizontal(|ui| {
                let _ = ui.text_edit_singleline(hex_input);
                if ui.small_button("OK").clicked() {
                    actions.push(UiAction::Color(hex_input.clone()));
                }
            });

            child.label(
                egui::RichText::new(cfg.tr("brush"))
                    .size(11.0)
                    .color(t.panel_text_dim),
            );
            let mut w = session.style.width;
            if child.add(egui::Slider::new(&mut w, 1..=64)).changed() {
                actions.push(UiAction::Width(w));
            }
            child.label(
                egui::RichText::new(cfg.tr("mosaic_level"))
                    .size(11.0)
                    .color(t.panel_text_dim),
            );
            child.horizontal(|ui| {
                for (i, lv) in MosaicLevel::ALL.iter().enumerate() {
                    if ui
                        .selectable_label(session.mosaic_level == *lv, lv.label_zh())
                        .clicked()
                    {
                        actions.push(UiAction::MosaicLevel(i));
                    }
                }
            });
            child.label(
                egui::RichText::new(cfg.tr("arrow_style"))
                    .size(11.0)
                    .color(t.panel_text_dim),
            );
            child.horizontal(|ui| {
                for (label, s) in [
                    ("经典", ArrowStyle::Classic),
                    ("双线", ArrowStyle::Double),
                    ("直线", ArrowStyle::Plain),
                ] {
                    if ui
                        .selectable_label(session.style.arrow_style == s, label)
                        .clicked()
                    {
                        actions.push(UiAction::ArrowStyle(s));
                    }
                }
            });
        });
}

fn draw_text_input(
    ctx: &egui::Context,
    pos: Pos2,
    t: &Theme,
    state: &mut Option<TextEdit>,
    actions: &mut Vec<UiAction>,
) {
    egui::Area::new(Id::new("just-screenshot-text-input"))
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (outer, _) = ui.allocate_exact_size(egui::vec2(230.0, 92.0), egui::Sense::hover());
            panel(ui.painter(), outer, t);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(outer.shrink(8.0))
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            if let Some(st) = state.as_mut() {
                let _ = child.text_edit_multiline(&mut st.buffer);
                let mut commit = false;
                let mut cancel = false;
                child.horizontal(|ui| {
                    if ui.button("确定").clicked() {
                        commit = true;
                    }
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    ui.small("Shift+Enter 换行");
                });
                if cancel {
                    *state = None;
                }
                if commit {
                    actions.push(UiAction::CommitText);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 纹理铺满 content_rect，换算必须精确对上；这是「第二次截图预览偏移」的回归测试。
    #[test]
    fn canvas_map_aligns_texture_rect_with_frame() {
        // 模拟 DPI 不匹配：窗口 1707x1067 点，抓到的帧是 2560x1600 物理像素
        let r = ERect::from_min_size(Pos2::ZERO, egui::vec2(1707.0, 1067.0));
        let frame = Frame::new(2560, 1600);
        let map = CanvasMap::from_content_rect(r, &frame);

        // 屏幕中心 ↔ 帧中心
        let p = map.to_physical(853.5, 533.5);
        assert!((p.x - 1280).abs() <= 1, "center x = {}", p.x);
        assert!((p.y - 800).abs() <= 1, "center y = {}", p.y);

        // 右下角 ↔ 帧右下角（越远越容易偏，重点验证）
        let p = map.to_physical(1707.0, 1067.0);
        assert!((p.x - 2560).abs() <= 2, "corner x = {}", p.x);
        assert!((p.y - 1600).abs() <= 2, "corner y = {}", p.y);

        // 往返一致
        let (x, y) = map.to_ui(Point::new(1280, 800));
        assert!((x - 853.5).abs() < 0.5, "rt x = {x}");
        assert!((y - 533.5).abs() < 0.5, "rt y = {y}");
    }

    /// content_rect 原点不为 (0,0) 时不能丢掉偏移，否则整块预览会整体平移。
    #[test]
    fn canvas_map_honours_content_rect_origin() {
        let r = ERect::from_min_size(Pos2::new(30.0, 40.0), egui::vec2(1280.0, 800.0));
        let frame = Frame::new(1280, 800);
        let map = CanvasMap::from_content_rect(r, &frame);

        assert_eq!(map.to_physical(30.0, 40.0), Point::new(0, 0));
        assert_eq!(
            map.to_physical(30.0 + 640.0, 40.0 + 400.0),
            Point::new(640, 400)
        );
        let (x, y) = map.to_ui(Point::new(0, 0));
        assert!((x - 30.0).abs() < 0.01 && (y - 40.0).abs() < 0.01);
    }

    /// 非等比拉伸（帧与 content_rect 长宽比不同）时 x/y 必须各自独立换算。
    #[test]
    fn canvas_map_handles_non_uniform_scale() {
        let r = ERect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 500.0));
        let frame = Frame::new(2000, 500); // x 拉伸 2 倍，y 1:1
        let map = CanvasMap::from_content_rect(r, &frame);
        assert_eq!(map.to_physical(500.0, 250.0), Point::new(1000, 250));
        assert_eq!(map.to_ui(Point::new(2000, 500)).0, 1000.0);
    }
}
