//! Folder scan and disk-cached thumbnails.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use fast_image_resize as fir;
use image::{DynamicImage, ImageDecoder, ImageReader};
use walkdir::WalkDir;

pub const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "tif", "tiff", "svg"];
pub const VIDEO_EXT: &[&str] = &["mp4", "webm", "mov", "m4v", "mkv", "ogv"];
const IGNORE: &[&str] = &["node_modules", ".git", "__pycache__", "canvas-board"];
pub const MAX_FILES: usize = 100_000;

/// Transparent images are flattened onto this, since JPEG thumbnails have no alpha.
pub const MATTE: [u8; 3] = [38, 38, 44];

#[derive(Clone, Debug)]
pub struct Item {
    /// posix path relative to the root; unique id
    pub id: String,
    pub name: String,
    /// posix dir relative to root ('' = root)
    pub folder: String,
    pub path: PathBuf,
    pub video: bool,
    /// size as displayed, i.e. after EXIF rotation (0 = unknown)
    pub w: u32,
    pub h: u32,
    pub mtime: u64,
    pub size: u64,
}

pub struct Scan {
    pub items: Vec<Item>,
    pub unreadable: usize,
    pub truncated: bool,
}

/// Lists every image and video under `root`. `found` is updated as files turn up.
pub fn scan(root: &Path, found: &AtomicUsize) -> Scan {
    let mut items = Vec::new();
    let mut unreadable = 0;
    let mut truncated = false;
    let walker = WalkDir::new(root).into_iter().filter_entry(|e| {
        if e.depth() == 0 || !e.file_type().is_dir() {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        !name.starts_with('.') && !IGNORE.iter().any(|d| d.eq_ignore_ascii_case(&name))
    });
    for entry in walker {
        let Ok(entry) = entry else {
            unreadable += 1;
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase) else { continue };
        let video = VIDEO_EXT.contains(&ext.as_str());
        if !video && !IMAGE_EXT.contains(&ext.as_str()) {
            continue;
        }
        if items.len() >= MAX_FILES {
            truncated = true;
            break;
        }
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let id = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let Ok(meta) = entry.metadata() else {
            unreadable += 1;
            continue;
        };
        let (folder, name) = id.rsplit_once('/').unwrap_or(("", &id));
        items.push(Item {
            name: name.to_string(),
            folder: folder.to_string(),
            path: path.to_path_buf(),
            video,
            w: if video { 1280 } else { 0 },
            h: if video { 720 } else { 0 },
            mtime: meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64),
            size: meta.len(),
            id,
        });
        found.store(items.len(), Ordering::Relaxed);
    }

    // sizes come from file headers; reading them is mostly waiting on the disk, so do it in parallel
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).max(4);
    let chunk = items.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for part in items.chunks_mut(chunk) {
            s.spawn(move || {
                for it in part.iter_mut().filter(|i| !i.video) {
                    (it.w, it.h) = display_size(&it.path);
                }
            });
        }
    });
    items.sort_by_cached_key(|i| natural_key(&i.id));
    Scan { items, unreadable, truncated }
}

/// Pixel size from the header, with width and height swapped for photos stored sideways.
fn display_size(path: &Path) -> (u32, u32) {
    let mut head = Vec::with_capacity(64 * 1024);
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(64 * 1024).read_to_end(&mut head);
    }
    let size = imagesize::blob_size(&head).or_else(|_| imagesize::size(path));
    let (w, h) = size.map_or((0, 0), |s| (s.width as u32, s.height as u32));
    if exif_orientation(&head) >= 5 { (h, w) } else { (w, h) }
}

