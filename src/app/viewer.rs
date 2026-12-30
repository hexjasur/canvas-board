//! One picture or video over the whole window: stepping, swiping, zooming, turning, the row
//! of thumbnails and the slideshow.

use super::pictures::{Icons, Motion, Shots, Thumbs, key};
use super::*;
use crate::video::{Cmd, Player};

pub(super) struct Viewer {
    pub item: usize,
    /// what was opened first; closing on another one shows where that is on the board
    opened: String,
    shots: Shots,
    thumbs: Thumbs,
    film: Option<Film>,
    motion: Option<Motion>,
    /// the film or the moving picture was started
    started: bool,
    arrived: Instant,
    /// stepping quickly: wait a moment before reading files that may be skipped
    hurry: bool,
    /// when the picture appeared, for the slideshow
    since: Option<Instant>,

    /// points per pixel of the picture; None = as large as fits
    scale: Option<f32>,
    pan: egui::Vec2,
    /// a wish to zoom: by this factor (0 = all of it, -1 = switch to 100 %) around this point
    zoom_by: Option<(f32, Option<Pos2>)>,
    /// quarter turns to the right, applied after mirroring
    turn: i32,
    mirror: bool,
    /// what is on screen, on its way to the values above
    now: Option<Look>,

    /// distance still to go after a step
    slide: f32,
    swipe: egui::Vec2,
    sideways: Option<bool>,
    /// 0 to 1 while the viewer, or a picture picked from the row, fades in
    open: f32,
    fade: f32,

