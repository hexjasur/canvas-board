#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gpu;
mod layout;
mod loader;
mod media;
mod store;
mod video;
mod view;

use eframe::egui;

/// Usage: canvas-board-native [FOLDER] [--stats]
fn main() -> eframe::Result {
    let mut folder = None;
    let mut stats = false;
    for a in std::env::args_os().skip(1) {
        if a == "--stats" { stats = true } else { folder = Some(std::path::PathBuf::from(a)) }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Canvas Board")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([820.0, 520.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../src-tauri/icons/128x128.png")).expect("bundled icon")),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native("canvas-board-native", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, folder, stats)))))
}
