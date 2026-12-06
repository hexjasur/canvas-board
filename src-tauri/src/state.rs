use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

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

/// What the app remembers between launches, plus the folder currently open.
pub struct AppState {
    pub root: Option<PathBuf>,
    pub recents: Vec<RecentEntry>,
    /// set by the tray "Quit" item so the window-close handler lets the app
    /// actually exit instead of hiding to the tray.
    pub really_quit: bool,
}

pub type Shared = Mutex<AppState>;

fn app_data(app: &AppHandle) -> PathBuf {
    let dir = app.path().app_data_dir().expect("app data dir is always available");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn store_path(app: &AppHandle) -> PathBuf {
    app_data(app).join("state.json")
}

/// Stable file-name key for a folder path (used for per-folder data).
pub fn key_for(path: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Thumbnail cache for one folder.
pub fn cache_dir(app: &AppHandle, root: &Path) -> PathBuf {
    let dir = app_data(app).join("cache").join(key_for(&root.display().to_string()));
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Per-folder board layout file (tabs, camera, ...), in app data.
pub fn board_state_path(app: &AppHandle, root: &Path) -> PathBuf {
    let dir = app_data(app).join("boards");
    let _ = fs::create_dir_all(&dir);
    dir.join(format!("{}.json", key_for(&root.display().to_string())))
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
        last_opened: now_secs(),
    };
    state.recents.insert(0, entry.clone());
    state.recents.truncate(MAX_RECENTS);
    entry
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