    /// index in the middle of the row of thumbnails, and whether the user moved it
    row: f32,
    row_held: bool,
    info: bool,
    facts: Option<(String, Vec<(&'static str, String)>)>,
    /// last sign of the mouse; the bars hide when it rests
    moved: Instant,
    on_bars: bool,
    made_full: bool,
    /// nothing of the board can be seen
    pub covers: bool,
}

#[derive(Clone, Copy)]
struct Look {
    scale: f32,
    pan: egui::Vec2,
    angle: f32,
}

struct Film {
    player: Player,
    tex: Option<egui::TextureHandle>,
    time: f64,
    length: f64,
    playing: bool,
    speed: f64,
    error: Option<String>,
    /// started over, which the slideshow takes as its cue
    looped: bool,
}

const SPEEDS: [f64; 6] = [1.0, 1.25, 1.5, 2.0, 0.25, 0.5];
const SLIDE_SECS: [f32; 5] = [2.0, 4.0, 6.0, 10.0, 20.0];
const BAR: f32 = 48.0;
const ROW: f32 = 78.0;
/// Width and height of a thumbnail, and the distance between two.
const CELL: egui::Vec2 = egui::vec2(82.0, 58.0);
const CELL_STEP: f32 = 88.0;
const INFO: f32 = 280.0;

enum Do {
    Step(i32),
    Jump(usize),
    Zoom(f32),
    /// between everything visible and 100 %
    Toggle(Option<Pos2>),
    Turn(i32),
    Mirror(bool),
    Slideshow,
    Slower,
    Info,
    Strip,
    Trash,
    Outside,
    Full,
    Close,
}

pub(super) fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl App {
    pub(super) fn open_item(&mut self, i: usize) {
        let now = Instant::now();
        self.viewer = Some(Viewer {
            item: i,
            opened: self.items[i].id.clone(),
            shots: Shots::default(),
            thumbs: Thumbs::new(&self.ctx),
            film: None,
            motion: None,
            started: false,
            arrived: now,
            hurry: false,
            since: None,
            scale: None,
            pan: egui::Vec2::ZERO,
            zoom_by: None,
            turn: 0,
            mirror: false,
            now: None,
            slide: 0.0,
            swipe: egui::Vec2::ZERO,
            sideways: None,
            open: 0.0,
            fade: 1.0,
            row: self.viewer_list(i).iter().position(|&k| k == i).unwrap_or(0) as f32,
            row_held: false,
            info: false,
            facts: None,
            moved: now,
            on_bars: false,
            made_full: false,
            covers: false,
        });
    }

    pub(super) fn close_viewer(&mut self) {
        let Some(v) = self.viewer.take() else { return };
        self.slideshow = false;
        if v.made_full {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.back_to = self.items.get(v.item).map(|it| it.id.clone()).filter(|id| *id != v.opened);
    }

    /// After looking through many pictures: shows where the last one is on the board.
    pub(super) fn back_to_tile(&mut self, screen: Vec2) {
        let Some(&i) = self.back_to.take().and_then(|id| self.index.get(&id)) else { return };
        self.selected = HashSet::from([i]);
        if let Some(r) = self.layout.pos[i]
            && self.shape.is_none()
        {
            let at = r.center() * self.cam.z + vec2(self.cam.x, self.cam.y);
            if at.cmplt(Vec2::ZERO).any() || at.cmpgt(screen).any() {
                let p = screen * 0.5 - r.center() * self.cam.z;
                self.fly_to(Cam { x: p.x, y: p.y, z: self.cam.z });
            }
        }
    }

    pub(super) fn start_slideshow(&mut self) {
        let first = if self.selected.len() == 1 { self.selected.iter().next().copied() } else { None };
        let Some(i) = first.or_else(|| self.layout.order.iter().copied().find(|&i| self.on_board(i))) else { return };
        self.open_item(i);
        self.slideshow = true;
        self.toggle_fullscreen();
    }

    fn on_board(&self, i: usize) -> bool {
        self.layout.pos[i].is_some() && self.active[i]
    }

    /// Everything the viewer steps through, in the order of the layout.
    fn viewer_list(&self, open: usize) -> Vec<usize> {
        self.layout.order.iter().copied().filter(|&i| self.on_board(i) || i == open).collect()
    }

    /// Next or previous in the order of the layout.
    pub(super) fn step_viewer(&mut self, step: i32) {
        let Some(v) = &self.viewer else { return };
        let list = self.viewer_list(v.item);
        let at = list.iter().position(|&i| i == v.item).unwrap_or(0) as i32;
        let Some(&i) = list.get((at + step).rem_euclid(list.len().max(1) as i32) as usize) else { return };
        self.show_item(i, step);
    }

    /// `step`: from which side the picture comes; 0 = it fades in.
    fn show_item(&mut self, i: usize, step: i32) {
        let width = self.ctx.content_rect().width();
        let Some(v) = self.viewer.as_mut().filter(|v| v.item != i) else { return };
        v.slide = if step.abs() == 1 && v.slide.abs() < width * 0.3 { v.slide + v.swipe.x + step as f32 * (width + GAP) } else { 0.0 };
        v.fade = if step == 0 { 0.0 } else { 1.0 };
        v.hurry = v.arrived.elapsed().as_millis() < 180;
        v.arrived = Instant::now();
        (v.item, v.swipe, v.sideways, v.film, v.motion) = (i, egui::Vec2::ZERO, None, None, None);
        (v.started, v.since, v.row_held) = (false, None, false);
        (v.scale, v.pan, v.turn, v.mirror, v.now) = (None, egui::Vec2::ZERO, 0, false, None);
    }

    /// Files are about to be deleted: move on to one that stays.
    pub(super) fn viewer_leaves(&mut self, ids: &[String]) {
        let Some(v) = &self.viewer else { return };
        if !ids.contains(&self.items[v.item].id) {
            return;
        }
        let list = self.viewer_list(v.item);
        let at = list.iter().position(|&i| i == v.item).unwrap_or(0);
        let stays = |i: &&usize| !ids.contains(&self.items[**i].id);
        match list[at..].iter().find(stays).or(list[..at].iter().rev().find(stays)).copied() {
            Some(i) => self.show_item(i, 0),
            None => self.close_viewer(),
        }
    }

    pub(super) fn viewer_keys(&mut self, ui: &egui::Ui) {
        let pressed = |k| ui.input(|i| i.key_pressed(k));
        let (shift, copy) = ui.input(|i| (i.modifiers.shift, i.events.iter().any(|e| matches!(e, egui::Event::Copy))));
        // the list of shortcuts takes Esc for itself
        if self.help {
            return;
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "?"))) {
            self.help = true;
        }
        let step = pressed(Key::ArrowRight) as i32 - pressed(Key::ArrowLeft) as i32;
        let jump = if shift { step } else { 0 } + pressed(Key::L) as i32 - pressed(Key::J) as i32;
        let Some(v) = &mut self.viewer else { return };
        let item = v.item;
        let film = v.film.is_some();
        if let Some(f) = &mut v.film {
            if pressed(Key::Space) || pressed(Key::K) {
                f.toggle();
                v.moved = Instant::now();
            }
            if jump != 0 {
                f.seek(f.time + jump as f64 * 5.0);
                v.moved = Instant::now();
            }
            if pressed(Key::M) {
                self.session.muted ^= true;
                f.player.send(Cmd::Volume(if self.session.muted { 0.0 } else { self.session.volume }));
                v.moved = Instant::now();
            }
        }
        if copy {
            self.copy(&[item]);
        }
        let list = self.viewer_list(item);
        let far = pressed(Key::PageDown) as i32 - pressed(Key::PageUp) as i32;
        let back = ui.input(|i| i.pointer.button_pressed(PointerButton::Extra1)) as i32;
        let on = ui.input(|i| i.pointer.button_pressed(PointerButton::Extra2)) as i32;
        let zoom = (pressed(Key::Plus) || pressed(Key::Equals)) as i32 - pressed(Key::Minus) as i32;
        let mut todo = vec![];
        if pressed(Key::F2) {
            self.close_viewer();
            return self.ask_rename(item);
        }
        if pressed(Key::Escape) {
            todo.push(Do::Close);
        }
        if step != 0 && !(shift && film) {
            todo.push(Do::Step(step));
        }
        if on != back || (pressed(Key::Space) && !film) {
            todo.push(Do::Step(if back > on { -1 } else { 1 }));
        }
        if far != 0
            && let Some(at) = list.iter().position(|&i| i == item)
        {
            todo.push(Do::Jump(list[(at as i32 + far * 10).clamp(0, list.len() as i32 - 1) as usize]));
        }
        if pressed(Key::Home) || pressed(Key::End) {
            todo.extend(if pressed(Key::Home) { list.first() } else { list.last() }.map(|&i| Do::Jump(i)));
        }
        if zoom != 0 {
            todo.push(Do::Zoom(1.4f32.powi(zoom)));
        }
        for (k, act) in [
            (Key::Num0, Do::Zoom(0.0)),
            (Key::Num1, Do::Toggle(None)),
            (Key::R, Do::Turn(if shift { -1 } else { 1 })),
            (Key::H, Do::Mirror(false)),
            (Key::V, Do::Mirror(true)),
            (Key::P, Do::Slideshow),
            (Key::I, Do::Info),
            (Key::T, Do::Strip),
            (Key::F, Do::Full),
            (Key::Delete, Do::Trash),
        ] {
            if pressed(k) {
                todo.push(act);
            }
        }
        self.run(todo);
    }

    fn run(&mut self, todo: Vec<Do>) {
        for act in todo {
            let Some(v) = &mut self.viewer else { return };
            let item = v.item;
            match act {
                Do::Step(n) => self.step_viewer(n),
                Do::Jump(i) => self.show_item(i, 0),
                Do::Zoom(k) => v.zoom_by = Some((k, None)),
                Do::Toggle(at) => v.zoom_by = Some((-1.0, at)),
                Do::Turn(n) => {
                    v.turn += n;
                    (v.scale, v.pan) = (None, egui::Vec2::ZERO);
                }
                Do::Mirror(upside) => {
                    // mirroring comes before turning, so what is seen as left and right needs the turn reversed
                    v.mirror ^= true;
                    v.turn = -v.turn + if upside { 2 } else { 0 };
                    if let Some(n) = &mut v.now {
                        n.angle = v.turn as f32 * std::f32::consts::FRAC_PI_2;
                    }
                }
                Do::Slideshow => {
                    self.slideshow ^= true;
                    v.since = v.since.map(|_| Instant::now());
                    self.say(if self.slideshow { "Slideshow on" } else { "Slideshow off" });
                }
                Do::Slower => {
                    let at = SLIDE_SECS.iter().position(|&s| s == self.session.slide_secs).unwrap_or(0);
                    self.session.slide_secs = SLIDE_SECS[(at + 1) % SLIDE_SECS.len()];
                }
                Do::Info => v.info ^= true,
                Do::Strip => self.session.strip ^= true,
                Do::Trash => self.ask_trash(&[item]),
                Do::Outside => self.open_outside(item),
                Do::Full => self.toggle_fullscreen(),
                Do::Close => self.close_viewer(),
            }
        }
    }

    pub(super) fn show_viewer(&mut self, ui: &mut egui::Ui, full: Rect, screen: Vec2) {
        let Some(open) = self.viewer.as_ref().map(|v| v.item) else { return };
        let list = self.viewer_list(open);
        let at = list.iter().position(|&i| i == open).unwrap_or(0);
        let beside = |n: i32| list.get((at as i32 + n).rem_euclid(list.len().max(1) as i32) as usize).copied().filter(|&i| i != open);
        let (before, after) = (beside(-1), beside(1));
        let ctx = ui.ctx().clone();
        let (dt, ppp) = ui.input(|i| (i.stable_dt.min(0.05), i.pixels_per_point));
        let Some(v) = &mut self.viewer else { return };
        let (items, session, icons) = (&self.items, &mut self.session, &mut self.icons);
        let it = &items[open];
        let mut todo = vec![];

        v.load(items, [Some(open), before, after], session, &ctx);

        // where things go
        let is_full = ui.input(|i| i.viewport().fullscreen == Some(true));
        let row_h = if session.strip && list.len() > 1 { ROW } else { 0.0 };
        let mut area = full;
        if !is_full {
            area = Rect::from_min_max(full.min + egui::vec2(16.0, BAR + 8.0), full.max - egui::vec2(16.0, row_h + 10.0));
            if v.film.is_some() {
                area.max.y -= 60.0;
            }
        }
        if v.info {
            area.max.x -= INFO;
        }

        // the bars leave when the mouse rests, unless there is nothing to disturb
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down()) || v.on_bars {
            v.moved = Instant::now();
        }
        let playing = v.film.as_ref().is_some_and(|f| f.playing && f.error.is_none());
        let rest = v.moved.elapsed().as_secs_f32();
        let bars = !(playing || self.slideshow || is_full) || rest < 2.5;
        if bars && rest < 2.5 {
            ctx.request_repaint_after(Duration::from_secs_f32(2.55 - rest));
        }
        let shown = ctx.animate_bool_with_time(egui::Id::unique("bars"), bars, 0.18);

        let r = egui::Area::new(egui::Id::unique("viewer")).order(egui::Order::Middle).fixed_pos(full.min).show(&ctx, |ui| {
            let r = ui.allocate_rect(full, Sense::click_and_drag());
            let busy = v.draw_pictures(ui, &r, full, area, items, [before, after], (dt, ppp), &mut todo);
            if busy {
                ctx.request_repaint();
            }

            if self.slideshow
                && v.film.as_ref().is_none_or(|f| f.error.is_some())
                && let Some(t) = v.since
            {
                let done = (t.elapsed().as_secs_f32() / session.slide_secs).min(1.0);
                ui.painter().rect_filled(Rect::from_min_size(full.min, egui::vec2(full.width() * done, 2.0)), 0.0, ACC);
                ctx.request_repaint_after(Duration::from_millis(30));
                if done >= 1.0 {
                    todo.push(Do::Step(1));
                }
            }
            if self.slideshow && v.film.as_ref().is_some_and(|f| f.looped) {
                todo.push(Do::Step(1));
            }

            v.on_bars = false;
            if shown > 0.01 {
                ui.set_opacity(shown);
                let mut on = v.top_bar(ui, full, it, (at, list.len()), is_full, self.slideshow, session, icons, ppp, &mut todo);
                if list.len() > 1 {
                    on |= v.arrows(ui, full, icons, &mut todo);
                }
                if row_h > 0.0 {
                    on |= v.show_row(ui, full, items, &list, at, dt, &mut todo);
                }
                if let Some(f) = v.film.as_mut().filter(|f| f.error.is_none()) {
                    on |= controls(ui, Rect::from_min_max(full.min, full.max - egui::vec2(0.0, row_h)), f, session);
                }
                v.on_bars = on;
                ui.set_opacity(1.0);
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
            if v.info {
                v.info_panel(ui, full, row_h, it);
            }
            r
        });
        v.thumbs.end_frame(&ctx);

        r.inner.context_menu(|ui| self.tile_menu(ui, &[open], screen));
        self.run(todo);
    }

    pub(super) fn toggle_fullscreen(&mut self) {
        let now = self.ctx.input(|i| i.viewport().fullscreen == Some(true));
        if let Some(v) = &mut self.viewer {
            v.made_full = !now;
        }
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!now));
    }
}

