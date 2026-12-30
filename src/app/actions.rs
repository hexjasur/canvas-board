//! What can be done to files and to the board: undo, menus, rename, move, copy, finding copies.

use super::*;
use crate::similar;

/// One thing that can be undone. Holds the board as it is on the other side of the step.
pub(super) struct Step {
    what: String,
    /// tab and layout that were showing, so that undoing is visible
    view: (String, String),
    board: Kept,
    /// renamed or moved on disk: before, after
    files: Vec<(PathBuf, PathBuf)>,
    trashed: Vec<PathBuf>,
}

type Overrides = BTreeMap<String, BTreeMap<String, Xy>>;
struct Kept(Vec<TabDef>, Overrides, Vec<String>);

impl Kept {
    fn of(b: &Board) -> Self {
        Kept(b.tabs.clone(), b.overrides.clone(), b.hidden.clone())
    }

    fn swap(&mut self, b: &mut Board) {
        std::mem::swap(&mut self.0, &mut b.tabs);
        std::mem::swap(&mut self.1, &mut b.overrides);
        std::mem::swap(&mut self.2, &mut b.hidden);
    }
}

/// Results of work done on other threads.
pub(super) enum Msg {
    Say(String),
    CopyImage(egui::ColorImage),
    Trashed(Vec<PathBuf>, Option<String>),
    Rescan,
}

/// A temporary board made by a search through the pictures themselves.
pub(super) struct Found {
    /// the picture others are compared with; None = looking for copies
    pub like: Option<String>,
    pub groups: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum PickFor {
    Open,
    CopyTo,
}

pub(super) const FOUND: &str = "found";

/// Held while files go to the trash or come back, so that a quick undo waits for the deletion.
static TRASH: Mutex<()> = Mutex::new(());

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Changes ids after files were renamed. Moved files lose their place among the folder clusters.
fn rekey(b: &mut Board, new: &HashMap<String, String>, moved: bool) {
    for id in b.tabs.iter_mut().flat_map(|t| &mut t.ids) {
        if let Some(n) = new.get(id) {
            *id = n.clone();
        }
    }
    for (key, places) in &mut b.overrides {
        for (old, n) in new {
            if let Some(p) = places.remove(old)
                && !(moved && key == "all:folders")
            {
                places.insert(n.clone(), p);
            }
        }
    }
}

impl App {
    /* ------------------------------------------------------------ undo */

    /// Call before changing tabs, positions or hidden folders.
    pub(super) fn note(&mut self, what: impl Into<String>) {
        self.redo.clear();
        self.undo.push(Step {
            what: what.into(),
            view: (self.board.active_tab.clone(), self.board.layout.clone()),
            board: Kept::of(&self.board),
            files: vec![],
            trashed: vec![],
        });
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
    }

