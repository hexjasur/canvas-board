pub mod media;
mod server;
mod state;

use std::path::PathBuf;

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, RunEvent, State, WindowEvent,
};

use state::{AppState, RecentEntry, Shared};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AppStateDto {
    root: Option<String>,
    root_name: Option<String>,
    recents: Vec<RecentEntry>,
}

fn to_dto(s: &AppState) -> AppStateDto {
    AppStateDto {
        root: s.root.as_ref().map(|p| p.display().to_string()),
        root_name: s.root.as_ref().map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.display().to_string())
        }),
        recents: s.recents.clone(),
    }
}

/// Shared by the `pick_folder` / `open_recent` commands and by the
/// window's native drag-and-drop handler: kills the previous bundled
/// server, starts a new one rooted at `path`, persists it as the current
/// + most-recent folder, and points the window at the fresh server once
/// it is ready. Runs synchronously (a few hundred ms to a couple of
/// seconds) — callers invoke it off the main thread.
fn switch_folder(app: &AppHandle, path: PathBuf) -> Result<AppStateDto, String> {
    if !path.is_dir() {
        return Err("That path is not a folder.".into());
    }

    let shared = app.state::<Shared>();
    let old_child = {
        let mut st = shared.lock().unwrap();
        st.root = Some(path.clone());
        state::touch_recent(&mut st, &path);
        st.child.take()
    };
    if let Some(child) = old_child {
        server::kill(child);
    }

    let (child, port) = server::spawn(app, &path)?;

    let dto = {
        let mut st = shared.lock().unwrap();
        st.child = Some(child);
        st.port = Some(port);
        state::save(app, &st);
        to_dto(&st)
    };

    if let Some(w) = app.get_webview_window("main") {
        let url = format!("http://127.0.0.1:{port}").parse().unwrap();
        let _ = w.navigate(url);
        let _ = w.show();
    }
    let _ = app.emit("canvas-board://root-changed", dto.clone());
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
async fn open_recent(app: AppHandle, path: String) -> Result<AppStateDto, String> {
    switch_folder(&app, PathBuf::from(path))
}

#[tauri::command]
fn remove_recent(app: AppHandle, path: String, shared: State<'_, Shared>) -> AppStateDto {
    let mut st = shared.lock().unwrap();
    st.recents.retain(|r| r.path != path);
    state::save(&app, &st);
    to_dto(&st)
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
            // a second launch (e.g. double-clicking the icon again) just
            // refocuses the existing window instead of starting a second
            // bundled server.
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
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let initial = state::load(&handle);
            app.manage::<Shared>(std::sync::Mutex::new(initial));

            build_tray(&handle)?;

            // Window-level native drag & drop: dropping a folder anywhere on
            // the window switches the board to it, same as picking it or
            // clicking a recent.
            if let Some(window) = app.get_webview_window("main") {
                let drop_handle = handle.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                        if let Some(folder) = paths.iter().find(|p| p.is_dir()).cloned() {
                            let app = drop_handle.clone();
                            std::thread::spawn(move || {
                                if let Err(e) = switch_folder(&app, folder) {
                                    eprintln!("[canvas-board] drop failed: {e}");
                                }
                            });
                        }
                    }
                });
            }

            // Boot the bundled server immediately, using the last folder the
            // user picked (or a harmless empty placeholder, which makes the
            // board fall back to its built-in demo content). The frontend
            // asks `get_app_state` once it loads to know whether a real
            // folder has ever been chosen, and shows the picker overlay if
            // not.
            let boot_handle = handle.clone();
            std::thread::spawn(move || {
                // Reopen the last folder the user had open. If none was saved (or it was
                // deleted), fall back to the empty placeholder so the picker is shown.
                let root = {
                    let shared = boot_handle.state::<Shared>();
                    let saved = shared.lock().unwrap().root.clone();
                    saved.unwrap_or_else(|| state::placeholder_root(&boot_handle))
                };

                match server::spawn(&boot_handle, &root) {
                    Ok((child, port)) => {
                        {
                            let shared = boot_handle.state::<Shared>();
                            let mut st = shared.lock().unwrap();
                            st.child = Some(child);
                            st.port = Some(port);
                        }
                        if let Some(w) = boot_handle.get_webview_window("main") {
                            let url = format!("http://127.0.0.1:{port}").parse().unwrap();
                            let _ = w.navigate(url);
                            let _ = w.show();
                        }
                    }
                    Err(e) => {
                        eprintln!("[canvas-board] failed to start bundled server: {e}");
                        if let Some(w) = boot_handle.get_webview_window("main") {
                            let _ = w.show();
                        }
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window just hides it (the app keeps running in the
            // tray); the tray's "Quit" item is the only thing that actually
            // exits, so the bundled server and its port are released
            // cleanly either way (see the RunEvent::Exit handler below).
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
        .run(|app_handle, event| {
            if let RunEvent::Exit = event {
                if let Some(shared) = app_handle.try_state::<Shared>() {
                    if let Some(child) = shared.lock().unwrap().child.take() {
                        server::kill(child);
                    }
                }
            }
        });
}
