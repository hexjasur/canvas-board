//! Pictures for the viewer, read on other threads: the open one, its neighbours and the
//! row of thumbnails.

use std::sync::mpsc::{TryRecvError, sync_channel};

use super::*;

/// Thumbnails kept on the GPU before the ones that went out of sight are dropped.
const KEEP: usize = 300;
/// Neighbours bigger than this are only read once they are opened.
const BIG: u64 = 60_000_000;

/// Changes when the file does.
pub(super) fn key(it: &Item) -> String {
    format!("{}|{}", it.id, it.mtime)
}

pub(super) fn color_image(img: image::DynamicImage) -> egui::ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    if img.color().has_alpha() { egui::ColorImage::from_rgba_unmultiplied(size, &img.into_rgba8()) } else { egui::ColorImage::from_rgb(size, &img.into_rgb8()) }
}

/// One picture in two sizes: reduced with care for the whole screen, and all of it for zooming.
#[derive(Default)]
pub(super) struct Shot {
    load: Option<Receiver<Option<Decoded>>>,
    pub failed: bool,
    pub size: Option<egui::Vec2>,
    fit: Option<egui::TextureHandle>,
    all: Option<egui::ColorImage>,
    all_tex: Option<egui::TextureHandle>,
}

struct Decoded {
    size: egui::Vec2,
    fit: egui::ColorImage,
    all: Option<egui::ColorImage>,
}

impl Shot {
    fn read(it: &Item, ctx: &egui::Context) -> Shot {
        let (tx, rx) = channel();
        let (path, movie) = (it.path.clone(), it.video);
        let (max, screen) = ctx.input(|i| {
            let monitor = i.viewport().monitor_size.unwrap_or(i.content_rect().size());
            (i.max_texture_side.min(8192) as u32, monitor * i.pixels_per_point)
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let made = std::panic::catch_unwind(|| {
                let mut img = if movie { crate::video::poster(&path)? } else { media::decode(&path)? };
                if img.width().max(img.height()) > max {
                    img = media::shrink(&img, max)?;
                }
                let size = egui::vec2(img.width() as f32, img.height() as f32);
                let k = (screen / size).min_elem();
                let fit = if k < 0.8 { media::shrink(&img, (size.max_elem() * k).ceil().max(1.0) as u32) } else { None };
                Some(match fit {
                    Some(fit) => Decoded { size, fit: color_image(fit), all: Some(color_image(img)) },
                    None => Decoded { size, fit: color_image(img), all: None },
                })
            });
            let _ = tx.send(made.ok().flatten());
            ctx.request_repaint();
        });
        Shot { load: Some(rx), ..Default::default() }
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let Some(got) = self.load.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.load = None;
        self.failed = got.is_none();
        if let Some(d) = got {
            self.size = Some(d.size);
            self.fit = Some(ctx.load_texture("picture", d.fit, egui::TextureOptions::LINEAR));
            self.all = d.all;
        }
    }

    pub fn ready(&self) -> bool {
        self.fit.is_some()
    }

    /// The version to draw when its long side covers `px` pixels of the screen.
    pub fn texture(&mut self, ctx: &egui::Context, px: f32) -> Option<egui::TextureHandle> {
        let fit = self.fit.as_ref()?;
        if px > fit.resolution_vec2().max_elem() * 1.05 {
            if let Some(all) = self.all.take() {
                self.all_tex = Some(ctx.load_texture("whole picture", all, egui::TextureOptions::LINEAR));
            }
            if self.all_tex.is_some() {
                return self.all_tex.clone();
            }
        }
        Some(fit.clone())
    }
}

/// The open picture and the ones beside it.
#[derive(Default)]
pub(super) struct Shots(HashMap<String, Shot>);

impl Shots {
    pub fn receive(&mut self, ctx: &egui::Context, keep: &[String]) {
        self.0.retain(|k, _| keep.contains(k));
        self.0.values_mut().for_each(|s| s.receive(ctx));
    }
    pub fn get(&mut self, key: &str) -> Option<&mut Shot> {
        self.0.get_mut(key)
    }
    pub fn want(&mut self, it: &Item, ctx: &egui::Context) {
        self.0.entry(key(it)).or_insert_with(|| Shot::read(it, ctx));
    }
    pub fn want_neighbour(&mut self, it: &Item, ctx: &egui::Context) {
        if !it.video && it.w as u64 * it.h as u64 <= BIG {
            self.want(it, ctx);
        }
    }
}

/// A GIF, WebP or PNG that moves. Frames are made just ahead of time, so length costs no memory.
pub(super) struct Motion {
    frames: Receiver<(egui::ColorImage, Duration)>,
    pub tex: Option<egui::TextureHandle>,
    next: Instant,
    over: bool,
}

