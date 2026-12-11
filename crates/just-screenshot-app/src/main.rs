mod app;
mod capture;
mod clipboard;
mod config;
mod export;
mod hotkey;
mod ipc;
mod pin;
mod settings;
mod text;
mod tray;
mod ui;

use anyhow::Result;
use egui::ViewportBuilder;

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = config::Config::load();
    log::info!("config: {}", config::Config::path().display());

    // 单实例：第二次运行把「重新截图」转发给已有实例后退出
    let ipc = ipc::SingleInstance::claim(config.ipc_port);
    if ipc.is_none() {
        println!("JustScreenshot 已在运行，已通知它重新截图。");
        return Ok(());
    }

    // 热键管理器与托盘都必须在事件循环所在线程创建
    let hotkeys = hotkey::Hotkeys::register(&config);
    let tray = tray::build();

    // 先抓屏，再创建全屏覆盖层，保证 overlay 显示的正是触发瞬间的画面
    let desktop = capture::grab_virtual_desktop()?;

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("JustScreenshot (Rust)")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_maximized(true)
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "just-screenshot",
        options,
        Box::new(move |cc| {
            app::ScreenshotApp::new(cc, desktop, config, hotkeys, tray, ipc)
                .map(|a| Box::new(a) as Box<dyn eframe::App>)
                .map_err(|e| {
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::Other,
                        e.to_string(),
                    )) as Box<dyn std::error::Error + Send + Sync>
                })
        }),
    )?;
    Ok(())
}
