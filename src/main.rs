#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod decode;
mod icons;
mod list;
mod loader;
mod print;
mod settings;
mod system;
mod tray;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1).peekable();
    // 开机启动时带这个参数：先只放托盘图标，用到时才打开窗口
    let quiet = args.next_if(|a| a == "--tray").is_some();
    // 安装后由安装程序调用：登记常用格式，出现在右键“打开方式”里
    if args.next_if(|a| a == "--register").is_some() {
        let _ = system::USER.register_on_install(settings::Settings::default().formats);
        return Ok(());
    }
    // 卸载时由安装程序调用：去掉开机启动和格式登记
    if args.next_if(|a| a == "--unregister").is_some() {
        let _ = system::USER.set_autostart(false);
        let _ = system::USER.register(0);
        return Ok(());
    }
    let start = args.next().map(PathBuf::from);
    let mut first = None;
    if quiet {
        if !tray::start() {
            return Ok(());
        }
        tray::set_hidden(true);
        first = Some(tray::wait());
        tray::set_hidden(false);
        if first == Some(tray::Event::Quit) {
            tray::stop();
            return Ok(());
        }
    } else if tray::hand_over(start.as_deref()) {
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("RustKanKan")
        .with_app_id("rustkankan")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([720.0, 460.0])
        .with_drag_and_drop(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "RustKanKan",
        options,
        Box::new(|cc| Ok(Box::new(app::Viewer::new(cc, start, first)))),
    );
    tray::stop();
    result
}