/// EXIF orientation (1..=8) of a JPEG, given the start of the file. 1 when absent.
fn exif_orientation(b: &[u8]) -> u16 {
    fn find(b: &[u8]) -> Option<u16> {
        if b.get(..2)? != [0xff, 0xd8] {
            return None;
        }
        let mut i = 2;
        loop {
            let m = b.get(i..i + 4)?;
            if m[0] != 0xff || m[1] == 0xda {
                return None;
            }
            let len = u16::from_be_bytes([m[2], m[3]]) as usize;
            let seg = b.get(i + 4..(i + 2 + len).min(b.len()))?;
            if m[1] == 0xe1 && seg.starts_with(b"Exif\0\0") {
                let t = &seg[6..];
                let le = t.get(..2)? == b"II";
                let u16_at = |o: usize| t.get(o..o + 2).map(|x| if le { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
                let u32_at = |o: usize| {
                    t.get(o..o + 4).map(|x| {
                        let a = [x[0], x[1], x[2], x[3]];
                        if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) }
                    })
                };
                let ifd = u32_at(4)? as usize;
                for k in 0..u16_at(ifd)? as usize {
                    let e = ifd + 2 + k * 12;
                    if u16_at(e)? == 0x0112 {
                        return u16_at(e + 8).filter(|v| (1..=8).contains(v));
                    }
                }
                return None;
            }
            i += 2 + len;
        }
    }
    find(b).unwrap_or(1)
}

/// Sort key that compares digit runs numerically ("img2" < "img10").
pub fn natural_key(s: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for ch in s.chars().flat_map(char::to_lowercase) {
        let d = ch.is_ascii_digit();
        if out.is_empty() || d != digits {
            out.push((0, String::new()));
        }
        digits = d;
        let last = out.last_mut().unwrap();
        if let Some(v) = ch.to_digit(10) {
            last.0 = last.0.saturating_mul(10).saturating_add(v as u64);
        } else {
            last.1.push(ch);
        }
    }
    out
}

/// FNV-1a: unlike the std hasher, guaranteed to give the same file names in every build.
pub fn stable_hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Decodes a file upright (EXIF applied), without any limit on size.
pub fn decode(path: &Path) -> Option<DynamicImage> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    reader.no_limits();
    let mut dec = reader.into_decoder().ok()?;
    let orientation = dec.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(orientation);
    Some(img)
}

/// Shrinks so the longest side is at most `max`; never enlarges.
pub fn shrink(img: &DynamicImage, max: u32) -> Option<DynamicImage> {
    let (w, h) = (img.width(), img.height());
    let k = (max as f32 / w.max(h) as f32).min(1.0);
    let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let alpha = img.color().has_alpha();
    let converted;
    // the common 8-bit case is resized straight from the decoder's buffer
    let (src, kind): (&[u8], _) = match img {
        DynamicImage::ImageRgb8(i) => (i.as_raw(), fir::PixelType::U8x3),
        DynamicImage::ImageRgba8(i) => (i.as_raw(), fir::PixelType::U8x4),
        _ if alpha => {
            converted = img.to_rgba8().into_raw();
            (&converted, fir::PixelType::U8x4)
        }
        _ => {
            converted = img.to_rgb8().into_raw();
            (&converted, fir::PixelType::U8x3)
        }
    };
    let src = fir::images::ImageRef::new(w, h, src, kind).ok()?;
    let mut dst = fir::images::Image::new(tw, th, kind);
    let opts = fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
    fir::Resizer::new().resize(&src, &mut dst, &opts).ok()?;
    let out = dst.into_vec();
    if alpha {
        image::RgbaImage::from_raw(tw, th, out).map(DynamicImage::ImageRgba8)
    } else {
        image::RgbImage::from_raw(tw, th, out).map(DynamicImage::ImageRgb8)
    }
}

fn flatten(img: DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.into_rgb8();
    }
    let src = img.into_rgba8();
    image::RgbImage::from_fn(src.width(), src.height(), |x, y| {
        let [r, g, b, a] = src.get_pixel(x, y).0;
        let mix = |c: u8, m: u8| ((c as u32 * a as u32 + m as u32 * (255 - a as u32)) / 255) as u8;
        image::Rgb([mix(r, MATTE[0]), mix(g, MATTE[1]), mix(b, MATTE[2])])
    })
}

