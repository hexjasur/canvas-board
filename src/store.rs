//! What survives a restart. Board files use the same JSON as version 1.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::media::stable_hash;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Cam {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Xy {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct TabDef {
    pub id: String,
    pub name: String,
    pub ids: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Board {
    pub v: u32,
    pub tabs: Vec<TabDef>,
    /// board key -> item id -> position the user dragged it to
    pub overrides: BTreeMap<String, BTreeMap<String, Xy>>,
    pub hidden: Vec<String>,
    pub layout: String,
    pub blur: bool,
    pub cameras: BTreeMap<String, Cam>,
    pub active_tab: String,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            v: 1,
            tabs: vec![],
            overrides: BTreeMap::new(),
            hidden: vec![],
            layout: "folders".into(),
            blur: false,
            cameras: BTreeMap::new(),
            active_tab: "all".into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub recents: Vec<PathBuf>,
    pub volume: f64,
    pub muted: bool,
    /// inner size of the window in points, when not maximized
    pub size: [f32; 2],
    pub maximized: bool,
    /// row of thumbnails under an open picture
    pub strip: bool,
    pub slide_secs: f32,
    /// look for a newer version once a day
    pub updates: bool,
}

impl Default for Session {
    fn default() -> Self {
        Session { recents: vec![], volume: 0.8, muted: false, size: [1440.0, 900.0], maximized: false, strip: true, slide_secs: 4.0, updates: true }
    }
}

impl Session {
    pub fn touch(&mut self, p: &Path) {
        self.recents.retain(|r| r != p);
        self.recents.insert(0, p.to_path_buf());
        self.recents.truncate(10);
    }
}

fn base(dir: Option<PathBuf>) -> PathBuf {
    dir.unwrap_or_else(std::env::temp_dir).join("canvas-board-native")
}

pub fn session_file() -> PathBuf {
    base(dirs::data_dir()).join("session.json")
}

/// Folder that a second copy of the program was asked to open.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hand_over(folder: Option<&Path>) {
    let _ = save(&base(dirs::data_dir()).join("open.json"), &folder);
}

pub fn handed_over() -> Option<PathBuf> {
    let file = base(dirs::data_dir()).join("open.json");
    let p: Option<PathBuf> = load(&file);
    let _ = fs::remove_file(file);
    p.filter(|p| p.is_dir())
}

pub fn board_file(root: &Path) -> PathBuf {
    base(dirs::data_dir()).join("boards").join(format!("{:016x}.json", stable_hash(&root.display().to_string())))
}

/// First time a folder is opened here: take over the tabs made in version 1.
/// Positions are left out, because the two apps pack big folders differently.
pub fn from_v1(root: &Path) -> Option<Board> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    root.display().to_string().hash(&mut h);
    let file = dirs::data_dir()?.join("uz.hexjasur.canvasboard/boards").join(format!("{:016x}.json", h.finish()));
    let old: Board = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    Some(Board { overrides: BTreeMap::new(), cameras: BTreeMap::new(), ..old })
}

pub fn thumb_dir() -> PathBuf {
    let d = base(dirs::cache_dir()).join("thumbs");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes to a temporary file first, so a crash cannot leave a broken layout behind.
pub fn save<T: Serialize>(file: &Path, value: &T) -> io::Result<()> {
    if let Some(d) = file.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_layout_saved_by_v1() {
        let web = r#"{"v":1,"tabs":[{"id":"t1","name":"Best","ids":["a/b.jpg"]}],
            "overrides":{"all:folders":{"a/b.jpg":{"x":12.5,"y":-3}}},"hidden":["old"],
            "layout":"flow","blur":true,"cameras":{"all:flow":{"x":1,"y":2,"z":0.5}},"activeTab":"t1"}"#;
        let b: Board = serde_json::from_str(web).unwrap();
        assert_eq!(b.active_tab, "t1");
        assert_eq!(b.overrides["all:folders"]["a/b.jpg"], Xy { x: 12.5, y: -3.0 });
        let again: Board = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(b, again);
    }
}
