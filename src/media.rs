//! Folder scan and disk-cached thumbnails.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use fast_image_resize as fir;
use image::{DynamicImage, ImageDecoder, ImageReader};
use walkdir::WalkDir;

pub const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "tif", "tiff", "svg", "heic", "heif"];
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
    /// length of a video in seconds, 0 = unknown
    pub secs: f32,
    /// size as displayed, i.e. after EXIF rotation (0 = unknown)
    pub w: u32,
    pub h: u32,
    pub mtime: u64,
    /// when a photo was taken (from EXIF), else when the file was changed; ms since 1970
    pub when: u64,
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
            secs: 0.0,
            w: 0,
            h: 0,
            when: 0,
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
                for it in part {
                    read_header(it);
                }
            });
        }
    });
    items.sort_by_cached_key(|i| natural_key(&i.id));
    Scan { items, unreadable, truncated }
}

/// Fills in size, length and date from the start of the file.
fn read_header(it: &mut Item) {
    it.when = it.mtime;
    if it.video {
        let v = crate::video::probe(&it.path).unwrap_or(crate::video::Info { w: 1280, h: 720, secs: 0.0 });
        (it.w, it.h, it.secs) = (v.w, v.h, v.secs);
        return;
    }
    if is_svg(&it.path) {
        if let Some(t) = svg(&it.path) {
            (it.w, it.h) = (t.size().width().ceil() as u32, t.size().height().ceil() as u32);
        }
        return;
    }
    let mut head = Vec::with_capacity(64 * 1024);
    if let Ok(f) = fs::File::open(&it.path) {
        let _ = f.take(64 * 1024).read_to_end(&mut head);
    }
    let size = imagesize::blob_size(&head).or_else(|_| imagesize::size(&it.path));
    (it.w, it.h) = size.map_or((0, 0), |s| (s.width as u32, s.height as u32));
    let exif = exif(&head).unwrap_or_default();
    if exif.orientation >= 5 {
        // stored sideways
        (it.w, it.h) = (it.h, it.w);
    }
    if let Some(t) = exif.taken {
        it.when = t;
    }
}

#[derive(Default, Debug)]
struct Exif {
    orientation: u32,
    taken: Option<u64>,
}

/// Orientation (1..=8) and date of a JPEG, given the start of the file.
fn exif(b: &[u8]) -> Option<Exif> {
    let t = Tiff::of_jpeg(b)?;
    let main = t.int(4, 4)? as usize;
    let taken = || date_ms(&t.text(t.int(t.tag(main, 0x8769)?, 4)? as usize, 0x9003)?);
    Some(Exif { orientation: t.tag(main, 0x0112).and_then(|e| t.int(e, 2)).unwrap_or(1), taken: taken() })
}

/// The block of tagged values that cameras put into a JPEG.
struct Tiff<'a> {
    b: &'a [u8],
    little: bool,
}

impl<'a> Tiff<'a> {
    fn of_jpeg(b: &'a [u8]) -> Option<Self> {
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
                let b = &seg[6..];
                return Some(Tiff { b, little: b.get(..2)? == b"II" });
            }
            i += 2 + len;
        }
    }

    fn int(&self, at: usize, n: usize) -> Option<u32> {
        let x = self.b.get(at..at.checked_add(n)?)?;
        let add = |v: u32, b: &u8| v << 8 | *b as u32;
        Some(if self.little { x.iter().rev().fold(0, add) } else { x.iter().fold(0, add) })
    }

    /// Where the value field of a tag is.
    fn tag(&self, ifd: usize, id: u32) -> Option<usize> {
        (0..self.int(ifd, 2)? as usize).map(|k| ifd + 2 + k * 12).find(|&e| self.int(e, 2) == Some(id)).map(|e| e + 8)
    }

    fn text(&self, ifd: usize, id: u32) -> Option<String> {
        let e = self.tag(ifd, id)?;
        let n = self.int(e - 4, 4)? as usize;
        let at = if n <= 4 { e } else { self.int(e, 4)? as usize };
        let s = String::from_utf8_lossy(self.b.get(at..at.checked_add(n)?)?).trim_matches(['\0', ' ']).to_string();
        (!s.is_empty()).then_some(s)
    }

    fn ratio(&self, ifd: usize, id: u32) -> Option<f32> {
        let at = self.int(self.tag(ifd, id)?, 4)? as usize;
        let (a, b) = (self.int(at, 4)?, self.int(at.checked_add(4)?, 4)?);
        (a > 0 && b > 0).then(|| a as f32 / b as f32)
    }
}

/// What the camera wrote about a photo, ready to be shown.
pub fn camera_facts(path: &Path) -> Vec<(&'static str, String)> {
    let mut head = Vec::new();
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(64 * 1024).read_to_end(&mut head);
    }
    facts(&head).unwrap_or_default()
}