/// The thumbnail with longest side `max`, from the disk cache or made now.
pub fn thumb(item: &Item, cache: &Path, max: u32) -> Option<DynamicImage> {
    let key = stable_hash(&format!("{}|{}|{}|{max}", item.path.display(), item.mtime, item.size));
    let file = cache.join(format!("{key:016x}.jpg"));
    if let Ok(img) = image::open(&file) {
        return Some(img);
    }
    let small = flatten(shrink(&decode(&item.path)?, max)?);
    // write under a temporary name so a crash never leaves half a thumbnail behind
    let tmp = file.with_extension(format!("{}.part", std::process::id()));
    let mut buf = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85);
    if small.write_with_encoder(enc).is_ok() && fs::write(&tmp, buf).is_ok() {
        let _ = fs::rename(&tmp, &file);
    }
    Some(DynamicImage::ImageRgb8(small))
}

pub fn to_rgba(img: &DynamicImage) -> Rgba {
    Rgba { w: img.width(), h: img.height(), px: img.to_rgba8().into_raw() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cbn-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A 40x20 JPEG (left half blue, right half red) tagged "rotate 90 clockwise to display".
    fn sideways(path: &Path) {
        let img = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb(if x < 20 { [0, 0, 255] } else { [255, 0, 0] }));
        let mut jpg = Vec::new();
        img.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95)).unwrap();
        let tiff = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut out = vec![0xff, 0xd8, 0xff, 0xe1];
        out.extend(((2 + 6 + tiff.len()) as u16).to_be_bytes());
        out.extend(b"Exif\0\0");
        out.extend(tiff);
        out.extend(&jpg[2..]);
        fs::write(path, out).unwrap();
    }

    #[test]
    fn sideways_photo_is_shown_upright() {
        let d = dir("exif");
        sideways(&d.join("a.jpg"));
        let s = scan(&d, &AtomicUsize::new(0));
        assert_eq!((s.items[0].w, s.items[0].h), (20, 40));
        let t = thumb(&s.items[0], &d, 256).unwrap().to_rgb8();
        assert_eq!(t.dimensions(), (20, 40));
        let (top, bottom) = (t.get_pixel(10, 4).0, t.get_pixel(10, 36).0);
        assert!(top[2] > 200 && top[0] < 60, "{top:?}");
        assert!(bottom[0] > 200 && bottom[2] < 60, "{bottom:?}");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn transparent_png_gets_the_matte_not_black() {
        let d = dir("alpha");
        image::RgbaImage::new(300, 300).save(d.join("a.png")).unwrap();
        let s = scan(&d, &AtomicUsize::new(0));
        let t = thumb(&s.items[0], &d, 256).unwrap().to_rgb8();
        let p = t.get_pixel(5, 5).0;
        assert!(p.iter().zip(MATTE).all(|(a, b)| a.abs_diff(b) <= 2), "{p:?}");
        fs::remove_dir_all(d).unwrap();
    }

    /// CBN_PHOTOS=/some/folder cargo test --release -- --ignored --nocapture thumb_speed
    #[test]
    #[ignore]
    fn thumb_speed() {
        let s = scan(Path::new(&std::env::var("CBN_PHOTOS").unwrap()), &AtomicUsize::new(0));
        let (d, next, t) = (dir("speed"), AtomicUsize::new(0), std::time::Instant::now());
        std::thread::scope(|sc| {
            for _ in 0..std::thread::available_parallelism().unwrap().get() {
                sc.spawn(|| while let Some(i) = s.items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    thumb(i, &d, 256);
                });
            }
        });
        println!("{} thumbnails in {:?}", s.items.len(), t.elapsed());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn scan_skips_junk_and_sorts_naturally() {
        let d = dir("scan");
        fs::create_dir_all(d.join("node_modules")).unwrap();
        for f in ["img10.png", "img2.png", "note.txt", "node_modules/x.png"] {
            fs::write(d.join(f), b"").unwrap();
        }
        let ids: Vec<_> = scan(&d, &AtomicUsize::new(0)).items.into_iter().map(|i| i.id).collect();
        assert_eq!(ids, ["img2.png", "img10.png"]);
        fs::remove_dir_all(d).unwrap();
    }
}