impl Motion {
    pub fn open(it: &Item, ctx: &egui::Context) -> Option<Motion> {
        let ext = it.path.extension()?.to_str()?.to_ascii_lowercase();
        if !["gif", "webp", "png"].contains(&ext.as_str()) {
            return None;
        }
        let (tx, frames) = sync_channel(2);
        let (path, ctx) = (it.path.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                media::animate(&path, |img, wait| {
                    let ok = tx.send((color_image(img.into()), wait)).is_ok();
                    ctx.request_repaint();
                    ok
                })
            }));
        });
        Some(Motion { frames, tex: None, next: Instant::now(), over: false })
    }

    pub fn step(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if now >= self.next && !self.over {
            match self.frames.try_recv() {
                Ok((img, wait)) => {
                    match &mut self.tex {
                        Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                        None => self.tex = Some(ctx.load_texture("frame", img, egui::TextureOptions::LINEAR)),
                    }
                    // keep the beat, but do not hurry after a pause
                    self.next = (self.next + wait).max(now);
                }
                Err(TryRecvError::Disconnected) => self.over = true,
                // the decoder asks for a repaint when it has the next one
                Err(TryRecvError::Empty) => {}
            }
        }
        if !self.over && self.next > now {
            ctx.request_repaint_after(self.next - now);
        }
    }
}

type Made = (String, Option<egui::ColorImage>);

/// Small pictures by file, read in the order they are asked for, newest first.
pub(super) struct Thumbs {
    ask: Sender<Vec<Item>>,
    made: Receiver<Made>,
    asked: HashSet<String>,
    tex: HashMap<String, (egui::TextureHandle, u64)>,
    missing: Vec<Item>,
    frame: u64,
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Thumbs {
        let (ask, asked) = channel::<Vec<Item>>();
        let (tx, made) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let dir = store::thumb_dir();
            let mut todo: Vec<Item> = vec![];
            loop {
                if todo.is_empty() {
                    let Ok(list) = asked.recv() else { return };
                    todo = list;
                }
                todo.extend(asked.try_iter().flatten());
                let Some(it) = todo.pop() else { continue };
                let img = std::panic::catch_unwind(|| media::thumb(&it, &dir, 256)).ok().flatten();
                if tx.send((key(&it), img.map(color_image))).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Thumbs { ask, made, asked: HashSet::new(), tex: HashMap::new(), missing: vec![], frame: 0 }
    }

    pub fn get(&mut self, it: &Item) -> Option<egui::TextureHandle> {
        let k = key(it);
        if let Some((t, seen)) = self.tex.get_mut(&k) {
            *seen = self.frame;
            return Some(t.clone());
        }
        if self.asked.insert(k) {
            self.missing.push(it.clone());
        }
        None
    }

    /// Once per frame, after everything was drawn.
    pub fn end_frame(&mut self, ctx: &egui::Context) {
        if !self.missing.is_empty() {
            // the middle of the row is asked for first, and the last one is read first
            self.missing.reverse();
            let _ = self.ask.send(std::mem::take(&mut self.missing));
        }
        for (k, img) in self.made.try_iter().take(12) {
            if let Some(img) = img {
                let t = ctx.load_texture("thumb", img, egui::TextureOptions::LINEAR);
                self.tex.insert(k, (t, self.frame));
            }
        }
        if self.tex.len() > KEEP {
            let (now, asked) = (self.frame, &mut self.asked);
            self.tex.retain(|k, (_, seen)| {
                let keep = *seen + 1 >= now;
                if !keep {
                    asked.remove(k);
                }
                keep
            });
        }
        self.frame += 1;
    }
}

/// Line icons, drawn once at the size of the screen's pixels.
#[derive(Default)]
pub(super) struct Icons {
    scale: f32,
    tex: HashMap<&'static str, egui::TextureHandle>,
}

const ICON: f32 = 18.0;

impl Icons {
    pub fn draw(&mut self, ui: &egui::Ui, name: &'static str, at: Pos2, color: Color32) {
        let d = match name {
            "left" => "M15 5l-7 7 7 7",
            "right" => "M9 5l7 7-7 7",
            "minus" => "M5 12h14",
            "plus" => "M12 5v14M5 12h14",
            "turn left" => "M4 4v5h5M4.3 9A8.5 8.5 0 1 1 3.6 13",
            "turn right" => "M20 4v5h-5M19.7 9A8.5 8.5 0 1 0 20.4 13",
            "mirror" => "M12 3v18M9 7L3 17h6zM15 7l6 10h-6z",
            "upside" => "M3 12h18M7 9L17 3v6zM7 15l10 6v-6z",
            "play" => "M7 4l13 8-13 8z",
            "pause" => "M8 5v14M16 5v14",
            "info" => "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 11v5M12 7.7v.1",
            "strip" => "M3 4h18v9H3zM3 18h4M10 18h4M17 18h4",
            "trash" => "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
            "full" => "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
            "window" => "M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5",
            _ => "M6 6l12 12M18 6L6 18",
        };
        let scale = ui.ctx().pixels_per_point();
        if self.scale != scale {
            *self = Icons { scale, tex: HashMap::new() };
        }
        let t = self.tex.entry(name).or_insert_with(|| {
            let img = media::icon(d, (ICON * scale).round()).map_or_else(|| egui::ColorImage::filled([1, 1], Color32::TRANSPARENT), color_image);
            ui.ctx().load_texture(name, img, egui::TextureOptions::LINEAR)
        });
        // on whole pixels, or the lines blur
        let min = ((at - egui::Vec2::splat(ICON / 2.0)).to_vec2() * scale).round() / scale;
        ui.painter().image(t.id(), Rect::from_min_size(min.to_pos2(), t.resolution_vec2() / scale), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
    }
}
