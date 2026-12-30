//! Offers a newer version; nothing is installed without a click.

use super::*;
use crate::update::{self, Release, VERSION};

const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug)]
enum Event {
    Checked(Result<Option<Release>, String>),
    Downloaded(Result<PathBuf, String>),
}

pub(super) struct Updates {
    tx: Sender<Event>,
    rx: Receiver<Event>,
    asked: Option<Instant>,
    /// the user asked, so also say when there is nothing or something went wrong
    aloud: bool,
    found: Option<Release>,
    loading: bool,
    percent: Arc<std::sync::atomic::AtomicU64>,
}

impl Default for Updates {
    fn default() -> Self {
        std::thread::spawn(update::clean_up);
        let (tx, rx) = channel();
        Updates { tx, rx, asked: None, aloud: false, found: None, loading: false, percent: Arc::default() }
    }
}

impl App {
    pub(super) fn check_updates(&mut self, aloud: bool) {
        let u = &mut self.updates;
        u.asked = Some(Instant::now());
        u.aloud = aloud;
        let (tx, ctx) = (u.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Event::Checked(update::check()));
            ctx.request_repaint();
        });
        if aloud {
            self.say("Looking for updates…");
        }
    }

    /// Also runs while the window is hidden.
    pub(super) fn follow_updates(&mut self) {
        if self.session.updates && self.updates.asked.is_none_or(|t| t.elapsed() > DAY) {
            self.check_updates(false);
        }
        while let Ok(e) = self.updates.rx.try_recv() {
            if self.stats {
                println!("update: {e:?}");
            }
            match e {
                Event::Checked(Ok(Some(r))) => {
                    let go = r.can_install() && update::test_source().is_some();
                    self.updates.found = Some(r);
                    if go {
                        self.get_update();
                    }
                }
                Event::Checked(Ok(None)) if self.updates.aloud => self.say(format!("Canvas Board {VERSION} is the newest version")),
                Event::Checked(Err(e)) if self.updates.aloud => self.say(format!("Could not look for updates: {e}")),
                Event::Checked(_) => {}
                Event::Downloaded(got) => {
                    self.updates.loading = false;
                    // the setup starts the new version, which reads what is saved here
                    self.save_now();
                    let _ = store::save(&store::session_file(), &self.session);
                    match got.and_then(|file| update::install(&file).map_err(|e| e.to_string())) {
                        Ok(()) => self.quit(),
                        Err(e) => self.say(format!("Could not update: {e}")),
                    }
                }
            }
        }
    }

    fn get_update(&mut self) {
        let u = &mut self.updates;
        let Some(r) = u.found.clone().filter(|_| !u.loading) else { return };
        u.loading = true;
        u.percent.store(0, Ordering::Relaxed);
        let (tx, ctx, percent) = (u.tx.clone(), self.ctx.clone(), u.percent.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Event::Downloaded(r.download(&percent)));
            ctx.request_repaint();
        });
    }

    pub(super) fn update_bar(&mut self, ui: &egui::Ui, at: Pos2) {
        let Some(r) = self.updates.found.clone().filter(|_| self.viewer.is_none()) else { return };
        let (mut go, mut news, mut later) = (false, false, false);
        egui::Area::new(egui::Id::unique("update")).order(egui::Order::Middle).pivot(Align2::RIGHT_TOP).fixed_pos(at).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, ACC)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(14, 11)).show(ui, |ui| {
                ui.label(RichText::new(format!("Canvas Board {} is out", r.version)).strong());
                ui.label(RichText::new(format!("You have {VERSION}.")).color(DIM));
                ui.add_space(6.0);
                if self.updates.loading {
                    let done = self.updates.percent.load(Ordering::Relaxed) as f32 / 100.0;
                    ui.add(egui::ProgressBar::new(done).desired_width(230.0).fill(ACC.gamma_multiply(0.5)).show_percentage());
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return;
                }
                ui.horizontal(|ui| {
                    if r.can_install() {
                        go = ui.button("Update and restart").clicked();
                        news = ui.button("What's new").clicked();
                    } else {
                        news = ui.button("Open the download page").clicked();
                    }
                    later = ui.button("Later").clicked();
                });
            });
        });
        if go {
            self.get_update();
        }
        if news && let Err(e) = open_external(Path::new(&r.page)) {
            self.say(e.to_string());
        }
        if later {
            self.updates.found = None;
        }
    }

    pub(super) fn update_buttons(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        if ui.button("Check for updates").clicked() {
            self.check_updates(true);
            ui.close();
        }
        if ui.checkbox(&mut self.session.updates, "Check every day").changed() {
            let _ = store::save(&store::session_file(), &self.session);
        }
    }
}
