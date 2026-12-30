//! Renaming, moving and copying on disk. Nothing here ever overwrites a file.

use std::path::{Path, PathBuf};
use std::{fs, io};

/// Why a file cannot be called this, if it cannot. Windows' rules, so folders stay portable.
pub fn bad_name(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("The name is empty")
    } else if name.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c)) {
        Some(r#"A name cannot contain \ / : * ? " < > |"#)
    } else if name.ends_with(['.', ' ']) {
        Some("A name cannot end with a dot or a space")
    } else {
        None
    }
}

/// `name` inside `dir`, or "name (2)" and so on when that is taken.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let whole = Path::new(name);
    let stem = whole.file_stem().unwrap_or_default().to_string_lossy();
    let ext = whole.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    std::iter::once(dir.join(name))
        .chain((2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))))
        .find(|p| fs::symlink_metadata(p).is_err())
        .unwrap()
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    // "a.JPG" to "a.jpg" finds itself on Windows and macOS
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if !same && fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} already exists", to.display())));
    }
    fs::rename(from, to)
}

/// Returns how many were copied and the first error.
pub fn copy_all(list: &[PathBuf], dir: &Path) -> (usize, Option<io::Error>) {
    let (mut n, mut error) = (0, None);
    for p in list {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        match fs::copy(p, free_path(dir, &name)) {
            Ok(_) => n += 1,
            Err(e) => error = error.or(Some(e)),
        }
    }
    (n, error)
}

/// Puts files back from the trash to where they were.
pub fn restore(paths: &[PathBuf]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = paths;
        Err("Put the files back from the Trash in Finder".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut all = trash::os_limited::list().map_err(|e| e.to_string())?;
        // the same path can have been deleted before; the last one is meant
        all.sort_by_key(|t| std::cmp::Reverse(t.time_deleted));
        // Windows spells one folder in several ways: letter case, RUNNER~1 for a long name
        let folder = |p: &Path| p.parent().map(|d| fs::canonicalize(d).unwrap_or(d.to_path_buf()).to_string_lossy().to_lowercase());
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let same = |a: &Path, b: &Path| name(a) == name(b) && folder(a) == folder(b);
        let found: Vec<_> = paths.iter().filter_map(|p| all.iter().find(|t| same(&t.original_path(), p)).cloned()).collect();
        let missing = paths.len() - found.len();
        trash::os_limited::restore_all(found).map_err(|e| e.to_string())?;
        if missing > 0 { Err(format!("{missing} no longer in the trash")) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_overwritten() {
        let d = std::env::temp_dir().join(format!("canvas-files-{}", std::process::id()));
        let sub = d.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(d.join("a.b.jpg"), "one").unwrap();
        fs::write(sub.join("a.b.jpg"), "two").unwrap();
        assert!(rename(&d.join("a.b.jpg"), &sub.join("a.b.jpg")).is_err());
        assert_eq!(free_path(&sub, "a.b.jpg"), sub.join("a.b (2).jpg"));
        assert_eq!(copy_all(&[d.join("a.b.jpg"), d.join("a.b.jpg")], &sub).0, 2);
        assert_eq!(fs::read(sub.join("a.b.jpg")).unwrap(), b"two");
        assert_eq!(fs::read(sub.join("a.b (3).jpg")).unwrap(), b"one");
        rename(&d.join("a.b.jpg"), &d.join("A.B.jpg")).unwrap();
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn names() {
        assert!(bad_name("ok (1)").is_none() && bad_name("Oʻzbekiston 🏔").is_none());
        for n in ["", " ", "a/b", "a\\b", "what?", "dot.", "a\nb"] {
            assert!(bad_name(n).is_some(), "{n:?}");
        }
    }

    // needs a real trash can, so it runs on Windows CI and on desktops only
    #[cfg(windows)]
    #[test]
    fn trash_and_back() {
        let p = std::env::temp_dir().join(format!("canvas-trash-{}.txt", std::process::id()));
        fs::write(&p, "x").unwrap();
        trash::delete(&p).unwrap();
        assert!(!p.exists());
        restore(std::slice::from_ref(&p)).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"x");
        fs::remove_file(p).unwrap();
    }
}