/// Space between two pictures while one slides out and the next one in.
const GAP: f32 = 24.0;

/// Draws a picture turned by `angle` around `at`; `size` is its size before turning.
fn quad(ui: &egui::Ui, tex: egui::TextureId, at: Pos2, size: egui::Vec2, angle: f32, mirror: bool, alpha: f32) {
    let turn = egui::emath::Rot2::from_angle(angle);
    let mut mesh = egui::Mesh::with_texture(tex);
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let pos = at + turn * (egui::vec2(x - 0.5, y - 0.5) * size);
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: pos2(if mirror { 1.0 - x } else { x }, y), color: Color32::WHITE.gamma_multiply(alpha) });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Size of a picture in its own pixels, as far as it is known.
fn pixels(it: &Item, loaded: Option<egui::Vec2>) -> Option<egui::Vec2> {
    let listed = (it.w > 0).then(|| egui::vec2(it.w as f32, it.h as f32));
    let side = if media::is_svg(&it.path) { media::SVG_PX } else { listed.or(loaded)?.max_elem() };
    // the shape of what was decoded counts: it may be turned by a tag that the scan does not read
    let shape = loaded.or(listed)?;
    Some(shape * (side / shape.max_elem()))
}

impl Viewer {
    /// Starts reading what is needed and takes over what is done.
    fn load(&mut self, items: &[Item], near: [Option<usize>; 3], session: &Session, ctx: &egui::Context) {
        let it = &items[self.item];
        let keep: Vec<String> = near.iter().flatten().map(|&i| key(&items[i])).collect();
        self.shots.receive(ctx, &keep);
        let wait = Duration::from_millis(if self.hurry { 130 } else { 0 });
        if self.arrived.elapsed() < wait {
            ctx.request_repaint_after(wait - self.arrived.elapsed());
            return;
        }
        if !self.started {
            self.started = true;
            if it.video && Player::HERE {
                let wake = ctx.clone();
                let volume = if session.muted { 0.0 } else { session.volume };
                let player = Player::open(&it.path, volume, move || wake.request_repaint());
                self.film = Some(Film { player, tex: None, time: 0.0, length: it.secs as f64, playing: true, speed: 1.0, error: None, looped: false });
            } else {
                self.shots.want(it, ctx);
                self.motion = Motion::open(it, ctx);
            }
        }
        if let Some(m) = &mut self.motion {
            m.step(ctx);
        }
        if let Some(f) = &mut self.film {
            f.receive(ctx);
        }
        let done = match &self.film {
            Some(f) => f.tex.is_some() || f.error.is_some(),
            None => self.shots.get(&key(it)).is_none_or(|s| s.ready() || s.failed),
        };
        if done {
            self.since.get_or_insert_with(Instant::now);
            for i in near[1..].iter().flatten() {
                self.shots.want_neighbour(&items[*i], ctx);
            }
        }
    }

