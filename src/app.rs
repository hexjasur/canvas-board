//! The window: state, input and everything drawn around the tiles.

mod actions;
mod pictures;
mod updates;
mod viewer;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Key, PointerButton, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, pos2};
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3, vec2, vec3};

use crate::files;
use crate::gpu::{Gpu, Tile};
use crate::layout::{self, Arrangement, Layout, Pose, R, SHAPES, Shape};
use crate::loader::Loader;
use crate::media::{self, Item, Scan};
use crate::similar::Sig;
use crate::store::{self, Board, Cam, Session, TabDef, Xy};
use crate::tray::{self, Tray};
use crate::view::{self, Eye, View, ease};

use actions::{FOUND, Found, Msg, PickFor, Step};
use viewer::{Viewer, clock};

const BG: Color32 = Color32::from_rgb(10, 10, 12);
const PANEL: Color32 = Color32::from_rgb(16, 16, 20);
const LINE: Color32 = Color32::from_rgb(40, 40, 46);
const TEXT: Color32 = Color32::from_rgb(232, 232, 234);
const DIM: Color32 = Color32::from_rgb(138, 138, 147);
const ACC: Color32 = Color32::from_rgb(212, 255, 58);

/// Layouts of the whole folder: name in the board file, name on screen.
const LAYOUTS: [(&str, &str); 4] = [("folders", "Folders"), ("flow", "Flow"), ("timeline", "Timeline"), ("colors", "Colors")];

/// The folder has to be quiet for this long before it is read again.
const SETTLE: Duration = Duration::from_millis(400);

const MORPH_SECS: f32 = 0.9;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    All,
    Images,
    Videos,
}

enum Drag {
    None,
    Pan,
    Marquee { from: Vec2, base: HashSet<usize> },
    Move { from: Vec2 },
}

enum Ask {
    /// ids of the files
    Trash(Vec<String>),
    RenameFile(String, String),
    RenameTab(String, String),
}

pub struct App {
    ctx: egui::Context,
    gpu: Gpu,
    loader: Loader,
    generation: u64,

    root: Option<PathBuf>,
    session: Session,
    items: Arc<Vec<Item>>,
    index: HashMap<String, usize>,
    scan: Option<Scanning>,
    pick: Option<(Receiver<Option<PathBuf>>, PickFor)>,
    /// files waiting for the folder they should be copied to
    to_copy: Vec<PathBuf>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// time of the last change in the folder, until it has been looked at
    changed: Arc<Mutex<Option<Instant>>>,
    watch: Arc<Mutex<Option<notify::RecommendedWatcher>>>,
    /// new id -> id under which the picture is loaded
    aliases: HashMap<String, String>,
    fade: Vec<f32>,
    failed: Vec<bool>,
    sigs: Vec<Option<Sig>>,

    board: Board,
    undo: Vec<Step>,
    redo: Vec<Step>,
    found: Option<Found>,
    dirty: Option<Instant>,
    layout: Layout,
    folders: Vec<(String, usize)>,
    from: Vec<Pose>,
    to: Vec<Pose>,
    morph: f32,
    active: Vec<bool>,

    cam: Cam,
    fly: Option<(Cam, Cam, f32)>,
    fling: Vec2,
    zoom_left: (f32, Vec2),
    fitted: bool,

    shape: Option<Shape>,
    last_shape: Shape,
    space: Option<Arrangement>,
    origin: Vec3,
    pos3: Vec3,
    vel3: Vec3,
    look: Vec2,
    spin: f32,
    auto_spin: bool,
    /// where the camera was when the view last switched between 2D and 3D shapes
    eye_from: Option<Eye>,
    eye_now: Eye,

    selected: HashSet<usize>,
    drag: Drag,
    hover: Option<usize>,
    /// tiles the open right-click menu is about; empty = the background
    menu_for: Vec<usize>,
    tab_rects: Vec<(String, Rect)>,
    folder_rects: Vec<(String, Rect)>,
    query: String,
    kind: Kind,
    sidebar: bool,
    help: bool,
    stats: bool,
    loaded: bool,
    /// print how long the thumbnails took (--stats)
    announce: bool,
    viewer: Option<Viewer>,
    slideshow: bool,
    /// file to show on the board after the viewer was closed on it
    back_to: Option<String>,
    icons: pictures::Icons,
    updates: updates::Updates,
    ask: Option<Ask>,
    toast: Option<(String, Instant)>,
    frames: Vec<(Instant, f32)>,
    shown: usize,
    started: Instant,

    tray: Option<Tray>,
    tray_events: Receiver<tray::Event>,
    quit: bool,
}

