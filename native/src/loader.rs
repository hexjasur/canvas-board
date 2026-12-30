//! Background thumbnail workers. The app says what is on screen; workers serve that
//! first and fill in the rest of the folder when they have nothing better to do.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex};

use crate::media::{Item, Rgba, shrink, thumb, to_rgba};
use crate::similar::Sig;

/// Longest thumbnail side for each detail level.
pub const PX: [u32; 3] = [64, 256, 1024];

pub struct Done {
    pub generation: u64,
    pub item: usize,
    pub level: usize,
    /// None = the file could not be decoded
    pub image: Option<Rgba>,
    /// what the picture looks like, sent along with the smallest level
    pub sig: Option<Sig>,
}

#[derive(Default)]
struct Queue {
    generation: u64,
    items: Arc<Vec<Item>>,
    /// (item, level), most important last
    wanted: Vec<(usize, usize)>,
    rest: VecDeque<usize>,
    /// items whose smallest level is made or being made
    base: Vec<bool>,
    busy: HashSet<(usize, usize)>,
}

pub struct Loader {
    shared: Arc<(Mutex<Queue>, Condvar)>,
    pub done: Receiver<Done>,
}

impl Loader {
    pub fn new(cache: PathBuf, wake: impl Fn() + Send + Clone + 'static) -> Self {
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        // bounded: if the app falls behind, workers wait instead of piling up pixels
        let (tx, done) = sync_channel(256);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 12);
        for _ in 0..workers {
            let (shared, tx, cache, wake) = (shared.clone(), tx.clone(), cache.clone(), wake.clone());
            std::thread::spawn(move || work(&shared, &tx, &cache, &wake));
        }
        Loader { shared, done }
    }

    /// Switches to another set of files; results for the old set carry the old generation.
    /// `have` marks items whose smallest level is already on the GPU.
    pub fn reset(&self, generation: u64, items: Arc<Vec<Item>>, have: Vec<bool>) {
        let mut q = self.shared.0.lock().unwrap();
        *q = Queue {
            generation,
            rest: (0..items.len()).filter(|&i| !have[i]).collect(),
            base: have,
            items,
            ..Default::default()
        };
        self.shared.1.notify_all();
    }

    /// Replaces the list of thumbnails needed right now, most important last.
    pub fn want(&self, list: Vec<(usize, usize)>) {
        let mut q = self.shared.0.lock().unwrap();
        q.wanted = list;
        if !q.wanted.is_empty() {
            self.shared.1.notify_all();
        }
    }
}

fn next(q: &mut Queue) -> Option<(usize, usize)> {
    while let Some(job) = q.wanted.pop() {
        if !q.busy.contains(&job) {
            return Some(job);
        }
    }
    while let Some(i) = q.rest.pop_front() {
        if !q.base[i] {
            return Some((i, 0));
        }
    }
    None
}

fn work(shared: &(Mutex<Queue>, Condvar), tx: &SyncSender<Done>, cache: &std::path::Path, wake: &dyn Fn()) {
    loop {
        let (item, level, generation, items, need_base) = {
            let mut q = shared.0.lock().unwrap();
            let (item, level) = loop {
                match next(&mut q) {
                    Some(j) => break j,
                    None => q = shared.1.wait(q).unwrap(),
                }
            };
            q.busy.insert((item, level));
            let need_base = !std::mem::replace(&mut q.base[item], true);
            (item, level, q.generation, q.items.clone(), need_base)
        };
        // The smallest level is derived from the 256 px one, which is what the disk cache holds.
        // A malformed file must not take the worker down with it.
        let made = std::panic::catch_unwind(|| thumb(&items[item], cache, PX[level.max(1)])).ok().flatten();
        let send = |level, image, sig| tx.send(Done { generation, item, level, image, sig }).is_ok();
        let mut ok = true;
        if need_base || level == 0 {
            let tiny = made.as_ref().and_then(|m| shrink(m, PX[0]));
            ok &= send(0, tiny.as_ref().map(to_rgba), tiny.as_ref().map(Sig::of));
        }
        if level > 0 {
            ok &= send(level, made.as_ref().map(to_rgba), None);
        }
        if !ok {
            return; // the app is gone
        }
        wake();
        let mut q = shared.0.lock().unwrap();
        if q.generation == generation {
            q.busy.remove(&(item, level));
        }
    }
}