    /// Input on the picture itself, then the picture and, while sliding, the one beside it.
    /// Returns true while something moves.
    #[allow(clippy::too_many_arguments)]
    fn draw_pictures(&mut self, ui: &mut egui::Ui, r: &egui::Response, full: Rect, area: Rect, items: &[Item], beside: [Option<usize>; 2], (dt, ppp): (f32, f32), todo: &mut Vec<Do>) -> bool {
        let it = &items[self.item];
        let k = key(it);
        let film = self.film.as_ref().and_then(|f| f.tex.clone());
        let moving = self.motion.as_ref().and_then(|m| m.tex.clone());
        let thumb = self.thumbs.get(it);
        let loaded = film.as_ref().map(|t| t.resolution_vec2()).or_else(|| self.shots.get(&k)?.size);
        let size = pixels(it, loaded).or(thumb.as_ref().map(|t| t.resolution_vec2()));
        let failed = self.film.as_ref().is_some_and(|f| f.error.is_some()) || self.shots.get(&k).is_some_and(|s| s.failed);

        // how large it may be; small videos are enlarged, small pictures are not
        let most = if it.video { 4.0 } else { 1.0 } / ppp;
        let fit_of = |size: egui::Vec2, turn: i32| {
            let s = if turn % 2 == 0 { size } else { egui::vec2(size.y, size.x) };
            ((area.size() / s).min_elem().min(most), s)
        };
        let (fit, upright) = size.map_or((1.0, egui::Vec2::ZERO), |s| fit_of(s, self.turn));
        let max = (fit * 6.0).max(8.0 / ppp);
        let mid = area.center();

        // zooming keeps the point under the cursor still
        let zoom_to = |v: &mut Viewer, to: f32, p: Pos2| {
            let from = v.scale.unwrap_or(fit);
            let to = to.clamp(fit, max);
            v.pan = (p - mid) - ((p - mid) - v.pan) * (to / from);
            v.scale = (to > fit * 1.001).then_some(to);
        };
        if let Some(p) = r.hover_pos() {
            let k = ui.input(|i| (i.smooth_scroll_delta().y * 0.004).exp() * i.zoom_delta());
            if k != 1.0 {
                let to = self.scale.unwrap_or(fit) * k;
                zoom_to(self, to, p);
            }
        }
        if let Some((k, p)) = self.zoom_by.take() {
            let to = match k {
                -1.0 if self.scale.is_some() => 0.0,
                // 100 %, or closer when that is no difference
                -1.0 => if 1.0 / ppp > fit * 1.2 { 1.0 / ppp } else { fit * 2.5 },
                k => self.scale.unwrap_or(fit) * k,
            };
            zoom_to(self, to, p.unwrap_or(mid));
        }

        // dragging moves an enlarged picture; otherwise it swipes to the next one or away
        let drag = if r.dragged_by(PointerButton::Primary) { r.drag_delta() } else { egui::Vec2::ZERO };
        if self.scale.is_some() {
            self.pan += drag;
            if let Some(n) = &mut self.now {
                n.pan += drag;
            }
        } else if drag != egui::Vec2::ZERO {
            self.swipe += drag;
            if self.sideways.is_none() && self.swipe.length() > 6.0 {
                self.sideways = Some(self.swipe.x.abs() > self.swipe.y.abs());
            }
        }
        let mut busy = false;
        if r.drag_stopped() && self.swipe != egui::Vec2::ZERO {
            let fast = ui.input(|i| i.pointer.velocity());
            let gone = |d: f32, v: f32| d.abs() > 90.0 || (v.abs() > 700.0 && d * v > 0.0 && d.abs() > 15.0);
            match self.sideways {
                Some(true) if beside[0].is_some() && gone(self.swipe.x, fast.x) => todo.push(Do::Step(if self.swipe.x < 0.0 { 1 } else { -1 })),
                Some(false) if gone(self.swipe.y, fast.y) => todo.push(Do::Close),
                _ => {}
            }
        }
        if !r.dragged() && !r.drag_stopped() && self.swipe != egui::Vec2::ZERO {
            // let go too early: back into place
            self.swipe *= (-dt * 16.0).exp();
            busy = true;
            if self.swipe.length() < 0.5 {
                (self.swipe, self.sideways) = (egui::Vec2::ZERO, None);
            }
        }
        if self.slide != 0.0 {
            self.slide *= (-dt * 14.0).exp();
            busy = true;
            if self.slide.abs() < 0.5 {
                self.slide = 0.0;
            }
        }

        // the edges of an enlarged picture stop at the edges of the window
        let target = self.scale.unwrap_or(fit);
        let spare = ((upright * target - area.size()) / 2.0).max(egui::Vec2::ZERO);
        self.pan = self.pan.clamp(-spare, spare);
        let goal = Look { scale: target, pan: self.pan, angle: self.turn as f32 * std::f32::consts::FRAC_PI_2 };
        let n = self.now.get_or_insert(goal);
        let k_move = 1.0 - (-dt * 18.0).exp();
        n.scale += (goal.scale - n.scale) * k_move;
        n.pan += (goal.pan - n.pan) * k_move;
        n.angle += (goal.angle - n.angle) * k_move;
        if (n.scale / goal.scale - 1.0).abs() < 0.002 && (n.pan - goal.pan).length() < 0.5 && (n.angle - goal.angle).abs() < 0.003 {
            *n = goal;
        } else {
            busy = true;
        }
        let n = *n;
        for x in [&mut self.open, &mut self.fade] {
            if *x < 1.0 {
                *x = (*x + dt / 0.16).min(1.0);
                busy = true;
            }
        }

        let off = match self.sideways {
            Some(true) => egui::vec2(self.swipe.x, 0.0),
            Some(false) => egui::vec2(0.0, self.swipe.y),
            None => egui::Vec2::ZERO,
        } + egui::vec2(self.slide, 0.0);
        let dark = self.open * (1.0 - off.y.abs() / full.height()).clamp(0.3, 1.0);
        ui.painter().rect_filled(full, 0.0, Color32::from_black_alpha((255.0 * dark) as u8));
        self.covers = dark >= 1.0;

        let mut on_picture = false;
        if let Some(size) = size.filter(|_| !failed) {
            let side = size.max_elem() * n.scale * ppp;
            let whole = self.shots.get(&k).and_then(|s| s.texture(ui.ctx(), side));
            let at = mid + n.pan + off;
            if let Some(t) = film.or(moving).or(whole).or(thumb) {
                let grow = 0.96 + 0.04 * view::ease(self.open);
                quad(ui, t.id(), at, size * n.scale * grow, n.angle, self.mirror, self.fade * self.open);
            } else {
                ui.put(Rect::from_center_size(at, egui::vec2(30.0, 30.0)), egui::Spinner::new().size(30.0).color(ACC));
            }
            let seen = Rect::from_center_size(at, upright * n.scale);
            on_picture = r.interact_pointer_pos().is_some_and(|p| seen.contains(p));
        } else if !failed {
            ui.put(Rect::from_center_size(mid, egui::vec2(30.0, 30.0)), egui::Spinner::new().size(30.0).color(ACC));
        }
        // the neighbour that slides in or out
        if off.x.abs() > 0.5
            && let Some(i) = beside[(off.x < 0.0) as usize]
        {
            let it = &items[i];
            let thumb = self.thumbs.get(it);
            let shot = self.shots.get(&key(it));
            let size = pixels(it, shot.as_ref().and_then(|s| s.size)).or(thumb.as_ref().map(|t| t.resolution_vec2()));
            if let Some(size) = size {
                let fit = fit_of(size, 0).0;
                let whole = shot.and_then(|s| s.texture(ui.ctx(), 0.0));
                if let Some(t) = whole.or(thumb) {
                    let x = off.x - off.x.signum() * (full.width() + GAP);
                    quad(ui, t.id(), mid + egui::vec2(x, 0.0), size * fit, 0.0, false, self.open);
                }
            }
        }

        let mut outside = false;
        if failed || (it.video && self.film.is_none() && self.started) {
            if failed {
                let why = self.film.as_ref().and_then(|f| f.error.as_deref()).unwrap_or("This format can't be shown");
                ui.painter().text(mid - egui::vec2(0.0, 26.0), Align2::CENTER_CENTER, why, FontId::proportional(18.0), DIM);
            }
            let at = if failed { mid + egui::vec2(0.0, 18.0) } else { area.center_bottom() - egui::vec2(0.0, 20.0) };
            outside = ui.put(Rect::from_center_size(at, egui::vec2(220.0, 32.0)), egui::Button::new("Open in another program")).clicked();
            if outside {
                todo.push(Do::Outside);
            }
        }
        if r.double_clicked() {
            todo.push(if self.film.is_some() { Do::Full } else { Do::Toggle(r.interact_pointer_pos()) });
        }
        if r.clicked() {
            match &mut self.film {
                Some(f) if on_picture => f.toggle(),
                _ if !on_picture && !outside && !r.double_clicked() => todo.push(Do::Close),
                _ => {}
            }
        }
        busy
    }

