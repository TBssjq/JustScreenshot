//! 配置持久化与轻量 i18n（TOML + 中英字符串表）。
//!
//! 配置文件：`$XDG_CONFIG_HOME/just-screenshot/config.toml`（Windows 为 `%APPDATA%`）。
//! 不依赖 `dirs` crate，纯 std 实现。

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 全局热键，global-hotkey 解析格式，例如 "ctrl+alt+KeyA"
    pub hotkey_capture: String,
    pub hotkey_pin: String,
    pub hotkey_color: String,
    /// "png" | "jpg"
    pub save_format: String,
    /// 留空则使用 ~/Pictures/JustScreenshot
    pub save_dir: String,
    /// 支持 {ts}（Unix 秒）与 {w}x{h}
    pub filename_template: String,
    /// 默认标注色 "#RRGGBB"
    pub color_hex: String,
    pub brush_width: u32,
    /// 0 细 / 1 中 / 2 粗
    pub mosaic_level: u8,
    /// 选区外遮罩 alpha（0-255），微信约 48% ≈ 122
    pub dim_alpha: u8,
    /// "zh" | "en"
    pub language: String,
    /// "wechat" | "dark"
    pub theme: String,
    /// 工具栏按钮显隐（Flameshot 习惯：用不到的工具藏起来）
    pub show_line: bool,
    pub show_number: bool,
    pub show_highlight: bool,
    pub show_blur: bool,
    pub show_eraser: bool,
    /// 单实例 IPC 端口
    pub ipc_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey_capture: "ctrl+alt+KeyA".into(),
            hotkey_pin: "ctrl+alt+KeyP".into(),
            hotkey_color: "ctrl+alt+KeyC".into(),
            save_format: "png".into(),
            save_dir: String::new(),
            filename_template: "just-screenshot-{ts}".into(),
            color_hex: "#FA5151".into(),
            brush_width: 4,
            mosaic_level: 1,
            dim_alpha: 122,
            language: "zh".into(),
            theme: "wechat".into(),
            show_line: true,
            show_number: true,
            show_highlight: true,
            show_blur: true,
            show_eraser: true,
            ipc_port: 39_217,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .unwrap_or_else(|| PathBuf::from("."))
        };
        base.join("just-screenshot").join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).context("创建配置目录失败")?;
        }
        let text = toml::to_string_pretty(self).context("序列化配置失败")?;
        // 原子写：先写临时文件再 rename，避免中途退出留下半截 toml
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).context("写入配置失败")?;
        std::fs::rename(&tmp, &path).context("替换配置文件失败")?;
        log::info!("config saved to {}", path.display());
        Ok(())
    }

    pub fn is_zh(&self) -> bool {
        self.language.eq_ignore_ascii_case("zh")
    }

    pub fn tr(&self, key: &str) -> &'static str {
        tr(key, &self.language)
    }
}

