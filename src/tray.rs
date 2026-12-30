//! Life outside the window: the tray icon, and one running copy at a time.
//! Windows only; elsewhere closing the window ends the program.

use std::sync::mpsc::Sender;

use eframe::egui;

#[derive(Debug, PartialEq)]
pub enum Event {
    #[cfg_attr(not(windows), allow(dead_code))]
    Show,
    #[cfg_attr(not(windows), allow(dead_code))]
    Update,
    Quit,
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_: &egui::Context, _: Sender<Event>) -> Option<Tray> {
        None
    }
}

#[cfg(not(windows))]
pub fn already_running(_: Option<&std::path::Path>) -> bool {
    false
}

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows::core::w;

    use super::*;

    pub struct Tray(#[allow(dead_code)] TrayIcon);

    impl Tray {
        /// Has to be called on the thread that runs the window.
        pub fn new(ctx: &egui::Context, events: Sender<Event>) -> Option<Tray> {
            let send = {
                let ctx = ctx.clone();
                move |e| {
                    let _ = events.send(e);
                    ctx.request_repaint();
                }
            };
            let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/32x32.png")).ok()?;
            let icon = Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()?;
            let [open, update, quit] = ["Open Canvas Board", "Check for updates", "Quit"].map(|t| MenuItem::new(t, true, None));
            let menu = Menu::with_items(&[&open, &update, &PredefinedMenuItem::separator(), &quit]).ok()?;
            let (open, update, on_menu) = (open.id().clone(), update.id().clone(), send.clone());
            MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
                on_menu(if e.id == open { Event::Show } else if e.id == update { Event::Update } else { Event::Quit })
            })));
            let on_icon = send.clone();
            TrayIconEvent::set_event_handler(Some(move |e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    on_icon(Event::Show);
                }
            }));
            let tray = TrayIconBuilder::new()
                .with_icon(icon)
                .with_tooltip("Canvas Board")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .inspect_err(|e| eprintln!("no tray icon: {e}"))
                .ok()?;

            if let Some(&h) = FIRST.get() {
                std::thread::spawn(move || {
                    while unsafe { WaitForSingleObject(HANDLE(h as _), INFINITE) }.0 == 0 {
                        send(Event::Show);
                    }
                });
            }
            Some(Tray(tray))
        }
    }

    static FIRST: OnceLock<isize> = OnceLock::new();

    /// If a copy is running (perhaps in the tray), brings it to the front with this folder
    /// and returns true.
    pub fn already_running(folder: Option<&Path>) -> bool {
        unsafe {
            let Ok(h) = CreateEventW(None, false, false, w!("Local\\canvas-board-2")) else { return false };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                let _ = FIRST.set(h.0 as isize);
                return false;
            }
            crate::store::hand_over(folder);
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            SetEvent(h).is_ok()
        }
    }
}