    #[allow(clippy::too_many_arguments)]
    fn top_bar(&self, ui: &mut egui::Ui, full: Rect, it: &Item, (at, of): (usize, usize), is_full: bool, slideshow: bool, session: &Session, icons: &mut Icons, ppp: f32, todo: &mut Vec<Do>) -> bool {
        let bar = Rect::from_min_size(full.min, egui::vec2(full.width(), BAR));
        ui.painter().rect_filled(bar, 0.0, PANEL.gamma_multiply(0.88));
        // clicks beside the buttons should not reach the picture
        ui.interact(bar, egui::Id::unique("viewer bar"), Sense::click_and_drag());
        let mut x = bar.max.x - 6.0;
        let mut tool = |ui: &mut egui::Ui, icon: &'static str, tip: &str, on: bool| {
            let b = Rect::from_min_max(pos2(x - 34.0, bar.min.y + 7.0), pos2(x, bar.max.y - 7.0));
            x -= 34.0;
            let r = ui.interact(b, egui::Id::unique(("tool", icon)), Sense::click()).on_hover_text(tip);
            if r.hovered() {
                ui.painter().rect_filled(b, 5.0, Color32::from_white_alpha(20));
            }
            icons.draw(ui, icon, b.center(), if on || r.hovered() { ACC } else { TEXT });
            r.clicked()
        };
        let mut add = |hit: bool, act: Do| {
            if hit {
                todo.push(act);
            }
        };
        add(tool(ui, "close", "Close  (Esc)", false), Do::Close);
        add(tool(ui, if is_full { "window" } else { "full" }, "Full screen  (F)", is_full), Do::Full);
        add(tool(ui, "trash", "Move to trash  (Del)", false), Do::Trash);
        add(tool(ui, "strip", "Thumbnails  (T)", session.strip), Do::Strip);
        add(tool(ui, "info", "About this file  (I)", self.info), Do::Info);
        add(tool(ui, if slideshow { "pause" } else { "play" }, "Slideshow  (P)", slideshow), Do::Slideshow);
        add(tool(ui, "upside", "Flip upside down  (V)", false), Do::Mirror(true));
        add(tool(ui, "mirror", "Mirror  (H)", false), Do::Mirror(false));
        add(tool(ui, "turn right", "Turn right  (R)", false), Do::Turn(1));
        add(tool(ui, "turn left", "Turn left  (Shift+R)", false), Do::Turn(-1));
        add(tool(ui, "plus", "Zoom in  (+)", false), Do::Zoom(1.4));
        let label = |ui: &mut egui::Ui, id: &str, tip: &str, text: String, x: f32| {
            let b = Rect::from_min_max(pos2(x - 50.0, bar.min.y), pos2(x, bar.max.y));
            let r = ui.interact(b, egui::Id::unique(id), Sense::click()).on_hover_text(tip);
            ui.painter().text(b.center(), Align2::CENTER_CENTER, text, FontId::monospace(12.0), if r.hovered() { ACC } else { TEXT });
            r.clicked()
        };
        let mut left = x - 50.0;
        let percent = self.now.map_or(100.0, |n| n.scale * ppp * 100.0);
        add(label(ui, "percent", "100 % or all of it  (1)", format!("{percent:.0}%"), x), Do::Toggle(None));
        let b = Rect::from_min_max(pos2(left - 34.0, bar.min.y + 7.0), pos2(left, bar.max.y - 7.0));
        let r = ui.interact(b, egui::Id::unique("minus"), Sense::click()).on_hover_text("Zoom out  (-)");
        if r.hovered() {
            ui.painter().rect_filled(b, 5.0, Color32::from_white_alpha(20));
        }
        icons.draw(ui, "minus", b.center(), if r.hovered() { ACC } else { TEXT });
        add(r.clicked(), Do::Zoom(1.0 / 1.4));
        left -= 34.0;
        if slideshow {
            add(label(ui, "secs", "Seconds per picture", format!("{} s", session.slide_secs), left), Do::Slower);
            left -= 50.0;
        }