fn facts(jpeg: &[u8]) -> Option<Vec<(&'static str, String)>> {
    let t = Tiff::of_jpeg(jpeg)?;
    let main = t.int(4, 4)? as usize;
    let mut out = vec![];
    let sub = t.tag(main, 0x8769).and_then(|e| t.int(e, 4)).map(|s| s as usize);
    if let Some(d) = sub.and_then(|s| t.text(s, 0x9003)) {
        // 2024:07:19 18:30:00
        out.push(("Taken", d.replacen(':', "-", 2)));
    }
    let (make, model) = (t.text(main, 0x010f), t.text(main, 0x0110));
    if let Some(model) = model {
        // many models already start with the maker's name
        let make = make.filter(|m| !model.to_lowercase().starts_with(&m.to_lowercase()));
        out.push(("Camera", make.map_or(model.clone(), |m| format!("{m} {model}"))));
    }
    if let Some(s) = sub {
        out.extend(t.text(s, 0xa434).map(|l| ("Lens", l)));
        let time = t.ratio(s, 0x829a).map(|x| if x < 0.4 { format!("1/{:.0} s", 1.0 / x) } else { format!("{} s", (x * 10.0).round() / 10.0) });
        let stop = t.ratio(s, 0x829d).map(|x| format!("f/{}", (x * 10.0).round() / 10.0));
        let iso = t.tag(s, 0x8827).and_then(|e| t.int(e, 2)).map(|x| format!("ISO {x}"));
        let line: Vec<_> = [time, stop, iso].into_iter().flatten().collect();
        if !line.is_empty() {
            out.push(("Exposure", line.join("  ")));
        }
        out.extend(t.ratio(s, 0x920a).map(|x| ("Focal length", format!("{} mm", (x * 10.0).round() / 10.0))));
    }
    Some(out)
}

/// "2024:07:19 18:30:00" to milliseconds since 1970.
fn date_ms(s: &str) -> Option<u64> {
    let n: Vec<i64> = s.split([':', ' ']).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, min, sec] = n[..] else { return None };
    if !(1971..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days since 1970, counting years from March so that leap days come last
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y / 400, y % 400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(((days * 24 + h) * 60 + min) * 60 + sec).ok().map(|s| s * 1000)
}

/// Year and month (1..=12) of a time in milliseconds since 1970.
pub fn year_month(ms: u64) -> (i64, u32) {
    let z = (ms / 86_400_000) as i64 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32)
}

pub fn is_svg(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn svg(path: &Path) -> Option<resvg::usvg::Tree> {
    parse_svg(&fs::read(path).ok()?)
}

fn parse_svg(data: &[u8]) -> Option<resvg::usvg::Tree> {
    use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree};
    static FONTS: std::sync::LazyLock<FontdbResolver> = std::sync::LazyLock::new(FontdbResolver::system);
    let resolvers = Resolvers { font: &*FONTS, ..Default::default() };
    Tree::from_data(data, &Options::default(), &resolvers).ok()
}

/// Draws a line icon from SVG path data on a 24x24 grid.
pub fn icon(d: &str, side: f32) -> Option<DynamicImage> {
    let line = r#"fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#;
    draw_tree(&parse_svg(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path {line} d="{d}"/></svg>"#).as_bytes())?, side)
}

/// The longest side of a drawn SVG.
pub const SVG_PX: f32 = 2048.0;

/// Draws an SVG so that its longest side is `side` pixels.
fn draw_tree(tree: &resvg::usvg::Tree, side: f32) -> Option<DynamicImage> {
    let size = tree.size();
    let k = side / size.width().max(size.height());
    let (w, h) = ((size.width() * k).ceil() as u32, (size.height() * k).ceil() as u32);
    let mut map = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    resvg::render(tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut map.as_mut());
    let px = map.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    });
    image::RgbaImage::from_raw(map.width(), map.height(), px.collect()).map(DynamicImage::ImageRgba8)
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
    if is_svg(path) {
        return draw_tree(&svg(path)?, SVG_PX);
    }
    decode_pixels(path).or_else(|| crate::video::system_thumb(path, 1600))
}

fn decode_pixels(path: &Path) -> Option<DynamicImage> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    reader.no_limits();
    let mut dec = reader.into_decoder().ok()?;
    let orientation = dec.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(orientation);
    Some(img)
}

