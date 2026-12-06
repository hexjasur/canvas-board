//! Console test: `scan_test <folder> [thumb-count]`
//! Prints how many items were found, how long the scan took, and optionally
//! makes thumbnails for the first N images to time that step too.
use std::path::Path;
use std::time::Instant;

use canvas_board_lib::media;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = args.get(1).expect("usage: scan_test <folder> [thumb-count]");
    let thumbs: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);

    let t = Instant::now();
    let out = media::scan(Path::new(root), media::DESKTOP_IGNORE);
    let items = out.items;
    println!("unreadable entries: {}, truncated: {}", out.unreadable, out.truncated);
    let images = items.iter().filter(|i| i.kind == "image").count();
    println!("scanned {} items ({} images, {} videos) in {:?}", items.len(), images, items.len() - images, t.elapsed());
    for it in items.iter().take(5) {
        println!("  {}  {}x{}  {} bytes", it.id, it.w, it.h, it.size);
    }

    if thumbs > 0 {
        let cache = std::env::temp_dir().join("canvas-board-test-cache");
        let t = Instant::now();
        let mut ok = 0;
        for it in items.iter().filter(|i| i.kind == "image").take(thumbs) {
            if media::thumb(&Path::new(root).join(&it.id), &cache, 320).is_some() {
                ok += 1;
            }
        }
        println!("made {ok}/{thumbs} thumbnails in {:?} -> {}", t.elapsed(), cache.display());
    }
}