        let mut text = egui::text::LayoutJob::default();
        let mut say = |s: String, color, font| text.append(&s, if text.is_empty() { 0.0 } else { 14.0 }, egui::TextFormat::simple(font, color));
        say(format!("{} / {of}", at + 1), ACC, FontId::monospace(12.5));
        say(it.name.clone(), TEXT, FontId::proportional(13.5));
        if it.w > 0 {
            say(format!("{}×{}", it.w, it.h), DIM, FontId::monospace(12.0));
        }
        let room = Rect::from_min_max(bar.min + egui::vec2(14.0, 0.0), pos2(left - 12.0, bar.max.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| ui.add(egui::Label::new(text).truncate()));
        ui.rect_contains_pointer(bar)
    }

    fn arrows(&self, ui: &mut egui::Ui, full: Rect, icons: &mut Icons, todo: &mut Vec<Do>) -> bool {
        let mut on = false;
        let right = full.max.x - if self.info { INFO } else { 0.0 };
        for (icon, x, step) in [("left", full.min.x + 38.0, -1), ("right", right - 38.0, 1)] {
            let c = pos2(x, full.center().y);
            let r = ui.interact(Rect::from_center_size(c, egui::vec2(60.0, 110.0)), egui::Id::unique(icon), Sense::click());
            ui.painter().circle(c, 22.0, Color32::from_black_alpha(if r.hovered() { 220 } else { 130 }), Stroke::new(1.0, if r.hovered() { ACC } else { LINE }));
            icons.draw(ui, icon, c, if r.hovered() { ACC } else { TEXT });
            if r.clicked() {
                todo.push(Do::Step(step));
            }
            on |= r.hovered();
        }
        on
    }

