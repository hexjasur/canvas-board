//! One picture or video over the whole window, and the slideshow.

use super::*;
use crate::video::{self, Cmd, Player};

pub(super) struct Viewer {
    pub item: usize,
    image: Option<egui::TextureHandle>,
    failed: bool,
    load: Option<Receiver<Option<egui::ColorImage>>>,
    zoom: f32,
    pan: egui::Vec2,
    film: Option<Film>,
    /// when the picture appeared, for the slideshow
    since: Option<Instant>,
}

struct Film {
    player: Player,
    time: f64,
    length: f64,
    playing: bool,
    speed: f64,
    error: Option<String>,
    /// started over, which the slideshow takes as its cue
    looped: bool,
    moved: Instant,
}

const SPEEDS: [f64; 6] = [1.0, 1.25, 1.5, 2.0, 0.25, 0.5];
const SLIDE_SECS: f32 = 4.0;

pub(super) fn color_image(img: image::DynamicImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img.into_rgba8())
}

pub(super) fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl App {
    pub(super) fn open_item(&mut self, i: usize) {
        let it = &self.items[i];
        let mut v = Viewer { item: i, image: None, failed: false, load: None, zoom: 1.0, pan: egui::Vec2::ZERO, film: None, since: None };
        if it.video && Player::HERE {
            let ctx = self.ctx.clone();
            let volume = if self.session.muted { 0.0 } else { self.session.volume };
            let player = Player::open(&it.path, volume, move || ctx.request_repaint());
            v.film = Some(Film { player, time: 0.0, length: it.secs as f64, playing: true, speed: 1.0, error: None, looped: false, moved: Instant::now() });
        } else {
            let (tx, rx) = channel();
            let (path, movie, ctx) = (it.path.clone(), it.video, self.ctx.clone());
            let max = self.ctx.input(|i| i.max_texture_side).min(8192) as u32;
            std::thread::spawn(move || {
                let made = std::panic::catch_unwind(|| {
                    let img = if movie { video::poster(&path)? } else { media::decode(&path)? };
                    Some(color_image(if img.width().max(img.height()) > max { media::shrink(&img, max)? } else { img }))
                });
                let _ = tx.send(made.ok().flatten());
                ctx.request_repaint();
            });
            v.load = Some(rx);
        }
        self.viewer = Some(v);
    }

    pub(super) fn close_viewer(&mut self) {
        self.viewer = None;
        self.slideshow = false;
        if self.ctx.input(|i| i.viewport().fullscreen == Some(true)) {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
    }

    pub(super) fn start_slideshow(&mut self) {
        let first = if self.selected.len() == 1 { self.selected.iter().next().copied() } else { None };
        let Some(i) = first.or_else(|| self.layout.order.iter().copied().find(|&i| self.on_board(i))) else { return };
        self.open_item(i);
        self.slideshow = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
    }

    fn on_board(&self, i: usize) -> bool {
        self.layout.pos[i].is_some() && self.active[i]
    }

    /// Next or previous in the order of the layout.
    pub(super) fn step_viewer(&mut self, step: i32) {
        let Some(v) = &self.viewer else { return };
        let list: Vec<usize> = self.layout.order.iter().copied().filter(|&i| self.on_board(i) || i == v.item).collect();
        let at = list.iter().position(|&i| i == v.item).unwrap_or(0) as i32;
        let next = list.get((at + step).rem_euclid(list.len().max(1) as i32) as usize).copied();
        if let Some(i) = next.filter(|&i| i != v.item) {
            self.open_item(i);
        }
    }

    pub(super) fn viewer_keys(&mut self, ui: &egui::Ui) {
        let pressed = |k| ui.input(|i| i.key_pressed(k));
        let (shift, copy) = ui.input(|i| (i.modifiers.shift, i.events.iter().any(|e| matches!(e, egui::Event::Copy))));
        let step = pressed(Key::ArrowRight) as i32 - pressed(Key::ArrowLeft) as i32;
        let jump = if shift { step } else { 0 } + pressed(Key::L) as i32 - pressed(Key::J) as i32;
        let Some(v) = &mut self.viewer else { return };
        let item = v.item;
        if let Some(f) = &mut v.film {
            if pressed(Key::Space) || pressed(Key::K) {
                f.toggle();
            }
            if jump != 0 {
                f.seek(f.time + jump as f64 * 5.0);
            }
            if pressed(Key::M) {
                self.session.muted ^= true;
                f.player.send(Cmd::Volume(if self.session.muted { 0.0 } else { self.session.volume }));
                f.moved = Instant::now();
            }
        }
        if pressed(Key::P) {
            self.slideshow ^= true;
            self.say(if self.slideshow { "Slideshow on" } else { "Slideshow off" });
        }
        if copy {
            self.copy(&[item]);
        }
        if pressed(Key::F2) {
            self.close_viewer();
            self.ask_rename(item);
        } else if pressed(Key::Escape) {
            self.close_viewer();
        } else if step != 0 && !shift {
            self.step_viewer(step);
        }
    }

    pub(super) fn show_viewer(&mut self, ui: &mut egui::Ui, full: Rect, screen: Vec2) {
        let Some(v) = &mut self.viewer else { return };
        let ctx = ui.ctx().clone();
        if let Some(rx) = &v.load
            && let Ok(img) = rx.try_recv()
        {
            v.load = None;
            v.failed = img.is_none();
            v.image = img.map(|i| ctx.load_texture("viewer", i, egui::TextureOptions::LINEAR));
            v.since = Some(Instant::now());
        }
        if let Some(f) = &mut v.film {
            let mut s = f.player.status.lock().unwrap();
            if let Some(frame) = s.frame.take() {
                match &mut v.image {
                    Some(t) => t.set(frame, egui::TextureOptions::LINEAR),
                    None => v.image = Some(ctx.load_texture("video", frame, egui::TextureOptions::LINEAR)),
                }
            }
            if s.length > 0.0 {
                f.length = s.length;
            }
            f.looped |= s.playing && s.time + 0.5 < f.time && f.time > f.length - 1.0;
            (f.time, f.playing) = (s.time, s.playing);
            if s.error.is_some() && f.error.is_none() {
                f.error = s.error.clone();
                v.failed = true;
                v.since = Some(Instant::now());
            }
        }

        let (item, movie) = (v.item, self.items[v.item].video);
        let it = &self.items[item];
        let (mut close, mut outside, mut fullscreen) = (false, false, false);
        let session = &mut self.session;
        let r = egui::Area::new(egui::Id::unique("viewer")).order(egui::Order::Middle).fixed_pos(full.min).show(&ctx, |ui| {
            let r = ui.allocate_rect(full, Sense::click_and_drag());
            ui.painter().rect_filled(full, 0.0, Color32::from_black_alpha(238));
            let mut on_picture = false;
            if let Some(t) = &v.image {
                let size = t.resolution_vec2();
                let is_full = ui.input(|i| i.viewport().fullscreen == Some(true));
                let room = full.shrink(if is_full { 0.0 } else { 48.0 }).size() / size;
                // small videos are enlarged, small pictures are not
                let fit = room.min_elem().min(if v.film.is_some() { 4.0 } else { 1.0 });
                if let Some(p) = r.hover_pos() {
                    let k = ui.input(|i| (i.smooth_scroll_delta().y * 0.004).exp() * i.zoom_delta());
                    if k != 1.0 {
                        let next = (v.zoom * k).clamp(1.0, 24.0);
                        // keep the point under the cursor still
                        v.pan = (p - full.center()) - ((p - full.center()) - v.pan) * (next / v.zoom);
                        v.zoom = next;
                    }
                }
                v.pan += r.drag_delta();
                if v.zoom <= 1.0 {
                    v.pan = egui::Vec2::ZERO;
                }
                let at = Rect::from_center_size(full.center() + v.pan, size * fit * v.zoom);
                ui.painter().image(t.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                on_picture = r.interact_pointer_pos().is_some_and(|p| at.contains(p));
            } else if v.failed {
                let why = v.film.as_ref().and_then(|f| f.error.as_deref()).unwrap_or("This format can't be shown");
                ui.painter().text(full.center() - egui::vec2(0.0, 26.0), Align2::CENTER_CENTER, why, FontId::proportional(18.0), DIM);
            } else {
                ui.put(Rect::from_center_size(full.center(), egui::vec2(30.0, 30.0)), egui::Spinner::new().size(30.0).color(ACC));
            }
            if v.failed || (movie && v.film.is_none()) {
                let at = if v.failed { full.center() + egui::vec2(0.0, 18.0) } else { full.center_bottom() - egui::vec2(0.0, 24.0) };
                outside = ui.put(Rect::from_center_size(at, egui::vec2(220.0, 32.0)), egui::Button::new("Open in another program")).clicked();
            }
            fullscreen = r.double_clicked();
            if r.clicked() {
                match &mut v.film {
                    Some(f) if on_picture => f.toggle(),
                    _ => close = !on_picture && !outside,
                }
            }
            let mut quiet = false;
            if let Some(f) = v.film.as_mut().filter(|f| f.error.is_none()) {
                if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down()) {
                    f.moved = Instant::now();
                }
                quiet = f.playing && f.moved.elapsed().as_secs_f32() > 2.5;
                if quiet {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                } else {
                    controls(ui, full, f, session);
                }
            }
            if !quiet {
                let size = if it.w > 0 { format!("   {}×{}", it.w, it.h) } else { String::new() };
                let text = ui.painter().layout_no_wrap(format!("{}{size}", it.id), FontId::monospace(12.0), DIM);
                let at = Align2::CENTER_CENTER.anchor_size(full.center_top() + egui::vec2(0.0, 22.0), text.size());
                ui.painter().rect_filled(at.expand2(egui::vec2(10.0, 5.0)), 3.0, Color32::from_black_alpha(150));
                ui.painter().galley(at.min, text, DIM);
            }
            r
        });

        let done = self.slideshow
            && match &v.film {
                Some(f) if f.error.is_none() => f.looped,
                _ => v.since.is_some_and(|t| t.elapsed().as_secs_f32() > SLIDE_SECS),
            };
        if self.slideshow {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        r.inner.context_menu(|ui| self.tile_menu(ui, &[item], screen));
        if fullscreen {
            self.toggle_fullscreen();
        }
        if outside {
            self.open_outside(item);
        }
        if close {
            self.close_viewer();
        } else if done {
            self.step_viewer(1);
        }
    }

    pub(super) fn toggle_fullscreen(&self) {
        let now = self.ctx.input(|i| i.viewport().fullscreen == Some(true));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!now));
    }
}