/// 极简字符串表。GUI 里所有可见文案都走这里，方便后续扩语言。
pub fn tr(key: &str, lang: &str) -> &'static str {
    let zh = lang.eq_ignore_ascii_case("zh");
    match key {
        "ready" => {
            if zh {
                "拖拽框选 · 工具栏标注 · Enter 复制 · Ctrl+S 保存 · Esc 取消"
            } else {
                "Drag to select · annotate · Enter copy · Ctrl+S save · Esc cancel"
            }
        }
        "copied" => {
            if zh {
                "已复制到剪贴板"
            } else {
                "Copied to clipboard"
            }
        }
        "saved" => {
            if zh {
                "已保存"
            } else {
                "Saved"
            }
        }
        "color_copied" => {
            if zh {
                "已复制颜色值"
            } else {
                "Color copied"
            }
        }
        "recaptured" => {
            if zh {
                "已重新抓屏"
            } else {
                "Screen recaptured"
            }
        }
        "cancelled" => {
            if zh {
                "已取消框选"
            } else {
                "Selection cancelled"
            }
        }
        "hidden" => {
            if zh {
                "已隐藏；按热键或点击托盘重新截图"
            } else {
                "Hidden; use hotkey or tray to capture again"
            }
        }
        "tool" => {
            if zh {
                "工具"
            } else {
                "Tool"
            }
        }
        "color" => {
            if zh {
                "颜色"
            } else {
                "Color"
            }
        }
        "brush" => {
            if zh {
                "粗细"
            } else {
                "Brush"
            }
        }
        "mosaic_level" => {
            if zh {
                "马赛克强度"
            } else {
                "Mosaic level"
            }
        }
        "arrow_style" => {
            if zh {
                "箭头样式"
            } else {
                "Arrow style"
            }
        }
        "undo" => {
            if zh {
                "撤销"
            } else {
                "Undo"
            }
        }
        "redo" => {
            if zh {
                "重做"
            } else {
                "Redo"
            }
        }
        "clear" => {
            if zh {
                "清空标注"
            } else {
                "Clear"
            }
        }
        "copy" => {
            if zh {
                "复制到剪贴板"
            } else {
                "Copy"
            }
        }
        "save" => {
            if zh {
                "保存"
            } else {
                "Save"
            }
        }
        "pin" => {
            if zh {
                "贴图到屏幕"
            } else {
                "Pin to screen"
            }
        }
        "close" => {
            if zh {
                "关闭"
            } else {
                "Close"
            }
        }
        "done" => {
            if zh {
                "完成"
            } else {
                "Done"
            }
        }
        "settings" => {
            if zh {
                "设置"
            } else {
                "Settings"
            }
        }
        "about" => {
            if zh {
                "关于"
            } else {
                "About"
            }
        }
        "settings_title" => {
            if zh {
                "JustScreenshot · 设置"
            } else {
                "JustScreenshot · Settings"
            }
        }
        "about_title" => {
            if zh {
                "关于 JustScreenshot"
            } else {
                "About JustScreenshot"
            }
        }
        "language" => {
            if zh {
                "语言"
            } else {
                "Language"
            }
        }
        "theme" => {
            if zh {
                "外观"
            } else {
                "Appearance"
            }
        }
        "hotkey" => {
            if zh {
                "截图热键"
            } else {
                "Capture hotkey"
            }
        }
        "hotkey_pin" => {
            if zh {
                "贴图热键"
            } else {
                "Pin hotkey"
            }
        }
        "format" => {
            if zh {
                "保存格式"
            } else {
                "Save format"
            }
        }
        "save_dir" => {
            if zh {
                "保存目录"
            } else {
                "Save folder"
            }
        }
        "dim" => {
            if zh {
                "遮罩浓度"
            } else {
                "Dim opacity"
            }
        }
        "show_tools" => {
            if zh {
                "显示工具"
            } else {
                "Show tools"
            }
        }
        "apply" => {
            if zh {
                "保存设置"
            } else {
                "Apply"
            }
        }
        "license" => {
            if zh {
                "开源协议"
            } else {
                "License"
            }
        }
        "version" => {
            if zh {
                "版本"
            } else {
                "Version"
            }
        }
        "hint_keys" => {
            if zh {
                "C 取色 · 滚轮调粗细 · 方向键微调 · Ctrl+A 全选 · 双击文字编辑"
            } else {
                "C color · wheel brush · arrows nudge · Ctrl+A all · double-click text"
            }
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_through_toml() {
        let c = Config::default();
        let s = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back.hotkey_capture, "ctrl+alt+KeyA");
        assert_eq!(back.dim_alpha, 122);
        assert_eq!(back.color_hex, "#FA5151");
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let back: Config = toml::from_str("language = \"en\"\n").unwrap();
        assert_eq!(back.language, "en");
        assert_eq!(back.brush_width, 4);
        assert_eq!(back.show_number, true);
    }

    #[test]
    fn i18n_switches_language() {
        assert_eq!(tr("copied", "zh"), "已复制到剪贴板");
        assert_eq!(tr("copied", "en"), "Copied to clipboard");
        assert_eq!(tr("unknown", "zh"), "");
    }
}
