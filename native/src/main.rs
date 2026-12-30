#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod files;
mod gpu;
mod layout;
mod loader;
mod media;
mod similar;
mod store;
mod tray;
mod video;
mod view;
mod window;

use eframe::egui;

/// Usage: canvas-board-native [FOLDER] [--stats]
fn main() -> eframe::Result {
    let mut folder = None;
    let mut stats = false;
    for a in std::env::args_os().skip(1) {
        if a == "--stats" { stats = true } else { folder = std::path::absolute(a).ok() }
    }
    if tray::already_running(folder.as_deref()) {
        return Ok(());
    }
    let size = store::load::<store::Session>(&store::session_file()).size;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Canvas Board")
            .with_inner_size(size)
            .with_min_inner_size([820.0, 520.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../src-tauri/icons/128x128.png")).expect("bundled icon")),
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        ..Default::default()
    };
    eframe::run_native("canvas-board-native", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, folder, stats)))))
}