struct Scanning {
    result: Receiver<Scan>,
    found: Arc<AtomicUsize>,
    quiet: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, folder: Option<PathBuf>, stats: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        style(&ctx);
        let wake = ctx.clone();
        let (tx, rx) = channel();
        let (tray_tx, tray_events) = channel();
        let tray = Tray::new(&ctx, tray_tx);
        let session: Session = store::load(&store::session_file());
        #[cfg(windows)]
        crate::window::center(cc, session.size);
        if session.maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        let first = folder.or_else(|| session.recents.first().cloned()).filter(|p| p.is_dir());
        let mut app = App {
            gpu: Gpu::new(cc.wgpu_render_state.as_ref().expect("started with the wgpu renderer")),
            loader: Loader::new(store::thumb_dir(), move || wake.request_repaint()),
            ctx,
            generation: 0,
            root: None,
            session,
            items: Arc::default(),
            index: HashMap::new(),
            scan: None,
            pick: None,
            to_copy: vec![],
            tx,
            rx,
            changed: Arc::default(),
            watch: Arc::default(),
            aliases: HashMap::new(),
            fade: vec![],
            failed: vec![],
            sigs: vec![],
            board: Board::default(),
            undo: vec![],
            redo: vec![],
            found: None,
            dirty: None,
            layout: Layout::default(),
            folders: vec![],
            from: vec![],
            to: vec![],
            morph: 1.0,
            active: vec![],
            cam: Cam { x: 0.0, y: 0.0, z: 1.0 },
            fly: None,
            fling: Vec2::ZERO,
            zoom_left: (0.0, Vec2::ZERO),
            fitted: true,
            shape: None,
            last_shape: Shape::Sphere,
            space: None,
            origin: Vec3::ZERO,
            pos3: Vec3::ZERO,
            vel3: Vec3::ZERO,
            look: Vec2::ZERO,
            spin: 0.0,
            auto_spin: true,
            eye_from: None,
            eye_now: Eye { pos: Vec3::ZERO, rot: Quat::IDENTITY },
            selected: HashSet::new(),
            drag: Drag::None,
            hover: None,
            menu_for: vec![],
            tab_rects: vec![],
            folder_rects: vec![],
            query: String::new(),
            kind: Kind::All,
            sidebar: true,
            help: false,
            stats,
            loaded: false,
            announce: false,
            viewer: None,
            slideshow: false,
            back_to: None,
            icons: Default::default(),
            updates: Default::default(),
            ask: None,
            toast: None,
            frames: vec![],
            shown: 0,
            started: Instant::now(),
            tray,
            tray_events,
            quit: false,
        };
        if let Some(p) = first {
            app.open(p);
        }
        app
    }

    /* ---------------------------------------------------------- folder */

    fn open(&mut self, root: PathBuf) {
        self.save_now();
        let file = store::board_file(&root);
        self.board = if file.exists() { store::load(&file) } else { store::from_v1(&root).unwrap_or_default() };
        self.session.touch(&root);
        let _ = store::save(&store::session_file(), &self.session);
        self.watch(root.clone());
        self.root = Some(root);
        self.shape = None;
        self.found = None;
        self.undo.clear();
        self.redo.clear();
        self.aliases.clear();
        self.scan = None;
        self.viewer = None;
        self.adopt(vec![]);
        self.fitted = false;
        self.rescan(false);
    }

    /// Notices files that come, go or change while the folder is open.
    fn watch(&mut self, root: PathBuf) {
        use notify::Watcher;
        self.changed = Arc::default();
        self.watch = Arc::default();
        let (changed, slot, ctx) = (self.changed.clone(), self.watch.clone(), self.ctx.clone());
        // can take a while for a big tree
        std::thread::spawn(move || {
            let tell = move |e: notify::Result<notify::Event>| {
                if e.is_ok_and(|e| !e.kind.is_access()) {
                    *changed.lock().unwrap() = Some(Instant::now());
                    ctx.request_repaint_after(SETTLE + Duration::from_millis(20));
                }
            };
            let made = notify::recommended_watcher(tell).and_then(|mut w| w.watch(&root, notify::RecursiveMode::Recursive).map(|()| w));
            match made {
                Ok(w) => *slot.lock().unwrap() = Some(w),
                Err(e) => eprintln!("not watching {}: {e}", root.display()),
            }
        });
    }

    fn rescan(&mut self, quiet: bool) {
        let Some(root) = self.root.clone() else { return };
        *self.changed.lock().unwrap() = None;
        let (tx, result) = channel();
        let found = Arc::new(AtomicUsize::new(0));
        self.scan = Some(Scanning { result, found: found.clone(), quiet });
        if !quiet {
            self.started = Instant::now();
            self.announce = self.stats;
        }
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(media::scan(&root, &found));
            ctx.request_repaint();
        });
    }

    /// Takes over a fresh list of files, keeping everything known about those that stayed.
    fn adopt(&mut self, items: Vec<Item>) {
        let aliases = std::mem::take(&mut self.aliases);
        let old: Vec<Option<usize>> = items
            .iter()
            .map(|it| {
                let o = *self.index.get(aliases.get(&it.id).unwrap_or(&it.id))?;
                (self.items[o].mtime == it.mtime && self.items[o].size == it.size).then_some(o)
            })
            .collect();
        let n = items.len();
        let known = old.iter().any(Option::is_some);
        let new: HashMap<usize, usize> = old.iter().enumerate().filter_map(|(i, o)| o.map(|o| (o, i))).collect();
        self.to = if known { old.iter().map(|o| o.map_or(Pose::GONE, |o| self.pose(o))).collect() } else { vec![] };
        self.from.clear();
        self.morph = 1.0;
        self.fade = old.iter().map(|o| o.map_or(0.0, |o| self.fade[o])).collect();
        self.failed = old.iter().map(|o| o.is_some_and(|o| self.failed[o])).collect();
        self.sigs = old.iter().map(|o| o.and_then(|o| self.sigs[o].take())).collect();
        self.selected = self.selected.iter().filter_map(|o| new.get(o).copied()).collect();
        self.menu_for = self.menu_for.iter().filter_map(|o| new.get(o).copied()).collect();
        self.hover = None;
        match self.viewer.as_ref().map(|v| new.get(&v.item).copied()) {
            Some(Some(i)) => self.viewer.as_mut().unwrap().item = i,
            Some(None) => self.close_viewer(),
            None => {}
        }

        self.generation += 1;
        self.loaded = false;
        self.items = Arc::new(items);
        self.index = self.items.iter().enumerate().map(|(i, it)| (it.id.clone(), i)).collect();
        if known { self.gpu.remap(&old) } else { self.gpu.reset(n) }
        let have = (0..n).map(|i| self.failed[i] || (self.sigs[i].is_some() && self.gpu.has(0, i))).collect();
        self.loader.reset(self.generation, self.items.clone(), have);

        let mut count: BTreeMap<Vec<(u64, String)>, (String, usize)> = BTreeMap::new();
        for it in self.items.iter() {
            // a file counts for its own folder and every folder above it
            let ends = it.folder.match_indices('/').map(|(i, _)| i).chain([it.folder.len()]);
            for f in ends.map(|e| &it.folder[..e]) {
                count.entry(media::natural_key(f)).or_insert_with(|| (f.to_string(), 0)).1 += 1;
            }
        }
        self.folders = count.into_values().collect();
        self.refresh_found();
        self.relayout();
    }

    fn save_soon(&mut self) {
        self.dirty.get_or_insert_with(Instant::now);
    }

    fn save_now(&mut self) {
        if self.dirty.take().is_none() {
            return;
        }
        if let Some(root) = &self.root
            && let Err(e) = store::save(&store::board_file(root), &self.board)
        {
            self.say(format!("Could not save the layout: {e}"));
        }
    }

    fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    /* ---------------------------------------------------------- layout */

    fn tab(&self) -> Option<&TabDef> {
        self.board.tabs.iter().find(|t| t.id == self.board.active_tab && self.found.is_none())
    }

    fn key(&self) -> String {
        if self.found.is_some() {
            return FOUND.into();
        }
        self.tab().map_or_else(|| format!("all:{}", self.board.layout), |t| t.id.clone())
    }

    fn is_hidden(&self, folder: &str) -> bool {
        self.board.hidden.iter().any(|h| folder == h || folder.strip_prefix(h.as_str()).is_some_and(|r| r.starts_with('/')))
    }

    /// Works out where every tile belongs now and lets them travel there.
    fn relayout(&mut self) {
        let items = self.items.clone();
        let hidden: HashSet<&str> = self.folders.iter().map(|f| f.0.as_str()).filter(|f| self.is_hidden(f)).collect();
        let shown = || (0..items.len()).filter(|&i| !hidden.contains(items[i].folder.as_str())).collect::<Vec<_>>();
        let indices = |ids: &[String]| ids.iter().filter_map(|id| self.index.get(id).copied()).collect::<Vec<_>>();
        let mut layout = match (&self.found, self.tab()) {
            (Some(Found { like: Some(_), groups }), _) => layout::wide(&items, &groups.first().map_or(vec![], |g| indices(&g.1))),
            (Some(f), _) => layout::clusters(&items, f.groups.iter().map(|g| (g.0.clone(), indices(&g.1))).filter(|g| g.1.len() > 1).collect()),
            (_, Some(t)) => layout::tab(&items, &indices(&t.ids)),
            _ => match self.board.layout.as_str() {
                "flow" => layout::flow(&items),
                "timeline" => layout::timeline(&items, shown()),
                "colors" => layout::colors(&items, shown(), &self.sigs),
                _ => {
                    let mut l = layout::folders(&items);
                    l.clusters.retain(|c| !hidden.contains(c.label.as_str()));
                    l
                }
            },
        };
        if self.found.is_none() {
            for (i, it) in items.iter().enumerate() {
                if hidden.contains(it.folder.as_str()) {
                    layout.pos[i] = None;
                }
            }
        }
        self.layout = layout;
        if let Some(moved) = self.board.overrides.get(&self.key()) {
            for (id, p) in moved {
                if let Some(r) = self.index.get(id).and_then(|&i| self.layout.pos[i].as_mut()) {
                    r.min = vec2(p.x, p.y);
                }
            }
        }

        let now: Vec<Pose> = (0..self.to.len()).map(|i| self.pose(i)).collect();
        let fresh = now.len() != items.len();
        self.space = None;
        let mut to: Vec<Pose> = (0..items.len())
            .map(|i| match self.layout.pos[i] {
                Some(r) => Pose { pos: r.center().extend(0.0), rot: Quat::IDENTITY, half: r.size * 0.5, alpha: 1.0 },
                None if fresh => Pose { pos: Vec3::ZERO, rot: Quat::IDENTITY, half: Vec2::splat(60.0), alpha: 0.0 },
                None => Pose { half: now[i].half * 0.4, alpha: 0.0, ..now[i] },
            })
            .collect();
        self.refilter();
        if let Some(shape) = self.shape {
            let list: Vec<usize> = (0..items.len()).filter(|&i| self.layout.pos[i].is_some() && self.active[i]).collect();
            let space = layout::arrange(shape, &items, &list);
            for p in &mut to {
                p.alpha = 0.0;
            }
            for (&i, p) in list.iter().zip(&space.poses) {
                to[i] = Pose { pos: p.pos + self.origin, ..*p };
            }
            self.space = Some(space);
        }
        self.morph = if fresh { 1.0 } else { 0.0 };
        self.from = if fresh { to.clone() } else { now };
        for (a, b) in self.from.iter_mut().zip(&to).filter(|(a, _)| a.half == Vec2::ZERO) {
            // a new file appears where it belongs
            *a = Pose { half: b.half * 0.6, alpha: 0.0, ..*b };
        }
        self.to = to;
        self.spin = 0.0;
    }

    fn refilter(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.active = self
            .items
            .iter()
            .map(|it| (self.kind == Kind::All || (self.kind == Kind::Videos) == it.video) && (q.is_empty() || it.id.to_lowercase().contains(&q)))
            .collect();
    }

    fn filter_changed(&mut self) {
        if self.shape.is_some() { self.relayout() } else { self.refilter() }
    }

    fn pose(&self, i: usize) -> Pose {
        let mut p = self.to[i];
        if self.spin != 0.0 {
            let r = Quat::from_rotation_y(self.spin);
            p.pos = r * (p.pos - self.origin) + self.origin;
            p.rot = r * p.rot;
        }
        if self.morph < 1.0 {
            // tiles leave one after another rather than all at once
            let delay = (i as f32 * 0.618_034).fract() * 0.35;
            p = self.from[i].mix(&p, ease((self.morph * 1.35 - delay).min(1.0)));
        }
        p
    }

    fn set_shape(&mut self, shape: Option<Shape>, screen: Vec2) {
        if shape == self.shape {
            return;
        }
        self.eye_from = Some(self.eye_now);
        if self.shape.is_none() {
            // build the 3D scene around whatever the board is showing
            self.origin = view::to_world(self.cam, screen * 0.5).extend(0.0);
        }
        self.shape = shape;
        if let Some(s) = shape {
            self.last_shape = s;
        }
        self.relayout();
        if let Some(s) = &self.space {
            self.pos3 = self.origin + s.eye;
            self.vel3 = Vec3::ZERO;
            self.look = Vec2::ZERO;
        }
    }

    fn bounds(&self) -> Option<R> {
        self.layout.pos.iter().enumerate().filter(|(i, _)| self.active[*i]).filter_map(|(_, r)| *r).reduce(R::union)
    }

    fn fly_to(&mut self, c: Cam) {
        self.fling = Vec2::ZERO;
        self.zoom_left.0 = 0.0;
        self.fly = Some((self.cam, c, 0.0));
    }

    fn switch_board(&mut self, change: impl FnOnce(&mut Board), screen: Vec2) {
        let key = self.key();
        self.board.cameras.insert(key.clone(), self.cam);
        change(&mut self.board);
        self.save_soon();
        self.relayout();
        if self.key() != key {
            self.selected.clear();
            let saved = self.board.cameras.get(&self.key()).copied();
            if let Some(c) = saved.or_else(|| self.bounds().map(|b| view::fit(b, screen))) {
                self.fly_to(c);
            }
        }
    }

    fn add_to_tab(&mut self, target: &str, list: &[usize]) {
        self.note(if list.is_empty() { "new tab" } else { "added to a tab" });
        let ids: Vec<String> = list.iter().map(|&i| self.items[i].id.clone()).collect();
        let n = ids.len();
        let name = if target == "+" {
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            let name = format!("Tab {}", self.board.tabs.len() + 1);
            self.board.tabs.push(TabDef { id: format!("t{ms}"), name: name.clone(), ids });
            name
        } else if let Some(t) = self.board.tabs.iter_mut().find(|t| t.id == target) {
            for id in ids {
                if !t.ids.contains(&id) {
                    t.ids.push(id);
                }
            }
            t.name.clone()
        } else {
            return;
        };
        self.save_soon();
        if n > 0 {
            self.say(format!("{n} added to {name}"));
        }
    }

    fn pick_folder(&mut self, what: PickFor) {
        if self.pick.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.pick = Some((rx, what));
        let ctx = self.ctx.clone();
        let dialog = rfd::AsyncFileDialog::new().set_title(if what == PickFor::Open { "Choose a folder to browse" } else { "Copy to this folder" }).pick_folder();
        std::thread::spawn(move || {
            let _ = tx.send(block_on(dialog).map(|h| h.path().to_path_buf()));
            ctx.request_repaint();
        });
    }

    /* ---------------------------------------------------- frame parts */

    fn receive(&mut self) {
        if let Some((rx, what)) = &self.pick
            && let Ok(p) = rx.try_recv()
        {
            let what = *what;
            self.pick = None;
            match p {
                Some(p) if what == PickFor::Open => self.open(p),
                Some(p) => self.copy_files_to(p),
                None => {}
            }
        }
        self.messages();
        let settled = self.changed.lock().unwrap().is_some_and(|t| t.elapsed() >= SETTLE);
        if settled && self.scan.is_none() {
            self.rescan(true);
        }
        // indices must not change under a drag
        if matches!(self.drag, Drag::None)
            && let Some(s) = &self.scan
            && let Ok(scan) = s.result.try_recv()
        {
            let quiet = s.quiet;
            self.scan = None;
            if !quiet {
                if self.stats {
                    println!("scan: {} files in {:.3} s", scan.items.len(), self.started.elapsed().as_secs_f32());
                }
                let mut msg = format!("{} files", scan.items.len());
                if scan.truncated {
                    msg += &format!(" (stopped at {})", media::MAX_FILES);
                }
                if scan.unreadable > 0 {
                    msg += &format!(", {} unreadable", scan.unreadable);
                }
                self.say(msg);
            }
            let same = |a: &Item, b: &Item| a.id == b.id && a.mtime == b.mtime && a.size == b.size;
            if scan.items.len() != self.items.len() || !scan.items.iter().zip(self.items.iter()).all(|(a, b)| same(a, b)) {
                self.adopt(scan.items);
            }
        }
        let mut budget = 24 << 20;
        while budget > 0 {
            let Ok(d) = self.loader.done.try_recv() else { break };
            if d.generation != self.generation {
                continue;
            }
            if d.sig.is_some() {
                self.sigs[d.item] = d.sig;
            }
            match d.image {
                Some(img) => {
                    budget -= img.px.len() as i64;
                    self.gpu.upload(d.level, d.item, &img);
                }
                None => self.failed[d.item] = true,
            }
        }
        if !self.loaded && !self.items.is_empty() && (0..self.items.len()).all(|i| self.failed[i] || self.sigs[i].is_some()) {
            self.loaded = true;
            if std::mem::take(&mut self.announce) {
                println!("all thumbnails: {:.2} s after opening, {} failed", self.started.elapsed().as_secs_f32(), self.failed.iter().filter(|f| **f).count());
            }
            // these two depend on what the pictures look like
            if self.found.is_some() || self.board.layout == "colors" {
                self.refresh_found();
                self.relayout();
            }
        }
        if budget <= 0 {
            self.ctx.request_repaint();
        }
        if self.dirty.is_some_and(|t| t.elapsed().as_millis() > 600) {
            self.save_now();
        }
        if let Some(p) = self.ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| p.is_dir())) {
            self.open(p);
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        let drop = matches!(self.drag, Drag::Move { .. }).then(|| ui.input(|i| i.pointer.latest_pos())).flatten();
        self.tab_rects.clear();
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("canvas-board").monospace().strong().color(ACC));
            ui.add_space(8.0);

            let mut switch = None;
            let mut close = None;
            let tabs: Vec<_> = [("all".to_string(), "All".to_string(), self.items.len())]
                .into_iter()
                .chain(self.board.tabs.iter().map(|t| (t.id.clone(), t.name.clone(), t.ids.len())))
                .collect();
            let active = if self.found.is_some() { String::new() } else { self.tab().map_or("all".into(), |t| t.id.clone()) };
            for (id, name, n) in tabs {
                let on = id == active;
                let text = RichText::new(format!("{name}  {n}")).color(if on { BG } else { DIM });
                let r = ui.add(egui::Button::new(text).fill(if on { ACC } else { Color32::from_rgb(26, 26, 31) }).min_size(egui::vec2(0.0, 30.0)));
                if id != "all" {
                    if drop.is_some_and(|p| r.rect.contains(p)) {
                        ui.painter().rect_stroke(r.rect, 3.0, Stroke::new(2.0, ACC), StrokeKind::Outside);
                    }
                    self.tab_rects.push((id.clone(), r.rect));
                    if r.double_clicked() {
                        self.ask = Some(Ask::RenameTab(id.clone(), name.clone()));
                    }
                    r.context_menu(|ui| {
                        no_gaps(ui);
                        if ui.button("Rename").clicked() {
                            self.ask = Some(Ask::RenameTab(id.clone(), name.clone()));
                            ui.close();
                        }
                        if ui.button("Close tab").clicked() {
                            close = Some(id.clone());
                            ui.close();
                        }
                    });
                }
                if r.clicked() && !on {
                    switch = Some(id);
                }
            }
            let plus = ui.add(egui::Button::new("+").min_size(egui::vec2(30.0, 30.0))).on_hover_text("New tab (drop tiles here)");
            if drop.is_some_and(|p| plus.rect.contains(p)) {
                ui.painter().rect_stroke(plus.rect, 3.0, Stroke::new(2.0, ACC), StrokeKind::Outside);
            }
            self.tab_rects.push(("+".into(), plus.rect));
            if plus.clicked() {
                let list: Vec<usize> = self.selected.iter().copied().collect();
                self.add_to_tab("+", &list);
            }
            if let Some(id) = switch {
                self.found = None;
                self.switch_board(|b| b.active_tab = id, screen);
            }
            if let Some(id) = close {
                self.note("closed a tab");
                self.switch_board(
                    |b| {
                        b.tabs.retain(|t| t.id != id);
                        b.overrides.remove(&id);
                        if b.active_tab == id {
                            b.active_tab = "all".into();
                        }
                    },
                    screen,
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("?").on_hover_text("Shortcuts").clicked() {
                    self.help = !self.help;
                }
                ui.menu_button("Tools", |ui| {
                    no_gaps(ui);
                    self.tool_buttons(ui, screen);
                    self.update_buttons(ui);
                });
                let recents = self.session.recents.clone();
                ui.menu_button("Open", |ui| {
                    no_gaps(ui);
                    if ui.button("Choose a folder…").clicked() {
                        self.pick_folder(PickFor::Open);
                        ui.close();
                    }
                    if ui.add(egui::Button::new("Quit").shortcut_text("Ctrl+Q")).clicked() {
                        self.quit();
                    }
                    ui.separator();
                    for p in recents {
                        if ui.button(p.display().to_string()).clicked() {
                            self.open(p);
                            ui.close();
                        }
                    }
                });
                if ui.selectable_label(self.board.blur, "Blur").on_hover_text("Hide the pictures (B)").clicked() {
                    self.board.blur ^= true;
                    self.save_soon();
                }
                self.layout_picker(ui, screen);
                let hint = self.undo_name().map_or("Nothing to undo".into(), |n| format!("Undo: {n}  (Ctrl+Z)"));
                if ui.add_enabled(self.anything_moved(), egui::Button::new("Reset")).on_hover_text("Put moved tiles back in place (R)").clicked() {
                    self.reset(&[]);
                }
                if ui.add_enabled(self.undo_name().is_some(), egui::Button::new("Undo")).on_hover_text(hint).clicked() {
                    self.step_back(false, screen);
                }
                ui.separator();
                let mut kind = self.kind;
                egui::ComboBox::from_id_salt("kind").width(70.0).selected_text(["All", "Images", "Videos"][kind as usize]).show_ui(ui, |ui| {
                    no_gaps(ui);
                    ui.selectable_value(&mut kind, Kind::All, "All");
                    ui.selectable_value(&mut kind, Kind::Images, "Images");
                    ui.selectable_value(&mut kind, Kind::Videos, "Videos");
                });
                if kind != self.kind {
                    self.kind = kind;
                    self.filter_changed();
                }
                let search = ui.add(egui::TextEdit::singleline(&mut self.query).id(egui::Id::unique("search")).hint_text("Search  /").desired_width(130.0));
                let cleared = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) && !self.query.is_empty();
                if cleared {
                    self.query.clear();
                }
                if search.changed() || cleared {
                    self.filter_changed();
                }
            });
        });
    }

    fn layout_picker(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        let flat = LAYOUTS.iter().find(|l| l.0 == self.board.layout).unwrap_or(&LAYOUTS[0]);
        let now = self.shape.map_or(flat.1.to_string(), |s| format!("{s:?}"));
        egui::ComboBox::from_id_salt("layout").width(84.0).selected_text(now).height(400.0).show_ui(ui, |ui| {
            no_gaps(ui);
            ui.label(RichText::new("Board  (G)").small().color(DIM));
            for (id, name) in LAYOUTS {
                if ui.selectable_label(self.shape.is_none() && self.found.is_none() && flat.0 == id, name).clicked() {
                    self.set_shape(None, screen);
                    self.found = None;
                    self.switch_board(|b| (b.layout, b.active_tab) = (id.into(), "all".into()), screen);
                }
            }
            ui.separator();
            ui.label(RichText::new("3D  (3)").small().color(DIM));
            for s in SHAPES {
                if ui.selectable_label(self.shape == Some(s), format!("{s:?}")).clicked() {
                    self.set_shape(Some(s), screen);
                }
            }
        });
    }

    fn side_bar(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        let name = self.root.as_deref().map(name_of).unwrap_or_default();
        ui.label(RichText::new(name).strong());
        ui.add_space(6.0);
        let mut toggle = None;
        let mut go = None;
        let drop = matches!(self.drag, Drag::Move { .. }).then(|| ui.input(|i| i.pointer.latest_pos())).flatten();
        let mut rects = vec![];
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 20.0, self.folders.len(), |ui, rows| {
            for (path, n) in &self.folders[rows] {
                let hidden = self.is_hidden(path);
                let depth = if path.is_empty() { 0 } else { path.matches('/').count() };
                ui.horizontal(|ui| {
                    ui.set_height(20.0);
                    let row = ui.max_rect();
                    if drop.is_some_and(|p| row.contains(p)) {
                        ui.painter().rect_stroke(row, 3.0, Stroke::new(2.0, ACC), StrokeKind::Outside);
                    }
                    rects.push((path.clone(), row));
                    let (spot, eye) = ui.allocate_exact_size(egui::vec2(16.0, 20.0), Sense::click());
                    let color = hue_color(path);
                    if hidden {
                        ui.painter().circle_stroke(spot.center(), 4.0, Stroke::new(1.0, DIM));
                    } else {
                        ui.painter().circle_filled(spot.center(), if eye.hovered() { 5.5 } else { 4.5 }, color);
                    }
                    if eye.on_hover_text(if hidden { "Show" } else { "Hide" }).clicked() {
                        toggle = Some(path.clone());
                    }
                    ui.add_space(depth as f32 * 12.0);
                    let label = if path.is_empty() { "/" } else { path.rsplit('/').next().unwrap_or(path) };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(n.to_string()).small().color(DIM));
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let text = RichText::new(label).color(if hidden { DIM } else { TEXT });
                            if ui.add(egui::Label::new(text).truncate().sense(Sense::click())).clicked() {
                                go = Some(path.clone());
                            }
                        });
                    });
                });
            }
        });
        self.folder_rects = rects;
        if let Some(p) = toggle {
            self.note("folder shown or hidden");
            if let Some(k) = self.board.hidden.iter().position(|h| *h == p) {
                self.board.hidden.remove(k);
            } else {
                self.board.hidden.push(p);
            }
            self.save_soon();
            self.relayout();
        }
        if let Some(p) = go {
            let inside = |f: &str| f == p || p.is_empty() || f.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('/'));
            let area = (0..self.items.len()).filter(|&i| inside(&self.items[i].folder)).filter_map(|i| self.layout.pos[i]).reduce(R::union);
            if let Some(r) = area
                && self.shape.is_none()
            {
                self.fly_to(view::fit(r, screen));
            }
        }
    }

    fn keys(&mut self, ui: &egui::Ui, screen: Vec2) {
        if ui.ctx().egui_wants_keyboard_input() || self.ask.is_some() {
            return;
        }
        // The modifiers held at that very press. Those of the frame are already gone when a
        // quick Ctrl+Z starts and ends within one slow frame.
        let combo = |k: Key, test: fn(egui::Modifiers) -> bool| {
            ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == k && test(*modifiers))))
        };
        let pressed = |k| combo(k, |m| !m.command && !m.alt);
        let ctrl = |k| combo(k, |m| m.command);
        if ctrl(Key::Q) {
            return self.quit();
        }
        if pressed(Key::F11) {
            self.toggle_fullscreen();
        }
        if self.viewer.is_some() {
            if ctrl(Key::Z) {
                self.step_back(false, screen);
            }
            return self.viewer_keys(ui);
        }
        if pressed(Key::Escape) {
            if self.help {
                self.help = false;
            } else if self.found.is_some() {
                self.set_found(None, screen);
            } else if self.shape.is_some() {
                self.set_shape(None, screen);
            } else {
                self.selected.clear();
            }
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            let list = self.picked();
            self.copy(&list);
        }
        if ctrl(Key::A) {
            self.select_all();
        }
        if ctrl(Key::Y) || combo(Key::Z, |m| m.command && m.shift) {
            self.step_back(true, screen);
        } else if ctrl(Key::Z) {
            self.step_back(false, screen);
        }
        const NUM: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        if let Some(n) = NUM.iter().position(|&k| combo(k, |m| m.alt)) {
            let id = if n == 0 { Some("all".to_string()) } else { self.board.tabs.get(n - 1).map(|t| t.id.clone()) };
            if let Some(id) = id {
                self.found = None;
                self.switch_board(|b| b.active_tab = id, screen);
            }
        }
        if pressed(Key::Slash) {
            ui.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "?"))) {
            self.help = !self.help;
        }
        if pressed(Key::F3) {
            self.stats ^= true;
        }
        if pressed(Key::F5) {
            self.rescan(false);
        }
        if pressed(Key::P) {
            self.start_slideshow();
        }
        if pressed(Key::F2) && let [i] = self.picked()[..] {
            self.ask_rename(i);
        }
        if pressed(Key::Backslash) {
            self.sidebar ^= true;
        }
        if pressed(Key::B) {
            self.board.blur ^= true;
            self.save_soon();
        }
        if pressed(Key::Num3) {
            let next = if self.shape.is_some() { None } else { Some(self.last_shape) };
            self.set_shape(next, screen);
        }
        if self.shape.is_some() {
            return;
        }
        if pressed(Key::G) {
            let at = LAYOUTS.iter().position(|l| l.0 == self.board.layout).unwrap_or(0);
            let next = LAYOUTS[(at + 1) % LAYOUTS.len()];
            self.found = None;
            self.switch_board(|b| (b.layout, b.active_tab) = (next.0.into(), "all".into()), screen);
            self.say(next.1);
        }
        if pressed(Key::R) {
            let list = self.picked();
            self.reset(&list);
        }
        if pressed(Key::F)
            && let Some(b) = self.bounds()
        {
            self.fly_to(view::fit(b, screen));
        }
        if pressed(Key::Num0) {
            self.fly_to(view::zoom_at(self.cam, screen * 0.5, 1.0 / self.cam.z));
        }
        let zoom = (pressed(Key::Plus) || pressed(Key::Equals)) as i32 - pressed(Key::Minus) as i32;
        if zoom != 0 {
            self.zoom_left = (self.zoom_left.0 + zoom as f32 * 0.35, screen * 0.5);
        }
        if pressed(Key::Enter) && self.selected.len() == 1 {
            let i = *self.selected.iter().next().unwrap();
            self.open_item(i);
        }
        if pressed(Key::Delete) && !self.selected.is_empty() {
            let list = self.picked();
            // on a tab, Delete only takes tiles off the tab
            if self.tab().is_some() { self.remove_from_tab(&list) } else { self.ask_trash(&list) }
        }
    }

    /// The selection in reading order.
    fn picked(&self) -> Vec<usize> {
        self.layout.order.iter().copied().filter(|i| self.selected.contains(i)).collect()
    }

    /// Moves the cameras on by one frame. Returns true while something is still moving.
    fn animate(&mut self, ui: &egui::Ui, screen: Vec2, dt: f32) -> bool {
        let mut busy = false;
        if self.morph < 1.0 {
            self.morph = (self.morph + dt / MORPH_SECS).min(1.0);
            busy = true;
        }
        if let Some((a, b, t)) = &mut self.fly {
            *t += dt / 0.6;
            self.cam = view::glide(*a, *b, screen, *t);
            busy = true;
            if *t >= 1.0 {
                self.cam = *b;
                self.fly = None;
                self.save_camera();
            }
        }
        if self.zoom_left.0.abs() > 0.0005 {
            let part = self.zoom_left.0 * (1.0 - (-dt * 20.0).exp());
            self.zoom_left.0 -= part;
            self.cam = view::zoom_at(self.cam, self.zoom_left.1, part.exp());
            busy = true;
            self.save_camera();
        }
        if self.fling.length() > 8.0 {
            self.cam.x += self.fling.x * dt;
            self.cam.y += self.fling.y * dt;
            self.fling *= (-dt * 4.5).exp();
            busy = true;
            self.save_camera();
        }
        let typing = ui.ctx().egui_wants_keyboard_input() || self.viewer.is_some();
        let (down, shift, ctrl) = ui.input(|i| (i.keys_down.clone(), i.modifiers.shift, i.modifiers.ctrl));
        let axis = |a: Key, b: Key| if typing { 0.0 } else { down.contains(&a) as i32 as f32 - down.contains(&b) as i32 as f32 };
        if let Some(s) = &self.space {
            let rot = look_quat(self.look);
            let go = rot * vec3(axis(Key::D, Key::A), 0.0, axis(Key::W, Key::S)) - Vec3::Y * axis(Key::Space, Key::Q);
            let speed = s.scale * if shift { 2.4 } else { 0.8 };
            self.vel3 = self.vel3.lerp(go * speed, 1.0 - (-dt * 7.0).exp());
            self.pos3 += self.vel3 * dt;
            busy |= self.vel3.length() > s.scale * 0.002;
            if self.auto_spin && self.morph >= 1.0 && self.shape != Some(Shape::Cloud) && self.viewer.is_none() {
                self.spin += dt * 0.05;
                busy = true;
            }
        } else if !ctrl {
            let pan = vec2(axis(Key::ArrowLeft, Key::ArrowRight), axis(Key::ArrowUp, Key::ArrowDown));
            if pan != Vec2::ZERO {
                self.cam.x += pan.x * dt * 900.0;
                self.cam.y += pan.y * dt * 900.0;
                busy = true;
                self.save_camera();
            }
        }
        busy
    }

    fn save_camera(&mut self) {
        let key = self.key();
        self.board.cameras.insert(key, self.cam);
        self.save_soon();
    }

    /// Front-most tile under a screen point.
    fn hit(&self, view: &View, p: Pos2) -> Option<usize> {
        if self.shape.is_none() {
            let w = view::to_world(self.cam, vec2(p.x - view.rect.min.x, p.y - view.rect.min.y));
            return (0..self.items.len()).rev().find(|&i| self.active[i] && self.layout.pos[i].is_some_and(|r| r.contains(w)));
        }
        let ray = view.ray(p);
        let mut best = (f32::MAX, None);
        for i in 0..self.items.len() {
            let pose = self.pose(i);
            if pose.alpha < 0.5 {
                continue;
            }
            let m = Mat3::from_quat(pose.rot);
            let t = (pose.pos - view.eye).dot(m.z_axis) / ray.dot(m.z_axis);
            let d = view.eye + ray * t - pose.pos;
            if t > 0.0 && t < best.0 && d.dot(m.x_axis).abs() <= pose.half.x && d.dot(m.y_axis).abs() <= pose.half.y {
                best = (t, Some(i));
            }
        }
        best.1
    }

    fn input_2d(&mut self, ui: &egui::Ui, r: &egui::Response, screen: Vec2) {
        let origin = r.rect.min;
        let local = |p: Pos2| vec2(p.x - origin.x, p.y - origin.y);
        let (scroll, pinch, shift, space, delta, velocity) = ui.input(|i| {
            let clicked_with_shift = i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { modifiers, .. } if modifiers.shift));
            (i.smooth_scroll_delta(), i.zoom_delta(), i.modifiers.shift || clicked_with_shift, i.key_down(Key::Space), i.pointer.delta(), i.pointer.velocity())
        });
        if let Some(p) = r.hover_pos() {
            if scroll.x.abs() > scroll.y.abs() {
                self.fly = None;
                self.cam.x += scroll.x;
                self.save_camera();
            } else if scroll.y != 0.0 {
                self.fly = None;
                self.fling = Vec2::ZERO;
                self.zoom_left = (self.zoom_left.0 + scroll.y * 0.0035, local(p));
            }
            if pinch != 1.0 {
                self.fly = None;
                self.cam = view::zoom_at(self.cam, local(p), pinch);
                self.save_camera();
            }
        }

        if r.drag_started() {
            self.fling = Vec2::ZERO;
            self.fly = None;
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(origin);
            let world = view::to_world(self.cam, local(start));
            let tile = self.hover.filter(|_| r.drag_started_by(PointerButton::Primary) && !space);
            self.drag = match tile {
                Some(i) if !shift => {
                    if !self.selected.contains(&i) {
                        self.selected = HashSet::from([i]);
                    }
                    Drag::Move { from: world }
                }
                _ if shift && r.drag_started_by(PointerButton::Primary) => Drag::Marquee { from: world, base: self.selected.clone() },
                _ => Drag::Pan,
            };
        }
        let pointer = ui.input(|i| i.pointer.latest_pos()).unwrap_or(origin);
        let world = view::to_world(self.cam, local(pointer));
        if r.dragged() {
            match &self.drag {
                Drag::Pan => {
                    self.cam.x += delta.x;
                    self.cam.y += delta.y;
                }
                Drag::Marquee { from, base } => {
                    let area = R { min: from.min(world), size: (*from - world).abs() };
                    let mut s = base.clone();
                    s.extend((0..self.items.len()).filter(|&i| self.active[i] && self.layout.pos[i].is_some_and(|r| r.overlaps(&area))));
                    self.selected = s;
                }
                Drag::Move { .. } => {
                    // push against an edge to keep going
                    let edge = |v: f32, max: f32| ((40.0 - v).max(0.0) - (v - max + 40.0).max(0.0)).clamp(-40.0, 40.0) * 0.35;
                    let p = local(pointer);
                    if r.rect.contains(pointer) {
                        self.cam.x += edge(p.x, screen.x);
                        self.cam.y += edge(p.y, screen.y);
                    }
                    ui.ctx().request_repaint();
                }
                Drag::None => {}
            }
        }
        if r.drag_stopped() {
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::Pan => {
                    self.fling = vec2(velocity.x, velocity.y).clamp_length_max(6000.0);
                    self.save_camera();
                }
                Drag::Move { from } => {
                    let list = self.picked();
                    let folder = self.folder_rects.iter().find(|(_, r)| r.contains(pointer)).map(|t| t.0.clone());
                    let target = self.tab_rects.iter().find(|(_, r)| r.contains(pointer)).map(|t| t.0.clone());
                    if let Some(t) = target {
                        self.add_to_tab(&t, &list);
                    } else if let (Some(f), true) = (folder, self.sidebar) {
                        self.move_to_folder(&list, &f);
                    } else if r.rect.contains(pointer) {
                        self.drop_at(&list, world - from);
                    }
                }
                _ => {}
            }
        }
        if r.clicked() {
            match self.hover {
                Some(i) if shift => {
                    if !self.selected.remove(&i) {
                        self.selected.insert(i);
                    }
                }
                Some(i) => self.selected = HashSet::from([i]),
                None => self.selected.clear(),
            }
        }
    }

    fn drop_at(&mut self, list: &[usize], by: Vec2) {
        self.note(format!("moved {} tile{}", list.len(), if list.len() == 1 { "" } else { "s" }));
        let key = self.key();
        let moved = self.board.overrides.entry(key).or_default();
        for &i in list {
            if let Some(r) = &mut self.layout.pos[i] {
                r.min += by;
                moved.insert(self.items[i].id.clone(), Xy { x: r.min.x, y: r.min.y });
                self.to[i].pos = r.center().extend(0.0);
            }
        }
        self.save_soon();
    }

    fn input_3d(&mut self, ui: &egui::Ui, r: &egui::Response) {
        let (scroll, delta) = ui.input(|i| (i.smooth_scroll_delta().y, i.pointer.delta()));
        if r.dragged() {
            // the scene follows the hand
            self.look += vec2(-delta.x, delta.y) * 0.0032;
            self.look.y = self.look.y.clamp(-1.5, 1.5);
        }
        if let (Some(s), true) = (&self.space, r.hovered() && scroll != 0.0) {
            self.vel3 += look_quat(self.look) * Vec3::Z * scroll * s.scale * 0.02;
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, dt: f32) {
        let rect = ui.max_rect();
        let screen = vec2(rect.width(), rect.height());
        let r = ui.allocate_rect(rect, Sense::click_and_drag());
        if !self.fitted && !self.items.is_empty() {
            self.fitted = true;
            let saved = self.board.cameras.get(&self.key()).copied();
            if let Some(c) = saved.or_else(|| self.bounds().map(|b| view::fit(b, screen))) {
                self.cam = c;
            }
        }
        self.keys(ui, screen);
        if self.shape.is_some() { self.input_3d(ui, &r) } else { self.input_2d(ui, &r, screen) }
        if self.animate(ui, screen, dt) {
            ui.ctx().request_repaint();
        }

        let target = if self.space.is_some() { Eye { pos: self.pos3, rot: look_quat(self.look) } } else { Eye::flat(self.cam, screen) };
        if self.morph >= 1.0 {
            self.eye_from = None;
        }
        self.eye_now = self.eye_from.map_or(target, |from| from.mix(target, ease(self.morph)));
        let view = View::new(self.eye_now, rect);
        if !r.dragged() {
            self.hover = r.hover_pos().and_then(|p| self.hit(&view, p));
        }
        if r.double_clicked()
            && let Some(i) = self.hover
        {
            self.open_item(i);
        }
        if r.secondary_clicked() {
            // decided once, when the menu opens: the pointer leaves the tile on its way to an entry
            self.menu_for = match self.hover {
                Some(i) if self.selected.contains(&i) => self.picked(),
                Some(i) => {
                    self.selected = HashSet::from([i]);
                    vec![i]
                }
                None => vec![],
            };
        }
        if !self.items.is_empty() {
            r.context_menu(|ui| {
                let list = self.menu_for.clone();
                if list.is_empty() { self.board_menu(ui, screen) } else { self.tile_menu(ui, &list, screen) }
            });
        }

        if self.viewer.as_ref().is_some_and(|v| v.covers) {
            self.shown = 0;
            return;
        }
        self.tiles(ui, &view, &r, dt);
        if self.shape.is_none() {
            self.labels(ui, rect);
            self.minimap(ui, rect, screen);
        } else {
            let hint = "drag look · wheel / WASD fly · Space Q up down · Shift faster · Esc back";
            ui.painter().text(rect.center_bottom() - egui::vec2(0.0, 18.0), Align2::CENTER_CENTER, hint, FontId::monospace(11.0), DIM);
        }
        if let Drag::Marquee { from, .. } = &self.drag
            && let Some(p) = ui.input(|i| i.pointer.latest_pos())
        {
            let a = *from * self.cam.z + vec2(self.cam.x, self.cam.y);
            let area = Rect::from_two_pos(rect.min + egui::vec2(a.x, a.y), p);
            ui.painter().rect(area, 0.0, ACC.gamma_multiply(0.08), Stroke::new(1.0, ACC), StrokeKind::Inside);
        }
        if let Some(i) = self.hover
            && !matches!(self.drag, Drag::Move { .. })
        {
            let it = &self.items[i];
            let size = if it.w > 0 && !it.video { format!("  {}×{}", it.w, it.h) } else if it.secs > 0.0 { format!("  {}", clock(it.secs as f64)) } else { String::new() };
            chip(ui, rect.left_bottom() + egui::vec2(12.0, -12.0), Align2::LEFT_BOTTOM, &format!("{}{size}  {:.1} MB", it.id, it.size as f32 / 1e6), TEXT);
        }
        if self.items.is_empty() {
            self.empty(ui, rect);
        }
        self.found_bar(ui, rect, screen);
    }

    fn tiles(&mut self, ui: &egui::Ui, view: &View, r: &egui::Response, dt: f32) {
        let ppp = ui.ctx().pixels_per_point();
        let flat = self.shape.is_none() && self.morph >= 1.0;
        let offset = match &self.drag {
            Drag::Move { from } => ui.input(|i| i.pointer.latest_pos()).map(|p| view::to_world(self.cam, vec2(p.x - r.rect.min.x, p.y - r.rect.min.y)) - *from),
            _ => None,
        };
        let screen = vec2(r.rect.width(), r.rect.height());
        let window = R { min: view::to_world(self.cam, Vec2::ZERO), size: screen / self.cam.z };
        let fog = self.space.as_ref().map_or(0.0, |s| s.fog);
        let mut out: Vec<(f32, Tile)> = Vec::with_capacity(4096);
        let mut want: Vec<(f32, usize, usize)> = vec![];
        let mut marks: Vec<(Pos2, f32, usize, Option<Pos2>)> = vec![];
        let mut fading = false;

        for i in 0..self.items.len() {
            let held = offset.is_some() && self.selected.contains(&i);
            if flat && !held && !self.layout.pos[i].is_some_and(|p| p.overlaps(&window)) {
                continue;
            }
            let mut p = self.pose(i);
            if let (true, Some(o)) = (held, offset) {
                p.pos += o.extend(0.0);
                p.half *= 1.05;
            }
            if p.alpha < 0.004 {
                continue;
            }
            let Some((at, depth)) = view.project(p.pos) else { continue };
            let scale = view.focal / depth;
            let reach = p.half.length() * scale;
            if !r.rect.expand(reach).contains(at) {
                continue;
            }
            let mut alpha = p.alpha * if self.active[i] { 1.0 } else { 0.12 };
            if fog > 0.0 {
                alpha *= (1.25 - depth / fog).clamp(0.0, 1.0).powf(0.8);
                if depth < 60.0 {
                    alpha *= depth / 60.0;
                }
                if alpha < 0.004 {
                    continue;
                }
            }

            let px = p.half.max_element() * 2.0 * scale * ppp;
            let ideal = if px > 300.0 { 2 } else if px > 72.0 { 1 } else { 0 };
            if !self.failed[i] {
                let far = (at - r.rect.center()).length() - px;
                let need = (0..=ideal).find(|&l| !self.gpu.has(l, i));
                if let Some(l) = need {
                    // a missing small level comes for free with the medium one
                    want.push((far, i, l.max(ideal.min(1))));
                }
            }
            let blur = self.board.blur && self.hover != Some(i);
            let level = (0..=if blur { 0 } else { ideal }).rev().find(|&l| self.gpu.has(l, i));
            let (uv, layer) = level.map_or(([0.0; 4], 0), |l| self.gpu.uv(l, i, p.half.y / p.half.x));
            for l in 0..=ideal {
                self.gpu.touch(l, i);
            }
            if level.is_some() && self.fade[i] < 1.0 {
                self.fade[i] = (self.fade[i] + dt * 5.0).min(1.0);
                fading = true;
            }
            if px > 46.0 && (self.items[i].video || (self.failed[i] && level.is_none())) && self.active[i] && alpha > 0.5 {
                let corner = (flat && p.half.x * scale > 40.0).then(|| at + egui::vec2(p.half.x, p.half.y) * scale);
                marks.push((at, px / ppp, i, corner));
            }
            let m = Mat3::from_quat(p.rot);
            let border = if held || self.selected.contains(&i) { 2.5 * ppp } else if self.hover == Some(i) { 1.2 * ppp } else { 0.0 };
            let c = hue_color(&self.items[i].folder).gamma_multiply(0.28);
            let tile = Tile {
                center: (p.pos - view.eye).to_array(),
                right: (m.x_axis * p.half.x).to_array(),
                down: (m.y_axis * p.half.y).to_array(),
                uv,
                color: [c.r() as f32 / 255.0 + 0.03, c.g() as f32 / 255.0 + 0.03, c.b() as f32 / 255.0 + 0.03, alpha],
                look: [self.fade[i], border, blur as u32 as f32, 0.0],
                tex: [layer, level.map_or(3, |l| l as u32)],
            };
            // far to near; in the flat view, whatever is being dragged stays on top
            out.push((if held { f32::MIN } else { -depth }, tile));
        }
        if fading {
            ui.ctx().request_repaint();
        }
        self.shown = out.len();
        if self.space.is_some() || self.morph < 1.0 {
            out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        } else {
            out.sort_by_key(|a| a.0 == f32::MIN);
        }

        // nearest to the middle of the screen first; workers take from the end
        want.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        want.truncate(600);
        self.loader.want(want.into_iter().rev().map(|(_, i, l)| (i, l)).collect());

        let mut grid = 40.0;
        while grid * self.cam.z < 18.0 {
            grid *= 4.0;
        }
        let mut all = Vec::with_capacity(out.len() + 1);
        if self.shape.is_none() {
            let (half, mid) = (window.size * 0.5, window.center());
            // the shader needs only the position inside one grid cell, which stays exact far from zero
            let near = mid - (mid / grid).floor() * grid;
            all.push(Tile {
                center: (mid.extend(0.0) - view.eye).to_array(),
                right: [half.x, 0.0, 0.0],
                down: [0.0, half.y, 0.0],
                uv: [near.x, near.y, 0.0, 0.0],
                color: [1.0, 1.0, 1.0, 0.13 * self.morph],
                look: [0.0, 0.0, 0.0, 1.0],
                tex: [0, 3],
            });
        }
        all.extend(out.into_iter().map(|t| t.1));
        let shape = self.gpu.paint(r.rect, &view.scene(grid, self.gpu.srgb), &all);
        ui.painter().add(shape);

        for (at, px, i, corner) in marks {
            let it = &self.items[i];
            if it.video {
                let k = (px * 0.07).clamp(5.0, 20.0);
                ui.painter().circle_filled(at, k * 1.9, Color32::from_black_alpha(120));
                let corners = vec![at + egui::vec2(-k * 0.7, -k), at + egui::vec2(k, 0.0), at + egui::vec2(-k * 0.7, k)];
                ui.painter().add(egui::Shape::convex_polygon(corners, TEXT.gamma_multiply(0.9), Stroke::NONE));
                if let (Some(c), true) = (corner, it.secs > 0.0) {
                    let text = ui.painter().layout_no_wrap(clock(it.secs as f64), FontId::monospace(11.0), TEXT);
                    let area = Align2::RIGHT_BOTTOM.anchor_size(c - egui::vec2(9.0, 7.0), text.size());
                    ui.painter().rect_filled(area.expand2(egui::vec2(4.0, 2.0)), 3.0, Color32::from_black_alpha(165));
                    ui.painter().galley(area.min, text, TEXT);
                }
                continue;
            }
            let ext = it.path.extension().map_or(String::new(), |e| e.to_string_lossy().to_uppercase());
            ui.painter().text(at, Align2::CENTER_CENTER, ext, FontId::proportional((px * 0.16).round().clamp(9.0, 40.0)), TEXT.gamma_multiply(0.75));
        }
    }

    fn labels(&self, ui: &egui::Ui, rect: Rect) {
        let c = self.cam;
        let size = ((52.0 * c.z).clamp(11.0, 44.0) / 2.0).round() * 2.0;
        for k in &self.layout.clusters {
            let at = rect.min + egui::vec2(k.rect.min.x * c.z + c.x, (k.rect.min.y + 86.0) * c.z + c.y);
            let w = k.rect.size.x * c.z;
            if w < 34.0 || at.x > rect.max.x || at.x + w < rect.min.x || at.y < rect.min.y || at.y - size > rect.max.y {
                continue;
            }
            let clip = Rect::from_min_max(pos2(at.x, at.y - size * 1.5), pos2(at.x + w + 200.0 * c.z, at.y + 4.0)).intersect(rect);
            let p = ui.painter().with_clip_rect(clip);
            let name = if k.label.is_empty() { "/" } else { &k.label };
            let done = p.text(at, Align2::LEFT_BOTTOM, name, FontId::proportional(size), hue_color(&k.label));
            p.text(pos2(done.max.x + size * 0.5, at.y), Align2::LEFT_BOTTOM, k.count, FontId::monospace((size * 0.6).round().max(9.0)), DIM);
        }
    }

    fn minimap(&mut self, ui: &mut egui::Ui, rect: Rect, screen: Vec2) {
        let Some(b) = self.layout.pos.iter().flatten().copied().reduce(R::union) else { return };
        let k = (200.0 / b.size.x).min(130.0 / b.size.y);
        let size = egui::vec2(b.size.x * k, b.size.y * k).max(egui::vec2(24.0, 24.0));
        let area = Rect::from_min_size(rect.max - size - egui::vec2(16.0, 16.0), size);
        let r = ui.interact(area.expand(5.0), egui::Id::unique("minimap"), Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(area.expand(6.0));
        p.rect(area.expand(5.0), 0.0, PANEL.gamma_multiply(0.92), Stroke::new(1.0, LINE), StrokeKind::Inside);
        let map = |v: Vec2| area.min + egui::vec2((v.x - b.min.x) * k, (v.y - b.min.y) * k);
        let boxed = |r: R| Rect::from_min_max(map(r.min), map(r.max()));
        if self.layout.clusters.is_empty() {
            let step = self.layout.pos.iter().flatten().count().div_ceil(5000).max(1);
            for q in self.layout.pos.iter().flatten().step_by(step) {
                p.rect_filled(boxed(*q), 0.0, Color32::from_gray(90));
            }
        }
        for q in &self.layout.clusters {
            p.rect_filled(boxed(q.rect), 0.0, hue_color(&q.label).gamma_multiply(0.55));
        }
        let seen = R { min: view::to_world(self.cam, Vec2::ZERO), size: screen / self.cam.z };
        p.rect_stroke(boxed(seen).intersect(area.expand(4.0)), 0.0, Stroke::new(1.5, ACC), StrokeKind::Inside);
        if let Some(q) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
            let w = b.min + vec2(q.x - area.min.x, q.y - area.min.y) / k;
            let at = screen * 0.5 - w * self.cam.z;
            (self.cam.x, self.cam.y) = (at.x, at.y);
            self.fly = None;
            self.save_camera();
        }
    }

    fn empty(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut open = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), egui::vec2(440.0, 320.0))), |ui| {
            ui.vertical_centered(|ui| {
                if let Some(Scanning { found, .. }) = &self.scan {
                    ui.add(egui::Spinner::new().size(28.0).color(ACC));
                    ui.label(format!("{} files found", found.load(Ordering::Relaxed)));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                    return;
                }
                let title = if self.root.is_some() { "No images or videos in this folder" } else { "Open a folder of images" };
                ui.label(RichText::new(title).size(22.0).strong());
                ui.label(RichText::new("or drop one onto this window").color(DIM));
                ui.add_space(12.0);
                if ui.add(egui::Button::new(RichText::new("Choose a folder…").color(BG)).fill(ACC).min_size(egui::vec2(170.0, 34.0))).clicked() {
                    self.pick_folder(PickFor::Open);
                }
                ui.add_space(16.0);
                for p in self.session.recents.iter().take(6) {
                    if ui.add(egui::Button::new(RichText::new(p.display().to_string()).color(DIM)).frame(false)).clicked() {
                        open = Some(p.clone());
                    }
                }
            });
        });
        if let Some(p) = open {
            self.open(p);
        }
    }

    fn overlays(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        let full = ui.ctx().content_rect();
        if let Drag::Move { .. } = self.drag
            && let Some(p) = ui.input(|i| i.pointer.latest_pos())
        {
            let n = self.selected.len();
            let text = if self.tab_rects.iter().any(|(_, r)| r.contains(p)) {
                Some(format!("add {n}"))
            } else {
                self.folder_rects.iter().find(|(_, r)| self.sidebar && r.contains(p)).map(|(f, _)| format!("move {n} to {}", if f.is_empty() { "/" } else { f }))
            };
            if let Some(t) = text {
                chip(ui, p + egui::vec2(14.0, 34.0), Align2::LEFT_TOP, &t, ACC);
            }
        }
        if let Some((text, at)) = &self.toast {
            if at.elapsed().as_secs_f32() < 3.0 {
                // clear of the thumbnails or the video controls
                let up = if self.viewer.is_some() { 150.0 } else { 44.0 };
                chip(ui, full.center_bottom() - egui::vec2(0.0, up), Align2::CENTER_BOTTOM, text, TEXT);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            } else {
                self.toast = None;
            }
        }
        if self.stats {
            let n = self.frames.len().max(2);
            let span = self.frames.last().zip(self.frames.first()).map_or(1.0, |(b, a)| (b.0 - a.0).as_secs_f32()).max(1e-3);
            let cpu = self.frames.iter().map(|f| f.1).sum::<f32>() / n as f32;
            let ready = (0..self.items.len()).filter(|&i| self.gpu.has(0, i)).count();
            let text = format!(
                "{:.0} fps · {cpu:.2} ms cpu · {} tiles drawn · {ready}/{} loaded · {} MB vram",
                (n - 1) as f32 / span, self.shown, self.items.len(), self.gpu.memory() >> 20
            );
            chip(ui, full.left_bottom() + egui::vec2(242.0, -76.0), Align2::LEFT_BOTTOM, &text, ACC);
        }
        if self.help {
            const KEYS: &[(&str, &str)] = &[
                ("drag background, wheel", "pan, zoom to the cursor"),
                ("drag a tile", "move it; onto a tab or + to add it, onto a folder to move the file"),
                ("right-click", "everything that can be done with a tile or the board"),
                ("Ctrl+Z   Ctrl+Y", "undo, redo"),
                ("R", "moved tiles back in place (selected ones, or all)"),
                ("Shift + click / drag", "select several"),
                ("double-click, Enter", "open; ? there lists its own shortcuts"),
                ("Space or middle button + drag", "pan from anywhere"),
                ("F   0   + -", "fit all, 100%, zoom"),
                ("G", "folders, flow, timeline, colors"),
                ("3", "2D / 3D"),
                ("B", "blur"),
                ("/", "search"),
                ("Ctrl+A   Ctrl+C   Esc   Del", "select all, copy, clear, remove"),
                ("F2   F5", "rename, rescan"),
                ("P   F11", "slideshow, full screen"),
                ("Alt+1…9", "switch tab"),
                ("\\   F3   Ctrl+Q", "sidebar, performance numbers, quit"),
            ];
            const VIEWER: &[(&str, &str)] = &[
                ("arrows, Space, swipe", "next or previous"),
                ("Home End   PgUp PgDn", "first, last, ten back or on"),
                ("wheel   + -", "zoom to the cursor"),
                ("double-click, 1   0", "100 %, all of it"),
                ("drag", "move around when enlarged"),
                ("R   Shift+R   H   V", "turn right, left; mirror; upside down"),
                ("I   T", "file details, thumbnails"),
                ("P   F", "slideshow, full screen"),
                ("Ctrl+C   F2   Del", "copy, rename, trash (Ctrl+Z brings back)"),
                ("video: Space, click", "play or pause"),
                ("video: J L   M", "5 s back or on, mute"),
                ("Esc, swipe down", "close"),
            ];
            let keys = if self.viewer.is_some() { VIEWER } else { KEYS };
            let m = egui::Modal::new(egui::Id::unique("help")).show(ui.ctx(), |ui| {
                egui::Grid::new("keys").spacing([28.0, 7.0]).show(ui, |ui| {
                    for (k, what) in keys {
                        ui.label(RichText::new(*k).monospace().color(ACC));
                        ui.label(*what);
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Canvas Board {}", crate::update::VERSION)).small().color(DIM));
            });
            if m.should_close() {
                self.help = false;
            }
        }
        self.update_bar(ui, full.right_top() + egui::vec2(-12.0, 60.0));
        self.dialog(ui.ctx().clone());
        self.show_viewer(ui, full, screen);
    }

    fn dialog(&mut self, ctx: egui::Context) {
        let Some(mut ask) = self.ask.take() else { return };
        let mut answer = None;
        let m = egui::Modal::new(egui::Id::unique("ask")).show(&ctx, |ui| {
            ui.set_width(320.0);
            let yes = match &mut ask {
                Ask::Trash(list) => {
                    let what = if let [id] = &list[..] { id.clone() } else { format!("{} files", list.len()) };
                    ui.label(RichText::new(format!("Move {what} to the trash?")).strong());
                    ui.label(RichText::new("Ctrl+Z brings it back.").color(DIM));
                    "Move to trash"
                }
                Ask::RenameTab(_, name) | Ask::RenameFile(_, name) => {
                    ui.label(RichText::new("New name").strong());
                    let r = ui.text_edit_singleline(name);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        answer = Some(true);
                    }
                    r.request_focus();
                    "Rename"
                }
            };
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && m.should_close() {
            answer = Some(false);
        }
        match (answer, ask) {
            (None, ask) => self.ask = Some(ask),
            (Some(true), Ask::Trash(list)) => {
                self.viewer_leaves(&list);
                self.trash(&list);
            }
            (Some(true), Ask::RenameFile(id, name)) => self.rename_file(&id, &name),
            (Some(true), Ask::RenameTab(id, name)) => {
                self.note("renamed a tab");
                if let Some(t) = self.board.tabs.iter_mut().find(|t| t.id == id)
                    && !name.trim().is_empty()
                {
                    t.name = name.trim().to_string();
                    self.save_soon();
                }
            }
            (Some(false), _) => {}
        }
    }

    fn quit(&mut self) {
        self.quit = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for App {
    /// Also runs while the window is hidden, unlike `ui`.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(e) = self.tray_events.try_recv() {
            if self.stats {
                println!("tray: {e:?}");
            }
            if e == tray::Event::Quit {
                self.quit();
                continue;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            if let Some(p) = store::handed_over() {
                self.open(p);
            }
            if e == tray::Event::Update {
                self.check_updates(true);
            }
        }
        self.follow_updates();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit && self.tray.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            // also ends the sound of a video
            self.close_viewer();
            self.save_now();
            let _ = store::save(&store::session_file(), &self.session);
            if self.stats {
                println!("tray: hidden");
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let begin = Instant::now();
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        self.receive();
        ui.input(|i| {
            let v = i.viewport();
            if v.fullscreen == Some(true) || v.minimized == Some(true) {
                return;
            }
            self.session.maximized = v.maximized == Some(true);
            if let Some(r) = v.inner_rect.filter(|r| !self.session.maximized && r.width() > 1.0) {
                let zoom = i.pixels_per_point / v.native_pixels_per_point.unwrap_or(i.pixels_per_point);
                self.session.size = (r.size() * zoom).into();
            }
        });

        let full = ui.max_rect();
        let side = if self.sidebar && !self.items.is_empty() { 230.0 } else { 0.0 };
        let screen = vec2(full.width() - side, full.height() - 48.0);
        let frame = |m: i8| egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(12, m));
        egui::Panel::top("bar").exact_size(48.0).resizable(false).frame(frame(0)).show(ui, |ui| self.top_bar(ui, screen));
        if side > 0.0 {
            egui::Panel::left("side").exact_size(side).resizable(false).frame(frame(12)).show(ui, |ui| self.side_bar(ui, screen));
        }
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(BG)).show(ui, |ui| self.canvas(ui, dt));
        self.overlays(ui, screen);
        self.back_to_tile(screen);

        // a pause is not a slow frame
        if self.frames.last().is_some_and(|f| (begin - f.0).as_millis() > 250) {
            self.frames.clear();
        }
        self.frames.push((begin, begin.elapsed().as_secs_f32() * 1000.0));
        if self.frames.len() > 60 {
            self.frames.remove(0);
        }
        if self.dirty.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(650));
        }
    }

    fn on_exit(&mut self) {
        self.save_now();
        let _ = store::save(&store::session_file(), &self.session);
    }
}

/* ------------------------------------------------------------- helpers */

fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.button_padding = egui::vec2(9.0, 5.0);
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(74, 88, 24);
        v.selection.stroke = Stroke::new(1.0, ACC);
        v.extreme_bg_color = Color32::from_rgb(24, 24, 29);
    });
}