/// Hands out the frames of a moving GIF, WebP or PNG over and over, until `show` says no.
/// Returns at once when the picture does not move.
pub fn animate(path: &Path, mut show: impl FnMut(image::RgbaImage, Duration) -> bool) -> Option<()> {
    use image::{AnimationDecoder, ImageFormat, codecs};
    let format = ImageReader::open(path).ok()?.with_guessed_format().ok()?.format()?;
    loop {
        let file = std::io::BufReader::new(fs::File::open(path).ok()?);
        let mut frames = match format {
            ImageFormat::Gif => codecs::gif::GifDecoder::new(file).ok()?.into_frames(),
            ImageFormat::WebP => codecs::webp::WebPDecoder::new(file).ok().filter(|d| d.has_animation())?.into_frames(),
            ImageFormat::Png => codecs::png::PngDecoder::new(file).ok().filter(|d| d.is_apng().unwrap_or(false))?.apng().ok()?.into_frames(),
            _ => return None,
        };
        let two = [frames.next()?.ok()?, frames.next()?.ok()?];
        for f in two.into_iter().chain(frames.map_while(Result::ok)) {
            let wait = Duration::from(f.delay());
            // like browsers: a delay of nearly nothing means "not set"
            let wait = if wait.as_millis() <= 10 { Duration::from_millis(100) } else { wait };
            if !show(f.into_buffer(), wait) {
                return Some(());
            }
        }
    }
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

pub fn flatten(img: DynamicImage) -> image::RgbImage {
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
    let full = if item.video { crate::video::poster(&item.path)? } else { decode(&item.path)? };
    let small = flatten(shrink(&full, max)?);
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
    fn camera_facts_are_read() {
        // little-endian TIFF: tags in two groups, long values after them
        let mut t = b"II*\0\x08\0\0\0".to_vec();
        let texts: [&[u8]; 3] = [b"Canon\0", b"Canon EOS R6\0", b"2024:07:19 18:30:00\0"];
        let (sub, data) = (8 + 2 + 3 * 12 + 4, 8 + 2 + 3 * 12 + 4 + 2 + 5 * 12 + 4);
        let mut rest: Vec<u8> = vec![];
        let mut far = |b: &[u8]| {
            rest.extend(b);
            (data + rest.len() - b.len()) as u32
        };
        let ratio = |a: u32, b: u32| [a.to_le_bytes(), b.to_le_bytes()].concat();
        let main = [(0x010f, 2, 6, far(texts[0])), (0x0110, 2, 13, far(texts[1])), (0x8769, 4, 1, sub as u32)];
        let more = [(0x829a, 5, 1, far(&ratio(1, 250))), (0x829d, 5, 1, far(&ratio(18, 10))), (0x8827, 3, 1, 400), (0x9003, 2, 20, far(texts[2])), (0x920a, 5, 1, far(&ratio(50, 1)))];
        for group in [&main[..], &more[..]] {
            t.extend((group.len() as u16).to_le_bytes());
            for &(id, kind, n, value) in group {
                t.extend([&(id as u16).to_le_bytes()[..], &(kind as u16).to_le_bytes(), &(n as u32).to_le_bytes(), &value.to_le_bytes()].concat());
            }
            t.extend([0; 4]);
        }
        t.extend(rest);
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe1];
        jpeg.extend((t.len() as u16 + 8).to_be_bytes());
        jpeg.extend(b"Exif\0\0");
        jpeg.extend(t);
        let want = [("Taken", "2024-07-19 18:30:00"), ("Camera", "Canon EOS R6"), ("Exposure", "1/250 s  f/1.8  ISO 400"), ("Focal length", "50 mm")];
        assert_eq!(facts(&jpeg).unwrap(), want.map(|(a, b)| (a, b.to_string())));
        assert_eq!(exif(&jpeg).unwrap().taken, date_ms("2024:07:19 18:30:00"));
        // cut short anywhere, it must not panic
        for n in 0..jpeg.len() {
            facts(&jpeg[..n]);
        }
    }

    #[test]
    fn moving_pictures_repeat_and_still_ones_do_not() {
        let d = dir("moving");
        let frame = |c: u8| image::Frame::from_parts(image::RgbaImage::from_pixel(8, 6, image::Rgba([c, 0, 0, 255])), 0, 0, image::Delay::from_numer_denom_ms(50, 1));
        let save = |name: &str, frames: Vec<image::Frame>| {
            let mut e = image::codecs::gif::GifEncoder::new(fs::File::create(d.join(name)).unwrap());
            e.encode_frames(frames).unwrap();
        };
        save("two.gif", vec![frame(10), frame(250)]);
        save("one.gif", vec![frame(10)]);
        let mut seen = vec![];
        animate(&d.join("two.gif"), |img, wait| {
            seen.push((img.get_pixel(3, 3)[0] > 128, wait.as_millis()));
            seen.len() < 5
        });
        assert_eq!(seen, [(false, 50), (true, 50), (false, 50), (true, 50), (false, 50)]);
        assert!(animate(&d.join("one.gif"), |_, _| panic!("a still picture")).is_none());
        fs::remove_dir_all(d).unwrap();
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
    fn dates_survive_the_round_trip() {
        for (text, want) in [("2024:02:29 23:59:59", (2024, 2)), ("1999:12:31 00:00:00", (1999, 12)), ("2026:03:01 10:00:00", (2026, 3)), ("2025:01:01 00:00:00", (2025, 1))] {
            assert_eq!(year_month(date_ms(text).unwrap()), want, "{text}");
        }
        assert_eq!(date_ms("1970:00:00 00:00:00"), None);
        assert_eq!(date_ms("2024:07:19 18:30:00"), Some(1_721_413_800_000));
    }

    #[test]
    fn svg_is_drawn() {
        let d = dir("svg");
        fs::write(d.join("a.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#f00"/></svg>"##).unwrap();
        let s = scan(&d, &AtomicUsize::new(0));
        assert_eq!((s.items[0].w, s.items[0].h), (40, 20));
        let t = thumb(&s.items[0], &d, 256).unwrap().to_rgb8();
        assert_eq!(t.dimensions(), (256, 128));
        assert!(t.get_pixel(100, 60).0[0] > 240);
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
