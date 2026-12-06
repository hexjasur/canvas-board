use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_shell::process::CommandChild;
use tauri_plugin_shell::ShellExt;

/// Asks the OS for a free TCP port by binding to port 0, then releasing it.
/// Small race window before the sidecar binds it, acceptable for a
/// single-user desktop app.
fn free_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .unwrap_or(3100)
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    false
}

/// Per-folder cache directory in the app data folder (always writable), so
/// each media root keeps its own dims/thumbnail cache.
fn cache_dir_for(app: &AppHandle, root: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    root.display().to_string().hash(&mut h);
    app.path()
        .app_data_dir()
        .expect("app data dir is always available")
        .join("cache")
        .join(format!("{:016x}", h.finish()))
}

fn server_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .resource_dir()
        .expect("resource dir is always available")
        .join("server")
}

/// Spawns the bundled Next.js standalone server (via the Node sidecar binary)
/// with MEDIA_ROOT pointed at `root`, and blocks (on a background thread, by
/// caller convention) until it is accepting connections.
///
/// Returns the child process handle and the port it is listening on.
pub fn spawn(app: &AppHandle, root: &Path) -> Result<(CommandChild, u16), String> {
    let port = free_port();
    let dir = server_dir(app);
    let cache_dir = cache_dir_for(app, root);
    let _ = std::fs::create_dir_all(&cache_dir);

    let sidecar = app
        .shell()
        .sidecar("node")
        .map_err(|e| e.to_string())?
        .current_dir(dir)
        .args(["server.js"])
        .envs([
            ("PORT", port.to_string()),
            ("HOSTNAME", "127.0.0.1".to_string()),
            ("NODE_ENV", "production".to_string()),
            ("MEDIA_ROOT", root.display().to_string()),
            // the desktop app never shows demo templates; it asks for a folder instead
            ("CANVAS_DEMO", "off".to_string()),
            ("CANVAS_STATE_DIR", cache_dir.display().to_string()),
        ]);

    let (mut rx, child) = sidecar.spawn().map_err(|e| e.to_string())?;

    // Drain the sidecar's stdio on a background thread so its pipes never
    // fill up and stall the process; forward stderr to our own log.
    // Also append the server's output to <app data>/server.log so a failed start
    // can be diagnosed from the installed app (no console window on Windows).
    let log_path = app
        .path()
        .app_data_dir()
        .expect("app data dir is always available")
        .join("server.log");
    let _ = std::fs::create_dir_all(log_path.parent().unwrap());
    tauri::async_runtime::spawn(async move {
        use std::io::Write;
        use tauri_plugin_shell::process::CommandEvent;
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).ok();
        if let Some(f) = log.as_mut() {
            let _ = writeln!(f, "--- server start on port {port} ---");
        }
        while let Some(event) = rx.recv().await {
            let (tag, line) = match event {
                CommandEvent::Stderr(l) => ("stderr", l),
                CommandEvent::Stdout(l) => ("stdout", l),
                CommandEvent::Error(e) => ("error", e.into_bytes()),
                CommandEvent::Terminated(t) => {
                    let msg = format!("terminated code={:?} signal={:?}", t.code, t.signal);
                    ("exit", msg.into_bytes())
                }
                _ => continue,
            };
            let text = String::from_utf8_lossy(&line).to_string();
            eprintln!("[canvas-board server] {text}");
            if let Some(f) = log.as_mut() {
                let _ = writeln!(f, "[{tag}] {text}");
            }
        }
    });

    if !wait_for_port(port, Duration::from_secs(20)) {
        return Err("The bundled server did not start in time.".into());
    }
    Ok((child, port))
}

pub fn kill(child: CommandChild) {
    let _ = child.kill();
}