    #[allow(clippy::too_many_arguments)]
    fn show_row(&mut self, ui: &mut egui::Ui, full: Rect, items: &[Item], list: &[usize], at: usize, dt: f32, todo: &mut Vec<Do>) -> bool {
        let bar = Rect::from_min_max(pos2(full.min.x, full.max.y - ROW), full.max);
        ui.painter().rect_filled(bar, 0.0, PANEL.gamma_multiply(0.88));
        let r = ui.interact(bar, egui::Id::unique("thumbnails"), Sense::click_and_drag());
        let mut push = -r.drag_delta().x / CELL_STEP;
        if r.contains_pointer() {
            let wheel = ui.input(|i| i.smooth_scroll_delta());
            push -= (wheel.x + wheel.y) / CELL_STEP;
        }
        if push != 0.0 {
            self.row_held = true;
            self.row += push;
        }
        self.row = self.row.clamp(0.0, (list.len() - 1) as f32);
        if !self.row_held {
            let left = at as f32 - self.row;
            if left.abs() > 0.004 {
                // from one end to the other: no need to see everything pass
                self.row += left.clamp(-12.0, 12.0) * (1.0 - (-dt * 14.0).exp()) + (left - left.clamp(-12.0, 12.0));
                ui.ctx().request_repaint();
            } else {
                self.row = at as f32;
            }
        }
        let x = |i: usize| bar.center().x + (i as f32 - self.row) * CELL_STEP;
        let reach = (bar.width() / 2.0 / CELL_STEP).ceil() as usize + 1;
        let mid = self.row.round() as usize;
        let mut cells: Vec<usize> = (mid.saturating_sub(reach)..(mid + reach + 1).min(list.len())).collect();
        cells.sort_by_key(|i| i.abs_diff(mid));
        let pointer = r.hover_pos();
        for i in cells {
            let cell = Rect::from_center_size(pos2(x(i), bar.center().y), CELL);
            let (hover, it) = (pointer.is_some_and(|p| cell.contains(p)), &items[list[i]]);
            if hover {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if r.clicked() {
                    todo.push(Do::Jump(list[i]));
                }
            }
            let light = if i == at { 1.0 } else if hover { 0.95 } else { 0.5 };
            match self.thumbs.get(it) {
                Some(t) => {
                    // fill the cell, cutting off what sticks out
                    let cut = CELL / t.resolution_vec2();
                    let part = cut / cut.max_elem();
                    let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
                    ui.painter().image(t.id(), cell, uv, Color32::WHITE.gamma_multiply(light));
                }
                None => {
                    ui.painter().rect_filled(cell, 0.0, LINE);
                }
            }
            if it.video {
                let c = cell.center();
                ui.painter().circle_filled(c, 10.0, Color32::from_black_alpha(150));
                let tri = vec![c + egui::vec2(-3.0, -5.0), c + egui::vec2(5.0, 0.0), c + egui::vec2(-3.0, 5.0)];
                ui.painter().add(egui::Shape::convex_polygon(tri, TEXT, Stroke::NONE));
            }
            if i == at {
                ui.painter().rect_stroke(cell.expand(2.0), 2.0, Stroke::new(2.0, ACC), StrokeKind::Inside);
            }
        }
        r.contains_pointer()
    }