impl Film {
    fn toggle(&mut self) {
        self.playing ^= true;
        self.player.status.lock().unwrap().playing = self.playing;
        self.player.send(Cmd::Play(self.playing));
        self.moved = Instant::now();
    }

    fn seek(&mut self, t: f64) {
        self.time = t.clamp(0.0, (self.length - 0.05).max(0.0));
        self.player.status.lock().unwrap().time = self.time;
        self.player.send(Cmd::Seek(self.time));
        self.moved = Instant::now();
    }
}

/// Play, time line, speed and volume along the bottom.
fn controls(ui: &mut egui::Ui, full: Rect, f: &mut Film, session: &mut Session) {
    let bar = Rect::from_center_size(full.center_bottom() - egui::vec2(0.0, 38.0), egui::vec2((full.width() - 32.0).min(860.0), 44.0));
    ui.painter().rect(bar, 6.0, PANEL.gamma_multiply(0.92), Stroke::new(1.0, LINE), StrokeKind::Inside);
    // clicks beside the buttons should not reach the picture
    ui.interact(bar, egui::Id::unique("bar"), Sense::click_and_drag());
    let y = bar.center().y;
    let spot = |x: f32, w: f32| Rect::from_min_max(pos2(x, bar.min.y), pos2(x + w, bar.max.y));

    let b = spot(bar.min.x + 6.0, 36.0);
    let play = ui.interact(b, egui::Id::unique("play"), Sense::click()).on_hover_text("Space");
    let ink = |r: &egui::Response| if r.hovered() { ACC } else { TEXT };
    let c = b.center();
    if f.playing {
        for x in [-4.0, 4.0] {
            ui.painter().rect_filled(Rect::from_center_size(c + egui::vec2(x, 0.0), egui::vec2(4.0, 14.0)), 0.0, ink(&play));
        }
    } else {
        let corners = vec![c + egui::vec2(-5.0, -8.0), c + egui::vec2(8.0, 0.0), c + egui::vec2(-5.0, 8.0)];
        ui.painter().add(egui::Shape::convex_polygon(corners, ink(&play), Stroke::NONE));
    }
    if play.clicked() {
        f.toggle();
    }

    let mono = FontId::monospace(12.0);
    let time = ui.painter().text(pos2(b.max.x + 6.0, y), Align2::LEFT_CENTER, format!("{} / {}", clock(f.time), clock(f.length)), mono.clone(), DIM);

    // from the right: volume, speaker, speed
    let volume = spot(bar.max.x - 92.0, 76.0);
    let level = if session.muted { 0.0 } else { session.volume as f32 };
    if let Some(v) = slider(ui, "volume", volume, level) {
        session.volume = v as f64;
        session.muted = false;
        f.player.send(Cmd::Volume(v as f64));
        f.moved = Instant::now();
    }
    let s = spot(volume.min.x - 34.0, 28.0);
    let mute = ui.interact(s, egui::Id::unique("mute"), Sense::click()).on_hover_text("M");
    let (c, color) = (s.center(), if session.muted { DIM } else { ink(&mute) });
    ui.painter().rect_filled(Rect::from_center_size(c - egui::vec2(6.0, 0.0), egui::vec2(5.0, 7.0)), 0.0, color);
    ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-5.0, -3.0), c + egui::vec2(1.0, -8.0), c + egui::vec2(1.0, 8.0), c + egui::vec2(-5.0, 3.0)], color, Stroke::NONE));
    if session.muted {
        ui.painter().line_segment([c + egui::vec2(-10.0, 9.0), c + egui::vec2(8.0, -9.0)], Stroke::new(1.5, ACC));
    }
    if mute.clicked() {
        session.muted ^= true;
        f.player.send(Cmd::Volume(if session.muted { 0.0 } else { session.volume }));
    }
    let s = spot(s.min.x - 48.0, 44.0);
    let speed = ui.interact(s, egui::Id::unique("speed"), Sense::click()).on_hover_text("Speed");
    ui.painter().text(s.center(), Align2::CENTER_CENTER, format!("{}×", f.speed), mono, if f.speed == 1.0 { ink(&speed) } else { ACC });
    if speed.clicked() {
        f.speed = SPEEDS[(SPEEDS.iter().position(|&x| x == f.speed).unwrap_or(0) + 1) % SPEEDS.len()];
        f.player.send(Cmd::Speed(f.speed));
    }

    let line = Rect::from_min_max(pos2(time.max.x + 16.0, bar.min.y), pos2(s.min.x - 10.0, bar.max.y));
    if let Some(p) = slider(ui, "line", line, (f.time / f.length.max(0.01)) as f32) {
        f.seek(p as f64 * f.length);
    }
}

/// Returns the new value while it is being dragged.
fn slider(ui: &mut egui::Ui, id: &str, area: Rect, value: f32) -> Option<f32> {
    let r = ui.interact(area, egui::Id::unique(id), Sense::click_and_drag());
    let track = Rect::from_center_size(area.center(), egui::vec2(area.width(), 4.0));
    let x = track.min.x + track.width() * value.clamp(0.0, 1.0);
    ui.painter().rect_filled(track, 2.0, Color32::from_gray(70));
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), 2.0, ACC);
    ui.painter().circle_filled(pos2(x, track.center().y), if r.hovered() || r.dragged() { 6.5 } else { 4.5 }, TEXT);
    let p = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked())?;
    Some(((p.x - track.min.x) / track.width()).clamp(0.0, 1.0))
}
