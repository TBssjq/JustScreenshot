//! 设置与关于窗口（egui 多视口）。

use egui::{Context, ViewportBuilder, ViewportId};
use std::cell::RefCell;
use std::rc::Rc;

use crate::config::{tr, Config};
use crate::ui::Theme;
use just_screenshot_core::VERSION;

/// 打开设置视口；返回 true 表示用户点了「保存设置」（宿主负责写盘并重建主题）。
pub fn show_settings(ctx: &Context, open: bool, draft: Rc<RefCell<Config>>, _t: &Theme) -> bool {
    if !open {
        return false;
    }
    let applied = Rc::new(RefCell::new(false));
    let a = applied.clone();
    let d = draft.clone();
    let builder = ViewportBuilder::default()
        .with_title("JustScreenshot · Settings")
        .with_inner_size([420.0, 520.0])
        .with_resizable(true);
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("just-screenshot-settings-viewport"),
        builder,
        move |ctx, _class| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut c = d.borrow_mut();
                let lang = c.language.clone();
                ui.heading(tr("settings_title", &lang));
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label(tr("hotkey", &lang));
                    let _ = ui.text_edit_singleline(&mut c.hotkey_capture);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("hotkey_pin", &lang));
                    let _ = ui.text_edit_singleline(&mut c.hotkey_pin);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("format", &lang));
                    egui::ComboBox::from_id_salt("just-screenshot-format")
                        .selected_text(c.save_format.to_uppercase())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.save_format, "png".to_string(), "PNG");
                            ui.selectable_value(&mut c.save_format, "jpg".to_string(), "JPG");
                        });
                });
                ui.horizontal(|ui| {
                    ui.label(tr("save_dir", &lang));
                    let _ = ui.text_edit_singleline(&mut c.save_dir);
                });
                ui.add(egui::Slider::new(&mut c.brush_width, 1..=64).text(tr("brush", &lang)));
                ui.add(egui::Slider::new(&mut c.dim_alpha, 40..=210).text(tr("dim", &lang)));

                ui.horizontal(|ui| {
                    ui.label(tr("language", &lang));
                    egui::ComboBox::from_id_salt("just-screenshot-lang")
                        .selected_text(if c.is_zh() { "中文" } else { "English" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.language, "zh".to_string(), "中文");
                            ui.selectable_value(&mut c.language, "en".to_string(), "English");
                        });
                    ui.label(tr("theme", &lang));
                    egui::ComboBox::from_id_salt("just-screenshot-theme")
                        .selected_text(if c.theme == "dark" { "Dark" } else { "WeChat" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.theme, "wechat".to_string(), "WeChat");
                            ui.selectable_value(&mut c.theme, "dark".to_string(), "Dark");
                        });
                });

                ui.collapsing(tr("show_tools", &lang), |ui| {
                    ui.checkbox(&mut c.show_line, "直线 / Line");
                    ui.checkbox(&mut c.show_number, "序号 / Number");
                    ui.checkbox(&mut c.show_highlight, "荧光笔 / Highlight");
                    ui.checkbox(&mut c.show_blur, "模糊 / Blur");
                    ui.checkbox(&mut c.show_eraser, "擦除 / Eraser");
                });

                ui.add_space(8.0);
                if ui.button(tr("apply", &lang)).clicked() {
                    *a.borrow_mut() = true;
                }
                ui.label(tr("hint_keys", &lang));
            });
        },
    );
    let applied = *applied.borrow();
    applied
}

/// 返回 true 表示用户点了「关闭」。
pub fn show_about(ctx: &Context, open: bool, _t: &Theme) -> bool {
    if !open {
        return false;
    }
    let closed = Rc::new(RefCell::new(false));
    let flag = closed.clone();
    let builder = ViewportBuilder::default()
        .with_title("About JustScreenshot")
        .with_inner_size([420.0, 280.0])
        .with_resizable(false);
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("just-screenshot-about-viewport"),
        builder,
        move |ctx, _class| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("JustScreenshot · Rust");
                ui.label(format!("{}: {VERSION}", tr("version", "zh")));
                ui.separator();
                ui.label(format!("{}: Apache-2.0", tr("license", "zh")));
                ui.add_space(6.0);
                ui.small("技术栈：egui / xcap / arboard / global-hotkey / tray-icon / ab_glyph");
                ui.add_space(8.0);
                if ui.button("关闭 / Close").clicked() {
                    *flag.borrow_mut() = true;
                }
            });
        },
    );
    let closed = *closed.borrow();
    closed
}
