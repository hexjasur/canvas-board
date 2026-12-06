//! Native media library: walks a folder, reads image sizes from headers,
//! and makes cached JPEG thumbnails. Replaces the Node/Next API routes for
//! the desktop app.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use walkdir::WalkDir;

pub const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "tif", "tiff", "svg"];
pub const VIDEO_EXT: &[&str] = &["mp4", "webm", "mov", "m4v", "mkv", "ogv"];
const IGNORE_DIRS: &[&str] = &[
    "node_modules", ".git", ".next", "canvas-board", "__pycache__",
    "cache", "saves", "libs", "gui",
];
pub const MAX_FILES: usize = 20_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    /// posix path relative to the root; unique id
    pub id: String,
    pub name: String,
    /// posix dir relative to root ('' = root)
    pub folder: String,
    pub kind: &'static str,
    pub w: u32,
    pub h: u32,
    pub mtime: i64,
    pub size: u64,
}

/// Lists every image and video under `root`. Image sizes come from the file
/// header only, so this stays fast even for large folders.
pub fn scan(root: &Path) -> Vec<MediaItem> {
    let mut items = Vec::new();
    let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        if name.starts_with('.') {
            return false;
        }
        if e.file_type().is_dir() {
            return !IGNORE_DIRS.iter().any(|d| d.eq_ignore_ascii_case(&name));
        }
        true
    });

    for entry in walker.filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }
        if items.len() >= MAX_FILES {
            break;
        }
        let path = entry.path();
        let ext = match path.extension().and_then(|e| e.to_str()) {
            Some(e) => e.to_ascii_lowercase(),
            None => continue,
        };
        let kind = if IMAGE_EXT.contains(&ext.as_str()) {
            "image"
        } else if VIDEO_EXT.contains(&ext.as_str()) {
            "video"
        } else {
            continue;
        };
        let rel = match path.strip_prefix(root) {
            Ok(r) => r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"),
            Err(_) => continue,
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let (w, h) = if kind == "video" {
            (1280, 720)
        } else {
            imagesize::size(path).map(|s| (s.width as u32, s.height as u32)).unwrap_or((0, 0))
        };
        let slash = rel.rfind('/');
        items.push(MediaItem {
            name: rel[slash.map(|i| i + 1).unwrap_or(0)..].to_string(),
            folder: slash.map(|i| rel[..i].to_string()).unwrap_or_default(),
            id: rel,
            kind,
            w,
            h,
            mtime: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
            size: meta.len(),
        });
    }
    items.sort_by(|a, b| natural_key(&a.id).cmp(&natural_key(&b.id)));
    items
}

/// Sort key that compares digit runs numerically ("img2" < "img10").
fn natural_key(s: &str) -> Vec<(bool, u64, String)> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut digits = false;
    for ch in s.chars() {
        let d = ch.is_ascii_digit();
        if d != digits && !buf.is_empty() {
            out.push(chunk(&buf, digits));
            buf.clear();
        }
        digits = d;
        buf.push(ch.to_ascii_lowercase());
    }
    if !buf.is_empty() {
        out.push(chunk(&buf, digits));
    }
    out
}

fn chunk(s: &str, digits: bool) -> (bool, u64, String) {
    if digits {
        (true, s.parse().unwrap_or(0), String::new())
    } else {
        (false, 0, s.to_string())
    }
}

/// Resolves an item id under `root`, refusing anything that escapes it.
pub fn resolve_safe(root: &Path, id: &str) -> Option<PathBuf> {
    if id.contains('\\') || id.split('/').any(|p| p == ".." || p.is_empty()) {
        return None;
    }
    let p = root.join(id);
    let canon = p.canonicalize().ok()?;
    let root_canon = root.canonicalize().ok()?;
    canon.starts_with(&root_canon).then_some(canon)
}

/// Returns a cached JPEG thumbnail path for `src`, creating it if needed.
/// `max` is the longest side in px.
pub fn thumb(src: &Path, cache_dir: &Path, max: u32) -> Option<PathBuf> {
    let meta = fs::metadata(src).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        src.display().to_string().hash(&mut h);
        mtime.hash(&mut h);
        max.hash(&mut h);
        format!("{:016x}.jpg", h.finish())
    };
    let out = cache_dir.join("thumbs").join(key);
    if out.exists() {
        return Some(out);
    }
    fs::create_dir_all(out.parent()?).ok()?;
    let img = image::open(src).ok()?;
    let small = img.thumbnail(max, max).to_rgb8();
    small.save_with_format(&out, image::ImageFormat::Jpeg).ok()?;
    Some(out)
}
