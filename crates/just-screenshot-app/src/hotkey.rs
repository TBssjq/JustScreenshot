//! 全局热键：3 条可配置热键，一份代码覆盖 Win / macOS / Linux，冲突时逐条降级。
//! 现在一条配置覆盖截图 / 贴图 / 取色，冲突时逐条降级而不让程序退出。

use anyhow::Context;
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::config::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    Capture,
    Pin,
    Color,
}

pub struct Hotkeys {
    // manager 必须活到进程结束，否则系统会注销热键。
    _manager: GlobalHotKeyManager,
    bindings: Vec<(HotKey, HotkeyAction)>,
}

impl Hotkeys {
    /// 必须在事件循环所在线程创建（Windows: win32 消息循环线程；macOS: 主线程）。
    pub fn register(cfg: &Config) -> Option<Self> {
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => m,
            Err(e) => {
                log::warn!("全局热键管理器不可用：{e}");
                return None;
            }
        };
        let wanted = [
            (&cfg.hotkey_capture, HotkeyAction::Capture),
            (&cfg.hotkey_pin, HotkeyAction::Pin),
            (&cfg.hotkey_color, HotkeyAction::Color),
        ];
        let mut bindings = Vec::new();
        for (spec, action) in wanted {
            match spec.parse::<HotKey>() {
                Ok(hk) => match manager.register(hk.clone()).context("注册热键失败") {
                    Ok(()) => {
                        log::info!("hotkey {spec:?} -> {action:?}");
                        bindings.push((hk, action));
                    }
                    Err(e) => log::warn!("热键 {spec} 被占用或注册失败：{e}"),
                },
                Err(_) => log::warn!("热键 {spec} 解析失败（示例：ctrl+alt+KeyA）"),
            }
        }
        if bindings.is_empty() {
            log::warn!("没有任何全局热键生效，可通过托盘菜单触发");
        }
        Some(Self {
            _manager: manager,
            bindings,
        })
    }

    /// 在 eframe 的 update() 里轮询；一次可能收到多个事件。
    pub fn poll(&self) -> Vec<HotkeyAction> {
        let mut out = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state != HotKeyState::Pressed {
                continue;
            }
            for (hk, action) in &self.bindings {
                if event.id == hk.id() && !out.contains(action) {
                    out.push(*action);
                }
            }
        }
        out
    }
}
