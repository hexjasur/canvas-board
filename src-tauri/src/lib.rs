pub mod media;
mod state;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};

use state::{AppState, RecentEntry, Shared};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AppStateDto {
    root: Option<String>,
    root_name: Option<String>,
    recents: Vec<RecentEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanDto {
    /// folder name (shown in the header)
    root: String,
    /// full path; the frontend turns item ids into file URLs with it
    root_path: String,
    count: usize,
    items: Vec<media::MediaItem>,
    unreadable: usize,
    truncated: bool,
}

fn to_dto(s: &AppState) -> AppStateDto {
    AppStateDto {
        root: s.root.as_ref().map(|p| p.display().to_string()),
        root_name: s.root.as_ref().map(|p| name_of(p)),
        recents: s.recents.clone(),
    }
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| p.display().to_string())
}

/// Lets the webview read files under `path` through the asset protocol
/// (convertFileSrc). Only folders the user actually opened are added.
fn allow_assets(app: &AppHandle, path: &Path) -> Result<(), String> {
    let scope = app.asset_protocol_scope();
    scope.allow_directory(path, true).map_err(|e| e.to_string())?;
    // thumbnails live in the app cache, which the webview must be able to read too
    if let Ok(dir) = app.path().app_data_dir() {
        let cache = dir.join("cache");
        let _ = std::fs::create_dir_all(&cache);
        scope.allow_directory(&cache, true).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Opens `path` as the current folder: remembers it as the most recent one,
/// allows asset access to it, and tells the frontend to rescan.
fn switch_folder(app: &AppHandle, path: PathBuf) -> Result<AppStateDto, String> {
    if !path.is_dir() {
        return Err("That path is not a folder.".into());
    }
    allow_assets(app, &path)?;

    let shared = app.state::<Shared>();
    let dto = {
        let mut st = shared.lock().unwrap();
        st.root = Some(path.clone());
        state::touch_recent(&mut st, &path);
        state::save(app, &st);
        to_dto(&st)
    };
    let _ = app.emit("canvas-board://root-changed", dto.clone());
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
    }
    Ok(dto)
}

#[tauri::command]
fn get_app_state(shared: State<'_, Shared>) -> AppStateDto {
    to_dto(&shared.lock().unwrap())
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Result<Option<AppStateDto>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder to browse")
        .pick_folder(move |p| {
            let _ = tx.send(p);
        });
    let picked = rx.recv().map_err(|e| e.to_string())?;
    match picked {
        Some(p) => switch_folder(&app, p.into_path().map_err(|e| e.to_string())?).map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
fn open_recent(app: AppHandle, path: String) -> Result<AppStateDto, String> {
    switch_folder(&app, PathBuf::from(path))
}

#[tauri::command]
fn remove_recent(app: AppHandle, path: String, shared: State<'_, Shared>) -> AppStateDto {
    let mut st = shared.lock().unwrap();
    st.recents.retain(|r| r.path != path);
    state::save(&app, &st);
    to_dto(&st)
}

/// Lists every image and video in the open folder. Runs on a worker thread,
/// so the window stays responsive while a big folder is read.
#[tauri::command]
async fn scan_media(app: AppHandle) -> Result<ScanDto, String> {
    let root = app.state::<Shared>().lock().unwrap().root.clone();
    let Some(root) = root else {
        return Ok(ScanDto {
            root: String::new(),
            root_path: String::new(),
            count: 0,
            items: vec![],
            unreadable: 0,
            truncated: false,
        });
    };
    let scan_root = root.clone();
    let progress_app = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        media::scan_with_progress(&scan_root, media::DESKTOP_IGNORE, |n| {
            let _ = progress_app.emit("canvas-board://scan-progress", n);
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(ScanDto {
        root: name_of(&root),
        root_path: root.display().to_string(),
        count: out.items.len(),
        items: out.items,
        unreadable: out.unreadable,
        truncated: out.truncated,
    })
}

/// Bumped by every new thumbnail job, so an older job stops as soon as it sees it.
static THUMB_JOB: AtomicU64 = AtomicU64::new(0);
const THUMB_WORKERS: usize = 4;
const THUMB_BATCH: usize = 24;
const THUMB_PX: u32 = 640;
const THUMB_SMALL_PX: u32 = 256;
/// A partial batch is sent after this long, so tiles do not wait for slow files.
const THUMB_FLUSH: Duration = Duration::from_millis(300);

/// Makes thumbnails for `ids` (image item ids) in the background, using a few
/// worker threads, and emits `canvas-board://thumbs` with batches of
/// [id, small path, large path]. Both paths are empty when no thumbnail can be
/// made (the UI then shows the original). Existing thumbnails are reused.
#[tauri::command]
fn start_thumbs(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let root = app.state::<Shared>().lock().unwrap().root.clone().ok_or("no folder open")?;
    let cache = state::cache_dir(&app, &root);
    let job = THUMB_JOB.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        let pending: Mutex<(Vec<(String, String, String)>, Instant)> = Mutex::new((Vec::new(), Instant::now()));
        let current = || THUMB_JOB.load(Ordering::SeqCst) == job;
        std::thread::scope(|scope| {
            for _ in 0..THUMB_WORKERS {
                scope.spawn(|| loop {
                    if !current() {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(id) = ids.get(i) else { break };
                    // the small one is made from the large one: the original is decoded once
                    let made = media::resolve_safe(&root, id).and_then(|src| {
                        let large = media::thumb(&src, &cache, THUMB_PX)?;
                        let small = media::thumb(&large, &cache, THUMB_SMALL_PX)?;
                        Some((small.display().to_string(), large.display().to_string()))
                    });
                    let (small, large) = made.unwrap_or_default();
                    let mut batch = pending.lock().unwrap();
                    batch.0.push((id.clone(), small, large));
                    if batch.0.len() >= THUMB_BATCH || batch.1.elapsed() >= THUMB_FLUSH {
                        let out = std::mem::take(&mut batch.0);
                        batch.1 = Instant::now();
                        drop(batch);
                        if current() {
                            let _ = app.emit("canvas-board://thumbs", out);
                        }
                    }
                });
            }
        });
        let rest = std::mem::take(&mut pending.lock().unwrap().0);
        if current() && !rest.is_empty() {
            let _ = app.emit("canvas-board://thumbs", rest);
        }
    });
    Ok(())
}

/// Refuses names that would escape the folder or break the filesystem.
fn valid_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() || n == "." || n == ".." || n.len() > 240 || n.chars().any(|c| matches!(c, '/' | '\\' | '\0')) {
        return Err("Invalid name.".into());
    }
    Ok(n.to_string())
}

/// Resolves a root-relative item id to (canonical root, canonical item path),
/// refusing anything that is not strictly inside the open folder.
fn item_path(app: &AppHandle, id: &str) -> Result<(PathBuf, PathBuf), String> {
    let root = app.state::<Shared>().lock().unwrap().root.clone().ok_or("no folder open")?;
    let root_canon = root.canonicalize().map_err(|e| e.to_string())?;
    if id.is_empty() || id.contains('\\') || id.split('/').any(|p| p == ".." || p.is_empty()) {
        return Err("bad path".into());
    }
    let canon = root.join(id).canonicalize().map_err(|e| e.to_string())?;
    if canon == root_canon || !canon.starts_with(&root_canon) {
        return Err("bad path".into());
    }
    Ok((root_canon, canon))
}

/// Resolves a root-relative folder path ("" = the open folder's own root) to
/// its canonical absolute directory, for use as a move destination (unlike
/// `item_path`, the root itself is a valid answer here).
fn folder_dir(app: &AppHandle, dest: &str) -> Result<(PathBuf, PathBuf), String> {
    let root = app.state::<Shared>().lock().unwrap().root.clone().ok_or("no folder open")?;
    let root_canon = root.canonicalize().map_err(|e| e.to_string())?;
    if dest.is_empty() {
        return Ok((root_canon.clone(), root_canon));
    }
    if dest.contains('\\') || dest.split('/').any(|p| p == ".." || p.is_empty()) {
        return Err("bad path".into());
    }
    let canon = root.join(dest).canonicalize().map_err(|e| e.to_string())?;
    if !canon.starts_with(&root_canon) {
        return Err("bad path".into());
    }
    if !canon.is_dir() {
        return Err("Destination is not a folder.".into());
    }
    Ok((root_canon, canon))
}

/// Copies a whole directory tree, used as the cross-device fallback for a move
/// (`fs::rename` fails across filesystems/drives).
fn copy_dir_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.map_err(std::io::Error::other)?;
        let rel = entry.path().strip_prefix(from).map_err(std::io::Error::other)?;
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest)?;
        } else {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

/// Moves a file or folder to the system recycle bin / trash (recoverable).
#[tauri::command]
fn trash_item(app: AppHandle, id: String) -> Result<(), String> {
    let (_, abs) = item_path(&app, &id)?;
    trash::delete(&abs).map_err(|e| e.to_string())
}

/// Opens the OS file manager with the item selected (Explorer / Finder), or with
/// its parent folder open where the platform can't select (Linux).
#[tauri::command]
fn reveal_item(app: AppHandle, id: String) -> Result<(), String> {
    let (_, abs) = item_path(&app, &id)?;
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer").arg(format!("/select,{}", abs.display())).status();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg("-R").arg(&abs).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = {
        let dir = if abs.is_dir() { abs.clone() } else { abs.parent().map(|p| p.to_path_buf()).unwrap_or(abs.clone()) };
        std::process::Command::new("xdg-open").arg(dir).status()
    };
    status.map(|_| ()).map_err(|e| e.to_string())
}

/// Moves a file or folder into another folder in the open tree (drag onto the
/// sidebar). Returns the item's new root-relative id.
#[tauri::command]
fn move_item(app: AppHandle, id: String, dest_folder: String) -> Result<String, String> {
    let (root, abs) = item_path(&app, &id)?;
    let (_, dest_dir) = folder_dir(&app, &dest_folder)?;
    let is_dir = abs.is_dir();
    if is_dir && (dest_dir == abs || dest_dir.starts_with(&abs)) {
        return Err("Can't move a folder into itself.".into());
    }
    let name = abs.file_name().ok_or("bad path")?;
    let target = dest_dir.join(name);
    if target == abs {
        // already in that folder — a no-op, not an error
        let rel = abs.strip_prefix(&root).map_err(|e| e.to_string())?;
        return Ok(rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"));
    }
    if target.exists() {
        return Err("A file or folder with this name already exists.".into());
    }
    if std::fs::rename(&abs, &target).is_err() {
        if is_dir {
            copy_dir_recursive(&abs, &target).map_err(|e| e.to_string())?;
            std::fs::remove_dir_all(&abs).map_err(|e| e.to_string())?;
        } else {
            std::fs::copy(&abs, &target).map_err(|e| e.to_string())?;
            std::fs::remove_file(&abs).map_err(|e| e.to_string())?;
        }
    }
    let rel = target.strip_prefix(&root).map_err(|e| e.to_string())?;
    Ok(rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"))
}

/// Renames a file or folder on disk. Returns the item's new root-relative id.
#[tauri::command]
fn rename_item(app: AppHandle, id: String, new_name: String) -> Result<String, String> {
    let name = valid_name(&new_name)?;
    let (root, abs) = item_path(&app, &id)?;
    let target = abs.parent().ok_or("bad path")?.join(&name);
    if target.exists() {
        return Err("A file or folder with this name already exists.".into());
    }
    std::fs::rename(&abs, &target).map_err(|e| e.to_string())?;
    let rel = target.strip_prefix(&root).map_err(|e| e.to_string())?;
    Ok(rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"))
}

/// Saved board layout (tabs, camera, ...) for the open folder, or null.
#[tauri::command]
fn load_board_state(app: AppHandle) -> Option<serde_json::Value> {
    let root = app.state::<Shared>().lock().unwrap().root.clone()?;
    let text = std::fs::read_to_string(state::board_state_path(&app, &root)).ok()?;
    serde_json::from_str(&text).ok()
}

#[tauri::command]
fn save_board_state(app: AppHandle, json: String) -> Result<(), String> {
    let root = app.state::<Shared>().lock().unwrap().root.clone();
    let Some(root) = root else { return Ok(()) };
    std::fs::write(state::board_state_path(&app, &root), json).map_err(|e| e.to_string())
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Canvas Board", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check-updates", "Check for Updates…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &check, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id("main-tray")
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Canvas Board")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
            "check-updates" => {
                // the update status lives in the webview: bring the window up so it is seen
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
                let _ = app.emit("canvas-board://check-updates", ());
            }
            "quit" => {
                if let Some(st) = app.try_state::<Shared>() {
                    st.lock().unwrap().really_quit = true;
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    match w.is_visible() {
                        Ok(true) => {
                            let _ = w.hide();
                        }
                        _ => {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                }
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // a second launch just refocuses the existing window
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_window_state::Builder::new().build());
    }

    builder
        .invoke_handler(tauri::generate_handler![
            get_app_state,
            pick_folder,
            open_recent,
            remove_recent,
            scan_media,
            start_thumbs,
            load_board_state,
            save_board_state,
            trash_item,
            rename_item,
            move_item,
            reveal_item,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let initial = state::load(&handle);
            // reopen the last folder; allow asset access to it right away
            if let Some(root) = initial.root.clone() {
                let _ = allow_assets(&handle, &root);
            }
            app.manage::<Shared>(std::sync::Mutex::new(initial));

            build_tray(&handle)?;

            // Dropping a folder anywhere on the window opens it.
            if let Some(window) = app.get_webview_window("main") {
                let drop_handle = handle.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                        if let Some(folder) = paths.iter().find(|p| p.is_dir()).cloned() {
                            if let Err(e) = switch_folder(&drop_handle, folder) {
                                eprintln!("[canvas-board] drop failed: {e}");
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window hides it (the app keeps running in the tray);
            // only the tray's "Quit" exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let really_quit = app
                    .try_state::<Shared>()
                    .map(|s| s.lock().unwrap().really_quit)
                    .unwrap_or(true);
                if !really_quit {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building canvas-board")
        .run(|_app, _event| {});
}
