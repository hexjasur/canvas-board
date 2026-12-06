fn main() {
    // Declaring the app's commands lets capabilities grant them to the remote
    // (http://127.0.0.1) window. Without this, invoke() fails with "not allowed by ACL".
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_app_state",
        "pick_folder",
        "open_recent",
        "remove_recent",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run tauri build script");
}
