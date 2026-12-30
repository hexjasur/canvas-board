//! Looks for a newer version among the GitHub releases and installs it when the user agrees.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/hexjasur/canvas-board/releases/latest";
const FILES: &str = "https://github.com/hexjasur/canvas-board/releases/download/";
/// Larger than any setup will ever be.
const MOST: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    setup: Option<Setup>,
}

#[derive(Clone, Debug, PartialEq)]
struct Setup {
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    html_url: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut n = version.trim_start_matches('v').split('.').map(|x| x.parse().ok());
    let v = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(v)
}

/// The release in GitHub's answer, if it is newer than `mine`.
fn newer(json: &str, mine: &str, files: &str) -> Result<Option<Release>, String> {
    let a: Answer = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let (Some(theirs), Some(mine)) = (numbers(&a.tag_name), numbers(mine)) else { return Ok(None) };
    if theirs <= mine {
        return Ok(None);
    }
    // without a checksum there is nothing to compare the download with, so it is not offered
    let setup = a.assets.into_iter().find(|f| f.name.ends_with("-setup.exe")).and_then(|f| {
        let sha256 = f.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
        (f.browser_download_url.starts_with(files) && f.size <= MOST).then_some(Setup { url: f.browser_download_url, size: f.size, sha256 })
    });
    Ok(Some(Release { version: a.tag_name.trim_start_matches('v').to_string(), page: a.html_url, setup }))
}

/// Address that the test of the installer uses in place of GitHub. Only this very computer
/// is accepted, and with it the update goes ahead without a click.
pub fn test_source() -> Option<String> {
    std::env::var("CANVAS_BOARD_TEST_UPDATE").ok().filter(|u| u.starts_with("http://127.0.0.1:"))
}

fn agent(limit: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // the certificates Windows trusts, so that it also works behind a company's proxy
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().user_agent("canvas-board").tls_config(tls).timeout_global(Some(limit)).build().new_agent()
}

/// Asks GitHub; None = this is the newest version. Takes as long as the network does.
pub fn check() -> Result<Option<Release>, String> {
    let test = test_source();
    let (url, files) = test.as_ref().map_or((LATEST, FILES), |t| (t, "http://127.0.0.1:"));
    let mut r = agent(Duration::from_secs(20)).get(url).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    let json = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    newer(&json, VERSION, files)
}

impl Release {
    /// Whether this copy can replace itself: it was put here by the setup, not unpacked.
    pub fn can_install(&self) -> bool {
        let installed = || std::env::current_exe().ok().is_some_and(|p| p.with_file_name("uninstall.exe").exists());
        cfg!(windows) && self.setup.is_some() && installed()
    }

    /// Fetches the setup and makes sure that every byte is as published. `done` counts percent.
    pub fn download(&self, done: &AtomicU64) -> Result<PathBuf, String> {
        let s = self.setup.as_ref().ok_or("no setup in this release")?;
        let dir = std::env::temp_dir().join(format!("canvas-board-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join("setup.exe");
        let got = s.fetch(&file, done);
        if got.is_err() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        got.map(|()| file)
    }
}

impl Setup {
    fn fetch(&self, to: &Path, done: &AtomicU64) -> Result<(), String> {
        let r = agent(Duration::from_secs(15 * 60)).get(&self.url).call().map_err(|e| e.to_string())?;
        let mut from = r.into_body().into_reader().take(self.size + 1);
        let mut out = std::fs::File::create(to).map_err(|e| e.to_string())?;
        let (mut sum, mut n, mut buf) = (Sha256::new(), 0u64, vec![0; 1 << 16]);
        loop {
            let k = from.read(&mut buf).map_err(|e| e.to_string())?;
            if k == 0 {
                break;
            }
            sum.update(&buf[..k]);
            out.write_all(&buf[..k]).map_err(|e| e.to_string())?;
            n += k as u64;
            done.store(n * 100 / self.size.max(1), Ordering::Relaxed);
        }
        let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if n != self.size || sum != self.sha256 {
            return Err("The download is damaged. Please try again.".into());
        }
        Ok(())
    }
}

/// Starts the setup, which waits for this copy to end, replaces it and starts the new one.
pub fn install(setup: &Path) -> std::io::Result<()> {
    std::process::Command::new(setup).args(["/S", "/UPDATE"]).env_remove("CANVAS_BOARD_TEST_UPDATE").spawn().map(drop)
}

/// Removes what earlier updates left in the temporary folder.
pub fn clean_up() {
    let Ok(list) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for d in list.flatten().filter(|d| d.file_name().to_string_lossy().starts_with("canvas-board-update-")) {
        let _ = std::fs::remove_file(d.path().join("setup.exe"));
        let _ = std::fs::remove_dir(d.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://example.org/page","assets":[
                {{"name":"canvas-board_x64-portable.zip","size":5,"browser_download_url":"{url}.zip","digest":"sha256:00"}},
                {{"name":"canvas-board_x64-setup.exe","size":5,"browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
    }

    #[test]
    fn only_newer_versions_with_a_checksum_from_the_right_place() {
        let url = format!("{FILES}v2.10.0/setup.exe");
        let get = |tag: &str, url: &str, digest: &str| newer(&answer(tag, url, digest), "2.9.1", FILES).unwrap();
        assert!(get("v2.10.0", &url, r#""sha256:AB""#).unwrap().setup.is_some_and(|s| s.sha256 == "ab"));
        for old in ["v2.9.1", "v2.9.0", "v1.99.0", "nightly", "v3"] {
            assert_eq!(get(old, &url, r#""sha256:ab""#), None, "{old}");
        }
        assert_eq!(get("v3.0.0", &url, "null").unwrap().setup, None);
        assert_eq!(get("v3.0.0", "https://github.com/someone/else/setup.exe", r#""sha256:ab""#).unwrap().setup, None);
        assert!(newer("<html>", "2.9.1", FILES).is_err());
    }

    #[test]
    fn a_changed_download_is_refused() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/setup.exe", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut c in server.incoming().flatten() {
                let _ = c.read(&mut [0; 2048]);
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
            }
        });
        let to = std::env::temp_dir().join(format!("canvas-board-test-{}", std::process::id()));
        let right = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let get = |size, sha256: &str| Setup { url: url.clone(), size, sha256: sha256.into() }.fetch(&to, &AtomicU64::new(0));
        assert_eq!(get(5, right), Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), b"hello");
        assert!(get(5, &right.replace('2', "3")).is_err());
        assert!(get(4, right).is_err() && get(6, right).is_err());
        std::fs::remove_file(to).unwrap();
    }
}