    fn info_panel(&mut self, ui: &mut egui::Ui, full: Rect, row_h: f32, it: &Item) {
        let k = key(it);
        if self.facts.as_ref().is_none_or(|f| f.0 != k) {
            self.facts = Some((k, media::camera_facts(&it.path)));
        }
        let panel = Rect::from_min_max(pos2(full.max.x - INFO, full.min.y + BAR), pos2(full.max.x, full.max.y - row_h));
        ui.painter().rect_filled(panel, 0.0, PANEL.gamma_multiply(0.95));
        ui.interact(panel, egui::Id::unique("info panel"), Sense::click_and_drag());
        let mut rows = vec![("Name", it.name.clone())];
        if !it.folder.is_empty() {
            rows.push(("Folder", it.folder.clone()));
        }
        if it.w > 0 {
            let mp = it.w as f32 * it.h as f32 / 1e6;
            rows.push(("Size", if it.video || mp < 0.1 { format!("{}×{}", it.w, it.h) } else { format!("{}×{}  ({mp:.1} MP)", it.w, it.h) }));
        }
        if it.secs > 0.0 {
            rows.push(("Length", clock(it.secs as f64)));
        }
        rows.push(("File", if it.size < 1_000_000 { format!("{:.0} KB", (it.size as f32 / 1e3).ceil()) } else { format!("{:.1} MB", it.size as f32 / 1e6) }));
        rows.extend(self.facts.iter().flat_map(|f| f.1.iter().cloned()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(panel.shrink(18.0)), |ui| {
            for (what, value) in rows {
                ui.label(RichText::new(what).small().color(DIM));
                ui.add(egui::Label::new(value).wrap().selectable(true));
                ui.add_space(9.0);
            }
        });
    }
}

impl Film {
    fn receive(&mut self, ctx: &egui::Context) {
        let mut s = self.player.status.lock().unwrap();
        if let Some(frame) = s.frame.take() {
            match &mut self.tex {
                Some(t) => t.set(frame, egui::TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("video", frame, egui::TextureOptions::LINEAR)),
            }
        }
        if s.length > 0.0 {
            self.length = s.length;
        }
        self.looped |= s.playing && s.time + 0.5 < self.time && self.time > self.length - 1.0;
        (self.time, self.playing) = (s.time, s.playing);
        if self.error.is_none() {
            self.error = s.error.clone();
        }
    }

    fn toggle(&mut self) {
        self.playing ^= true;
        self.player.status.lock().unwrap().playing = self.playing;
        self.player.send(Cmd::Play(self.playing));
    }

    fn seek(&mut self, t: f64) {
        self.time = t.clamp(0.0, (self.length - 0.05).max(0.0));
        self.player.status.lock().unwrap().time = self.time;
        self.player.send(Cmd::Seek(self.time));
    }
}

/// Play, time line, speed and volume along the bottom.
/// Returns whether the mouse is on it.
fn controls(ui: &mut egui::Ui, full: Rect, f: &mut Film, session: &mut Session) -> bool {
    let bar = Rect::from_center_size(full.center_bottom() - egui::vec2(0.0, 34.0), egui::vec2((full.width() - 32.0).min(860.0), 44.0));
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
    ui.rect_contains_pointer(bar)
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
