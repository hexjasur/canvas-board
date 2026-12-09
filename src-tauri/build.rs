fn main() {
    // Declaring the app's commands lets capabilities grant them to the window.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_app_state",
        "pick_folder",
        "open_recent",
        "remove_recent",
        "scan_media",
        "start_thumbs",
        "load_board_state",
        "save_board_state",
        "trash_item",
        "rename_item",
        "move_item",
        "reveal_item",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run tauri build script");
}