/// In menus: a click between two entries would close the menu and do nothing.
fn no_gaps(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.spacing_mut().interact_size.y = 25.0;
}

fn chip(ui: &egui::Ui, at: Pos2, anchor: Align2, text: &str, color: Color32) {
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("chips")));
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(12.5), color);
    let r = anchor.anchor_size(at, g.size() + egui::vec2(18.0, 10.0));
    p.rect(r, 3.0, PANEL.gamma_multiply(0.95), Stroke::new(1.0, LINE), StrokeKind::Inside);
    p.galley(r.min + egui::vec2(9.0, 5.0), g, color);
}

/// Same folder colours as the web app (hueOf in lib/layout.ts).
fn hue_color(folder: &str) -> Color32 {
    let h = folder.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32)) % 360;
    egui::ecolor::Hsva::new(h as f32 / 360.0, 0.5, 0.95, 1.0).into()
}

/// x turns left/right, y tilts up/down.
fn look_quat(look: Vec2) -> Quat {
    Quat::from_euler(EulerRot::YXZ, look.x, look.y, 0.0)
}

fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().to_string())
}

fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut f = std::pin::pin!(f);
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut std::task::Context::from_waker(&waker)) {
            return v;
        }
        std::thread::park();
    }
}

fn open_external(p: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(program).arg(p).spawn().map(drop)
}

fn reveal(p: &Path) -> std::io::Result<()> {
    if cfg!(target_os = "macos") {
        return std::process::Command::new("open").arg("-R").arg(p).spawn().map(drop);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer parses this itself, so it has to arrive with exactly these quotes
        return std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(drop);
    }
    #[cfg(not(windows))]
    open_external(p.parent().unwrap_or(p))
}
