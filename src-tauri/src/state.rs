use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_shell::process::CommandChild;

const MAX_RECENTS: usize = 10;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    pub path: String,
    pub name: String,
    pub last_opened: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct Persisted {
    root: Option<String>,
    recents: Vec<RecentEntry>,
}

/// Everything the running app needs to remember. The sidecar child is kept
/// here so a folder switch (or app exit) can kill the previous server.
pub struct AppState {
    pub root: Option<PathBuf>,
    pub recents: Vec<RecentEntry>,
    pub port: Option<u16>,
    pub child: Option<CommandChild>,
    /// set by the tray "Quit" item so the window-close handler lets the app
    /// actually exit instead of hiding to the tray.
    pub really_quit: bool,
}

pub type Shared = Mutex<AppState>;

fn store_path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .expect("app data dir is always available");
    let _ = fs::create_dir_all(&dir);
    dir.join("state.json")
}

/// Folder used as MEDIA_ROOT before the user ever picks a real one. Scanning
/// an empty folder is exactly what makes the board fall back to demo mode.
pub fn placeholder_root(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .expect("app data dir is always available")
        .join("no-folder-selected");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load(app: &AppHandle) -> AppState {
    let data = fs::read_to_string(store_path(app))
        .ok()
        .and_then(|s| serde_json::from_str::<Persisted>(&s).ok())
        .unwrap_or_default();
    AppState {
        root: data.root.map(PathBuf::from).filter(|p| p.is_dir()),
        recents: data
            .recents
            .into_iter()
            .filter(|r| Path::new(&r.path).is_dir())
            .collect(),
        port: None,
        child: None,
        really_quit: false,
    }
}

pub fn save(app: &AppHandle, state: &AppState) {
    let data = Persisted {
        root: state.root.as_ref().map(|p| p.display().to_string()),
        recents: state.recents.clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&data) {
        let _ = fs::write(store_path(app), json);
    }
}

/// Moves `path` to the front of the recents list (deduped), trims it, and
/// returns the entry that was just added.
pub fn touch_recent(state: &mut AppState, path: &Path) -> RecentEntry {
    let path_str = path.display().to_string();
    state.recents.retain(|r| r.path != path_str);
    let entry = RecentEntry {
        path: path_str,
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string()),
        last_opened: chrono_now(),
    };
    state.recents.insert(0, entry.clone());
    state.recents.truncate(MAX_RECENTS);
    entry
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
