//! 系统托盘：常驻图标 + 右键菜单（重新截图 / 贴图 / 设置 / 关于 / 退出）。

use tray_icon::{
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Capture,
    Pin,
    Settings,
    About,
    Quit,
}

pub struct Tray {
    // 0.25 的 with_menu 接收 Box<dyn ContextMenu>，菜单所有权已移交给 TrayIcon，
    // 因此这里只需要保活图标，不需要再留一份 Menu。
    _icon: TrayIcon,
    ids: Vec<(String, TrayAction)>,
}

pub fn build() -> Option<Tray> {
    let icon = make_icon()?;
    let menu = Menu::new();
    let defs = [
        ("just-screenshot_capture", "重新截图", TrayAction::Capture),
        ("just-screenshot_pin", "贴图剪贴板", TrayAction::Pin),
        ("just-screenshot_settings", "设置", TrayAction::Settings),
        ("just-screenshot_about", "关于", TrayAction::About),
        ("just-screenshot_quit", "退出", TrayAction::Quit),
    ];
    let mut ids = Vec::new();
    for (idx, (id, label, action)) in defs.iter().enumerate() {
        if idx == 3 {
            let sep = PredefinedMenuItem::separator();
            menu.append(&sep).ok()?;
        }
        let item = MenuItem::with_id(MenuId::new(*id), *label, true, None);
        menu.append(&item).ok()?;
        ids.push(((*id).to_string(), *action));
    }
    // tray-icon 0.25: with_menu(self, menu: Box<dyn ContextMenu>) -> Self
    // （0.24 及更早版本曾接受 &Menu；写 &menu 会直接编译失败）
    let icon_tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_tooltip("JustScreenshot (Rust)")
        .build()
        .ok()?;
    Some(Tray {
        _icon: icon_tray,
        ids,
    })
}

impl Tray {
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            // muda::MenuId 是 `pub struct MenuId(pub String)`
            let id = event.id.0;
            for (candidate, action) in &self.ids {
                if *candidate == id && !out.contains(action) {
                    out.push(*action);
                }
            }
        }
        out
    }
}

/// 32×32 圆角程序化图标：微信绿圆环 + 白色取景框，不依赖图片资源。
fn make_icon() -> Option<Icon> {
    let w = 32usize;
    let h = 32usize;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let d = (dx * dx + dy * dy).sqrt();
            let in_ring = (10.5..=14.0).contains(&d);
            let inner = d < 9.0;
            let frame = (x == 8 || x == 23 || y == 8 || y == 23)
                && (8..=23).contains(&x)
                && (8..=23).contains(&y);
            let (r, g, b, a) = if in_ring {
                (0, 195, 117, 255)
            } else if frame {
                (255, 255, 255, 235)
            } else if inner {
                (30, 34, 38, 220)
            } else {
                (0, 0, 0, 0)
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    Icon::from_rgba(rgba, w as u32, h as u32).ok()
}