    pub(super) fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|s| s.what.as_str())
    }

    pub(super) fn step_back(&mut self, redo: bool, screen: Vec2) {
        if !matches!(self.drag, Drag::None) {
            return;
        }
        let Some(mut s) = (if redo { self.redo.pop() } else { self.undo.pop() }) else {
            self.say(if redo { "Nothing to redo" } else { "Nothing to undo" });
            return;
        };
        self.set_found(None, screen);
        let mut error = None;
        // the last rename is undone first
        let pairs: Vec<_> = if redo { s.files.clone() } else { s.files.iter().rev().map(|(a, b)| (b.clone(), a.clone())).collect() };
        for (from, to) in pairs {
            match files::rename(&from, &to) {
                Ok(()) => self.alias(&from, &to),
                Err(e) => error = Some(e.to_string()),
            }
        }
        if !s.trashed.is_empty() {
            let (paths, tx, ctx) = (s.trashed.clone(), self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _turn = TRASH.lock();
                let r = if redo { trash::delete_all(&paths).map_err(|e| e.to_string()) } else { files::restore(&paths) };
                if let Err(e) = r {
                    let _ = tx.send(Msg::Say(e));
                }
                let _ = tx.send(Msg::Rescan);
                ctx.request_repaint();
            });
        }
        let disk = !s.files.is_empty();
        let done = format!("{}: {}", if redo { "Redone" } else { "Undone" }, s.what);
        self.switch_board(
            |b| {
                s.board.swap(b);
                (b.active_tab, b.layout) = s.view.clone();
            },
            screen,
        );
        self.say(error.unwrap_or(done));
        if redo { self.undo.push(s) } else { self.redo.push(s) }
        if disk {
            self.rescan(true);
        }
    }

    /// Sends tiles back to where the layout puts them; with an empty list, all of this board.
    pub(super) fn reset(&mut self, list: &[usize]) {
        let key = self.key();
        let Some(moved) = self.board.overrides.get(&key) else { return self.say("Nothing was moved here") };
        let n = if list.is_empty() { moved.len() } else { list.iter().filter(|&&i| moved.contains_key(&self.items[i].id)).count() };
        if n == 0 {
            return self.say("Nothing was moved here");
        }
        self.note(format!("reset {}", count(n, "position")));
        if list.is_empty() {
            self.board.overrides.remove(&key);
        } else if let Some(moved) = self.board.overrides.get_mut(&key) {
            for &i in list {
                moved.remove(&self.items[i].id);
            }
        }
        self.save_soon();
        self.relayout();
        self.say(format!("{} back in place", count(n, "tile")));
    }

    pub(super) fn anything_moved(&self) -> bool {
        self.board.overrides.get(&self.key()).is_some_and(|m| !m.is_empty())
    }

    /* ------------------------------------------------------------ disk */

    fn id_of(&self, p: &Path) -> String {
        let rel = self.root.as_deref().and_then(|r| p.strip_prefix(r).ok()).unwrap_or(p);
        rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
    }

    /// Lets the next scan know that a new name belongs to a picture that is already loaded.
    fn alias(&mut self, from: &Path, to: &Path) {
        let (from, to) = (self.id_of(from), self.id_of(to));
        let first = self.aliases.remove(&from).unwrap_or(from);
        self.aliases.insert(to, first);
    }

    fn rename_on_disk(&mut self, what: String, pairs: Vec<(PathBuf, PathBuf)>, moved: bool) {
        self.note(what.clone());
        let (mut done, mut error) = (vec![], None);
        for (from, to) in pairs {
            match files::rename(&from, &to) {
                Ok(()) => {
                    self.alias(&from, &to);
                    done.push((from, to));
                }
                Err(e) => error = Some(e.to_string()),
            }
        }
        let new = done.iter().map(|(a, b)| (self.id_of(a), self.id_of(b))).collect();
        rekey(&mut self.board, &new, moved);
        if done.is_empty() {
            self.undo.pop();
        } else {
            self.undo.last_mut().unwrap().files = done;
            self.save_soon();
            self.rescan(true);
        }
        self.say(error.unwrap_or_else(|| format!("{what} · Ctrl+Z to undo")));
    }

    pub(super) fn move_to_folder(&mut self, list: &[usize], folder: &str) {
        let Some(root) = self.root.clone() else { return };
        let dir = if folder.is_empty() { root } else { root.join(folder) };
        // names given out in this round, so that two files with one name cannot meet
        let mut taken = HashSet::new();
        let mut pairs = vec![];
        for &i in list.iter().filter(|&&i| self.items[i].folder != folder) {
            let it = &self.items[i];
            let mut to = files::free_path(&dir, &it.name);
            let mut k = 2;
            while !taken.insert(to.to_string_lossy().to_lowercase()) {
                let p = Path::new(&it.name);
                let ext = p.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
                to = files::free_path(&dir, &format!("{} ({k}){ext}", p.file_stem().unwrap_or_default().to_string_lossy()));
                k += 1;
            }
            pairs.push((it.path.clone(), to));
        }
        if pairs.is_empty() {
            return self.say("Already in this folder");
        }
        let what = format!("{} moved to {}", count(pairs.len(), "file"), if folder.is_empty() { "/" } else { folder });
        self.rename_on_disk(what, pairs, true);
    }

    pub(super) fn rename_file(&mut self, id: &str, stem: &str) {
        let Some(&i) = self.index.get(id) else { return };
        let from = self.items[i].path.clone();
        let ext = from.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
        let name = format!("{}{ext}", stem.trim());
        if let Some(why) = files::bad_name(stem.trim()) {
            return self.say(why);
        }
        if name != self.items[i].name {
            self.rename_on_disk(format!("{} renamed to {name}", self.items[i].name), vec![(from.clone(), from.with_file_name(&name))], false);
        }
    }

    pub(super) fn trash(&mut self, ids: &[String]) {
        let paths: Vec<PathBuf> = ids.iter().filter_map(|id| self.index.get(id)).map(|&i| self.items[i].path.clone()).collect();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _turn = TRASH.lock();
            let (mut gone, mut error) = (vec![], None);
            for p in paths {
                match trash::delete(&p) {
                    Ok(()) => gone.push(p),
                    Err(e) => error = Some(e.to_string()),
                }
            }
            let _ = tx.send(Msg::Trashed(gone, error));
            ctx.request_repaint();
        });
    }

    pub(super) fn messages(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Say(s) => self.say(s),
                Msg::Rescan => self.rescan(true),
                Msg::CopyImage(img) => {
                    self.ctx.copy_image(img);
                    self.say("Picture copied");
                }
                Msg::Trashed(gone, error) => {
                    let what = format!("{} moved to trash", count(gone.len(), "file"));
                    if !gone.is_empty() {
                        self.note(what.clone());
                        self.undo.last_mut().unwrap().trashed = gone;
                        self.rescan(true);
                    }
                    self.say(error.map_or(format!("{what} · Ctrl+Z to undo"), |e| format!("{what}, but: {e}")));
                }
            }
        }
    }

    /* ------------------------------------------------------- clipboard */

    /// One picture is copied as a picture, anything else as a list of paths.
    pub(super) fn copy(&mut self, list: &[usize]) {
        match list {
            [] => {}
            [i] if !self.items[*i].video => {
                let (path, tx, ctx) = (self.items[*i].path.clone(), self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let made = std::panic::catch_unwind(|| media::decode(&path)).ok().flatten();
                    let _ = tx.send(made.map_or(Msg::Say("Could not read this picture".into()), |i| Msg::CopyImage(pictures::color_image(i))));
                    ctx.request_repaint();
                });
            }
            _ => self.copy_paths(list),
        }
    }

    fn copy_paths(&mut self, list: &[usize]) {
        let lines: Vec<String> = list.iter().map(|&i| self.items[i].path.display().to_string()).collect();
        self.ctx.copy_text(lines.join(if cfg!(windows) { "\r\n" } else { "\n" }));
        self.say(format!("{} copied", count(list.len(), "path")));
    }

    pub(super) fn copy_files_to(&mut self, dir: PathBuf) {
        let list = std::mem::take(&mut self.to_copy);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.say(format!("Copying {}…", count(list.len(), "file")));
        std::thread::spawn(move || {
            let (n, error) = files::copy_all(&list, &dir);
            let text = format!("{} copied to {}", count(n, "file"), dir.display());
            let _ = tx.send(Msg::Say(error.map_or(text.clone(), |e| format!("{text}, but: {e}"))));
            ctx.request_repaint();
        });
    }

    /* ------------------------------------------------- similar, copies */

    pub(super) fn set_found(&mut self, found: Option<Found>, screen: Vec2) {
        if self.found.is_none() && found.is_none() {
            return;
        }
        if self.found.is_none() {
            let key = self.key();
            self.board.cameras.insert(key, self.cam);
        }
        self.found = found;
        self.board.overrides.remove(FOUND);
        self.board.cameras.remove(FOUND);
        self.selected.clear();
        self.relayout();
        let saved = self.board.cameras.get(&self.key()).copied();
        if let Some(c) = saved.or_else(|| self.bounds().map(|b| view::fit(b, screen))) {
            self.fly_to(c);
        }
    }

    pub(super) fn find_similar(&mut self, i: usize, screen: Vec2) {
        if self.sigs[i].is_none() {
            return self.say("This one is still being read");
        }
        self.set_shape(None, screen);
        let like = Some(self.items[i].id.clone());
        let groups = self.look_for(like.as_deref());
        self.set_found(Some(Found { like, groups }), screen);
    }

    pub(super) fn find_copies(&mut self, screen: Vec2) {
        let groups = self.look_for(None);
        if groups.is_empty() {
            return self.say(if self.loaded { "No copies here" } else { "No copies so far, still reading the pictures" });
        }
        self.set_shape(None, screen);
        self.set_found(Some(Found { like: None, groups }), screen);
    }

    /// More files were read or the folder changed: search again.
    pub(super) fn refresh_found(&mut self) {
        let Some(f) = self.found.take() else { return };
        let groups = self.look_for(f.like.as_deref());
        self.found = Some(Found { like: f.like, groups });
    }

    fn look_for(&self, like: Option<&str>) -> Vec<(String, Vec<String>)> {
        let ids = |l: Vec<usize>| l.into_iter().map(|i| self.items[i].id.clone()).collect::<Vec<_>>();
        let Some(like) = like else {
            let shape: Vec<f32> = self.items.iter().map(|it| it.h as f32 / it.w.max(1) as f32).collect();
            return similar::copies(&self.sigs, &shape)
                .into_iter()
                .map(|mut g| {
                    // the best one first
                    g.sort_by_key(|&i| std::cmp::Reverse((self.items[i].w as u64 * self.items[i].h as u64, self.items[i].size)));
                    (self.items[g[0]].name.clone(), ids(g))
                })
                .collect();
        };
        let Some((i, me)) = self.index.get(like).and_then(|&i| Some((i, self.sigs[i].as_ref()?))) else { return vec![] };
        let mut near: Vec<(f32, usize)> = (0..self.items.len())
            .filter(|&k| k != i)
            .filter_map(|k| Some((me.distance(self.sigs[k].as_ref()?), k)))
            .filter(|d| d.0 < 0.55)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(80);
        vec![(String::new(), ids(std::iter::once(i).chain(near.into_iter().map(|d| d.1)).collect()))]
    }

    /// What the temporary board is showing, with the way out.
    pub(super) fn found_bar(&mut self, ui: &egui::Ui, rect: Rect, screen: Vec2) {
        let Some(f) = &self.found else { return };
        let n: usize = f.groups.iter().map(|g| g.1.len()).sum();
        let text = match &f.like {
            Some(id) => format!("{} similar to {}", n.saturating_sub(1), id.rsplit('/').next().unwrap_or(id)),
            None => format!("{} in {}", count(n, "file"), count(f.groups.len(), "group")),
        };
        let (copies, loaded) = (f.like.is_none(), self.loaded);
        let (mut close, mut pick) = (false, false);
        egui::Area::new(egui::Id::unique("found")).order(egui::Order::Middle).pivot(Align2::CENTER_TOP).fixed_pos(rect.center_top() + egui::vec2(0.0, 12.0)).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(text);
                    if !loaded {
                        ui.label(RichText::new("still reading…").color(DIM));
                    }
                    pick = copies && ui.button("Select all but the best").on_hover_text("Keeps the largest of each group; Del then moves the rest to the trash").clicked();
                    close = ui.button("Back").on_hover_text("Esc").clicked();
                });
            });
        });
        if pick && let Some(f) = &self.found {
            self.selected = f.groups.iter().flat_map(|g| &g.1[1..]).filter_map(|id| self.index.get(id).copied()).collect();
        }
        if close {
            self.set_found(None, screen);
        }
    }

    /* ----------------------------------------------------------- menus */

    /// Right-click on a tile: acts on the whole selection if the tile is part of it.
    pub(super) fn tile_menu(&mut self, ui: &mut egui::Ui, list: &[usize], screen: Vec2) {
        let Some(&i) = list.first() else { return };
        no_gaps(ui);
        ui.set_min_width(190.0);
        let one = list.len() == 1;
        ui.label(RichText::new(if one { self.items[i].name.clone() } else { count(list.len(), "file") }).small().color(DIM));
        let in_viewer = self.viewer.is_some();
        if one {
            if !in_viewer && ui.button("Open").clicked() {
                self.open_item(i);
                ui.close();
            }
            if ui.button("Open in another program").clicked() {
                self.open_outside(i);
                ui.close();
            }
            if ui.button("Show in folder").clicked() {
                if let Err(e) = reveal(&self.items[i].path) {
                    self.say(e.to_string());
                }
                ui.close();
            }
            ui.separator();
            if !self.items[i].video && ui.add(egui::Button::new("Copy picture").shortcut_text("Ctrl+C")).clicked() {
                self.copy(list);
                ui.close();
            }
        }
        if ui.button(if one { "Copy path" } else { "Copy paths" }).clicked() {
            self.copy_paths(list);
            ui.close();
        }
        if ui.button("Copy to a folder…").clicked() {
            self.to_copy = list.iter().map(|&i| self.items[i].path.clone()).collect();
            self.pick_folder(PickFor::CopyTo);
            ui.close();
        }
        if one && ui.add(egui::Button::new("Rename…").shortcut_text("F2")).clicked() {
            self.ask_rename(i);
            ui.close();
        }
        if !in_viewer {
            ui.separator();
            if one && ui.button("Find similar").clicked() {
                self.find_similar(i, screen);
                ui.close();
            }
            ui.menu_button("Add to tab", |ui| {
                no_gaps(ui);
                let tabs: Vec<_> = self.board.tabs.iter().map(|t| (t.id.clone(), t.name.clone())).collect();
                for (id, name) in tabs.into_iter().chain([("+".into(), "New tab".into())]) {
                    if ui.button(name).clicked() {
                        self.add_to_tab(&id, list);
                        ui.close();
                    }
                }
            });
            if self.tab().is_some() && ui.add(egui::Button::new("Remove from this tab").shortcut_text("Del")).clicked() {
                self.remove_from_tab(list);
                ui.close();
            }
            if self.shape.is_none() && self.anything_moved() && ui.add(egui::Button::new("Reset position").shortcut_text("R")).clicked() {
                self.reset(list);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Move to trash…").clicked() {
            self.ask_trash(list);
            ui.close();
        }
    }

    /// Right-click on the background.
    pub(super) fn board_menu(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        no_gaps(ui);
        ui.set_min_width(190.0);
        self.undo_buttons(ui, screen);
        ui.separator();
        if self.shape.is_none()
            && ui.add(egui::Button::new("Fit all").shortcut_text("F")).clicked()
            && let Some(b) = self.bounds()
        {
            self.fly_to(view::fit(b, screen));
            ui.close();
        }
        if ui.add(egui::Button::new("Select all").shortcut_text("Ctrl+A")).clicked() {
            self.select_all();
            ui.close();
        }
        ui.separator();
        self.tool_buttons(ui, screen);
    }

    fn undo_buttons(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        let name = |verb: &str, s: Option<&Step>| s.map_or(verb.to_string(), |s| format!("{verb}: {}", s.what));
        let (undo, redo) = (name("Undo", self.undo.last()), name("Redo", self.redo.last()));
        if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(undo).shortcut_text("Ctrl+Z")).clicked() {
            self.step_back(false, screen);
            ui.close();
        }
        if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(redo).shortcut_text("Ctrl+Y")).clicked() {
            self.step_back(true, screen);
            ui.close();
        }
        if ui.add_enabled(self.anything_moved(), egui::Button::new("Reset all positions").shortcut_text("R")).clicked() {
            self.reset(&[]);
            ui.close();
        }
    }

    pub(super) fn tool_buttons(&mut self, ui: &mut egui::Ui, screen: Vec2) {
        if ui.add(egui::Button::new("Slideshow").shortcut_text("P")).clicked() {
            self.start_slideshow();
            ui.close();
        }
        if ui.button("Find copies").on_hover_text("The same picture saved more than once, also at another size or quality").clicked() {
            self.find_copies(screen);
            ui.close();
        }
        if ui.add(egui::Button::new("Rescan folder").shortcut_text("F5")).clicked() {
            self.rescan(false);
            ui.close();
        }
    }

    pub(super) fn select_all(&mut self) {
        self.selected = (0..self.items.len()).filter(|&i| self.layout.pos[i].is_some() && self.active[i]).collect();
    }

    pub(super) fn remove_from_tab(&mut self, list: &[usize]) {
        let Some(id) = self.tab().map(|t| t.id.clone()) else { return };
        self.note(format!("{} taken off the tab", count(list.len(), "tile")));
        let gone: HashSet<&str> = list.iter().map(|&i| self.items[i].id.as_str()).collect();
        if let Some(t) = self.board.tabs.iter_mut().find(|t| t.id == id) {
            t.ids.retain(|i| !gone.contains(i.as_str()));
        }
        self.selected.clear();
        self.save_soon();
        self.relayout();
    }

    pub(super) fn ask_rename(&mut self, i: usize) {
        let stem = Path::new(&self.items[i].name).file_stem().unwrap_or_default().to_string_lossy().to_string();
        self.ask = Some(Ask::RenameFile(self.items[i].id.clone(), stem));
    }

    pub(super) fn ask_trash(&mut self, list: &[usize]) {
        self.ask = Some(Ask::Trash(list.iter().map(|&i| self.items[i].id.clone()).collect()));
    }

    pub(super) fn open_outside(&mut self, i: usize) {
        if let Err(e) = open_external(&self.items[i].path) {
            self.say(format!("Could not open it: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_file_keeps_its_tabs_and_places() {
        let at = |x| Xy { x, y: 0.0 };
        let mut b = Board { tabs: vec![TabDef { id: "t".into(), name: "T".into(), ids: vec!["a/1.jpg".into(), "2.jpg".into()] }], ..Default::default() };
        for key in ["all:folders", "t"] {
            b.overrides.insert(key.into(), BTreeMap::from([("a/1.jpg".to_string(), at(5.0)), ("2.jpg".to_string(), at(7.0))]));
        }
        let before = Kept::of(&b);
        rekey(&mut b, &HashMap::from([("a/1.jpg".to_string(), "b/1.jpg".to_string())]), true);
        assert_eq!(b.tabs[0].ids, ["b/1.jpg", "2.jpg"]);
        assert_eq!(b.overrides["t"]["b/1.jpg"], at(5.0));
        assert_eq!(b.overrides["all:folders"].keys().collect::<Vec<_>>(), ["2.jpg"]);
        let mut s = before;
        s.swap(&mut b);
        assert_eq!(b.tabs[0].ids, ["a/1.jpg", "2.jpg"]);
        assert_eq!(b.overrides["all:folders"]["a/1.jpg"], at(5.0));
    }
}
