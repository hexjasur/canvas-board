//! Videos: size and length from the file header, a poster frame, and playback.
//! On Windows the system decoder (Media Foundation) does the work, so nothing extra
//! has to be installed. Elsewhere posters come from `ffmpeg` when it is on the PATH.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use eframe::egui::ColorImage;
use image::DynamicImage;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Info {
    /// size as displayed, i.e. after rotation
    pub w: u32,
    pub h: u32,
    pub secs: f32,
}

/// Reads MP4/MOV and MKV/WebM headers. None when the format is another one or damaged.
pub fn probe(path: &Path) -> Option<Info> {
    let mut f = File::open(path).ok()?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    let info = if head[..4] == [0x1a, 0x45, 0xdf, 0xa3] {
        f.seek(SeekFrom::Start(0)).ok()?;
        let mut b = Vec::new();
        f.take(1 << 20).read_to_end(&mut b).ok()?;
        let mut m = Mkv { info: Info::default(), scale: 1e6, ticks: 0.0 };
        m.walk(&b);
        Info { secs: (m.ticks * m.scale / 1e9) as f32, ..m.info }
    } else {
        mp4(&mut f)?
    };
    (info.w > 0 && info.h > 0).then_some(info)
}

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at + n)?.iter().fold(0, |v, &x| v << 8 | x as u64))
}

fn mp4(f: &mut File) -> Option<Info> {
    let end = f.metadata().ok()?.len();
    let mut at = 0;
    while at + 8 <= end {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 16];
        let got = f.read(&mut h).ok()?;
        let (len, skip) = match be(&h, 0, 4)? {
            0 => (end - at, 8),
            1 if got == 16 => (be(&h, 8, 8)?, 16),
            n => (n, 8),
        };
        if len < skip {
            return None;
        }
        if &h[4..8] == b"moov" {
            f.seek(SeekFrom::Start(at + skip)).ok()?;
            let mut moov = Vec::new();
            f.take((len - skip).min(64 << 20)).read_to_end(&mut moov).ok()?;
            return Some(moov_info(&moov));
        }
        at = at.checked_add(len)?;
    }
    None
}

fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let len = be(b, at, 4)? as usize;
        let body = b.get(at + 8..at.checked_add(len)?)?;
        let kind = &b[at + 4..at + 8];
        at += len;
        Some((kind, body))
    })
}

fn moov_info(moov: &[u8]) -> Info {
    let mut info = Info::default();
    for (kind, b) in boxes(moov) {
        let long = b.first() == Some(&1);
        if kind == b"mvhd" {
            let (scale, ticks) = if long { (be(b, 20, 4), be(b, 24, 8)) } else { (be(b, 12, 4), be(b, 16, 4)) };
            if let (Some(s @ 1..), Some(t)) = (scale, ticks) {
                info.secs = (t as f64 / s as f64) as f32;
            }
        } else if kind == b"trak" && info.w == 0 {
            let Some((_, t)) = boxes(b).find(|x| x.0 == b"tkhd") else { continue };
            let m = if t.first() == Some(&1) { 52 } else { 40 };
            let int = |o: usize| be(t, m + o, 4).unwrap_or(0);
            let (w, h) = ((int(36) >> 16) as u32, (int(40) >> 16) as u32);
            // a quarter turn has zeros on the diagonal of its matrix
            (info.w, info.h) = if int(0) == 0 && int(16) == 0 && int(4) != 0 { (h, w) } else { (w, h) };
        }
    }
    info
}

struct Mkv {
    info: Info,
    scale: f64,
    ticks: f64,
}

impl Mkv {
    fn walk(&mut self, b: &[u8]) {
        let mut at = 0;
        while let Some(&first) = b.get(at) {
            let id_len = first.leading_zeros() as usize + 1;
            let Some(id) = be(b, at, id_len.min(8)) else { return };
            at += id_len;
            let Some(&s) = b.get(at) else { return };
            let n = s.leading_zeros() as usize + 1;
            if n > 8 {
                return;
            }
            let Some(raw) = be(b, at, n) else { return };
            let ones = (1u64 << (7 * n)) - 1;
            at += n;
            // all ones means "until the end"; clipped because only the head of the file is here
            let size = if raw & ones == ones { usize::MAX } else { (raw & ones) as usize };
            let to = at.saturating_add(size).min(b.len());
            let body = &b[at..to];
            let uint = || be(body, 0, body.len().min(8)).unwrap_or(0);
            match id {
                // Segment, Info, Tracks, TrackEntry, Video
                0x1853_8067 | 0x1549_a966 | 0x1654_ae6b | 0xae | 0xe0 => self.walk(body),
                0x2a_d7b1 => self.scale = uint() as f64,
                0x4489 => self.ticks = if body.len() == 4 { f32::from_bits(uint() as u32) as f64 } else { f64::from_bits(uint()) },
                0xb0 if self.info.w == 0 => self.info.w = uint() as u32,
                0xba if self.info.h == 0 => self.info.h = uint() as u32,
                // first Cluster: the pictures start here
                0x1f43_b675 => return,
                _ => {}
            }
            at = to;
        }
    }
}

/// A frame from near the start, upright.
pub fn poster(path: &Path) -> Option<DynamicImage> {
    #[cfg(windows)]
    return win::poster(path).inspect_err(|e| eprintln!("poster of {}: {e}", path.display())).ok();
    #[cfg(not(windows))]
    ["0.5", "0"].iter().find_map(|at| {
        let out = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-ss", at, "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        image::load_from_memory(&out.stdout).ok()
    })
}

/// The picture Windows Explorer would show. Covers formats this app cannot decode itself
/// (HEIC, AVIF, SVG...) when the system has something installed that can.
pub fn system_thumb(_path: &Path, _max: u32) -> Option<DynamicImage> {
    #[cfg(windows)]
    return win::system_thumb(_path, _max).ok().flatten();
    #[cfg(not(windows))]
    None
}

/* -------------------------------------------------------------- playback */

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Play(bool),
    Seek(f64),
    Volume(f64),
    Speed(f64),
}

#[derive(Default)]
pub struct Status {
    /// newest frame, until the window picks it up
    pub frame: Option<ColorImage>,
    pub time: f64,
    pub length: f64,
    pub playing: bool,
    pub error: Option<String>,
}

/// Plays one file on its own thread; dropping it stops the sound at once.
pub struct Player {
    cmd: Sender<Cmd>,
    pub status: Arc<Mutex<Status>>,
}

impl Player {
    /// True when videos can play inside the window on this system.
    pub const HERE: bool = cfg!(windows);

    pub fn open(path: &Path, volume: f64, wake: impl Fn() + Send + 'static) -> Player {
        let (cmd, _rx) = channel();
        let status = Arc::new(Mutex::new(Status { playing: true, ..Default::default() }));
        #[cfg(windows)]
        {
            let (path, status) = (path.to_path_buf(), status.clone());
            std::thread::spawn(move || {
                if let Err(e) = win::play(&path, volume, &_rx, &status, &wake) {
                    status.lock().unwrap().error = Some(e.message());
                    wake();
                }
            });
        }
        #[cfg(not(windows))]
        {
            let _ = (path, volume);
            status.lock().unwrap().error = Some("Playback inside the window needs Windows".into());
            wake();
        }
        Player { cmd, status }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.cmd.send(c);
    }
}

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::Once;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use eframe::egui::{Color32, ColorImage};
    use image::{DynamicImage, RgbImage};
    use windows::Win32::Foundation::{E_FAIL, RECT, SIZE};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
    use windows::core::{BSTR, Error, GUID, Interface, PCWSTR, Result, implement};

    use super::{Cmd, Status};

    const BGRA: u32 = 87; // DXGI_FORMAT_B8G8R8A8_UNORM

    /// Every thread that touches COM has to say so once.
    fn init() {
        static MF: Once = Once::new();
        thread_local!(static COM: () = unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); });
        COM.with(|_| ());
        MF.call_once(|| unsafe {
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        });
    }

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    fn stream(path: &Path) -> Result<IMFByteStream> {
        let w = wide(path);
        // by handle rather than by URL, so names with # or % just work
        unsafe { MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, PCWSTR(w.as_ptr())) }
    }

    fn attributes(n: u32) -> Result<IMFAttributes> {
        let mut a = None;
        unsafe { MFCreateAttributes(&mut a, n)? };
        a.ok_or_else(|| E_FAIL.into())
    }

    pub fn poster(path: &Path) -> Result<DynamicImage> {
        init();
        unsafe {
            let a = attributes(1)?;
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromByteStream(&stream(path)?, &a)?;
            let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(video, true)?;
            let native = reader.GetNativeMediaType(video, 0)?;
            let turn = native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            let want = MFCreateMediaType()?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(video, None, &want)?;
            let mut sample = None;
            // the very first frame is often black, but a short clip may have nothing at 0.5 s
            for at in [5_000_000i64, 0] {
                let _ = reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(at));
                for _ in 0..200 {
                    let mut flags = 0;
                    reader.ReadSample(video, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                    if sample.is_some() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        break;
                    }
                }
                if sample.is_some() {
                    break;
                }
            }
            let sample: IMFSample = sample.ok_or_else(|| Error::new(E_FAIL, "no frame"))?;
            let kind = reader.GetCurrentMediaType(video)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as usize, size as u32 as usize);
            let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w as i32 * 4, |s| s as i32);
            let row = stride.unsigned_abs() as usize;

            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut p, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut p, None, Some(&mut len))?;
            let data = std::slice::from_raw_parts(p, len as usize);
            let img = (data.len() >= row * h && row >= w * 4).then(|| {
                RgbImage::from_fn(w as u32, h as u32, |x, y| {
                    let y = if stride < 0 { h - 1 - y as usize } else { y as usize };
                    let i = y * row + x as usize * 4;
                    image::Rgb([data[i + 2], data[i + 1], data[i]])
                })
            });
            buffer.Unlock()?;
            let img = DynamicImage::ImageRgb8(img.ok_or_else(|| Error::new(E_FAIL, "odd frame layout"))?);
            // codecs store whole blocks, so 1080 rows arrive as 1088; the rest is padding
            let img = match aperture(&kind).or_else(|| aperture(&native)) {
                Some([x, y, cx, cy]) if cx > 0 && cy > 0 && x + cx <= w as u32 && y + cy <= h as u32 => img.crop_imm(x, y, cx, cy),
                _ => img,
            };
            // the value is how far the picture was turned counter-clockwise when stored
            Ok(match turn {
                90 => img.rotate90(),
                180 => img.rotate180(),
                270 => img.rotate270(),
                _ => img,
            })
        }
    }

    /// The part of a frame that is meant to be seen: x, y, width, height.
    fn aperture(kind: &IMFMediaType) -> Option<[u32; 4]> {
        // MFVideoArea: two offsets as (fraction, whole) pairs of 16 bits, then the size
        let mut b = [0u8; 16];
        unsafe { kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut b, None).ok()? };
        let short = |i| u16::from_le_bytes([b[i], b[i + 1]]) as u32;
        let long = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        Some([short(2), short(6), long(8), long(12)])
    }

    pub fn system_thumb(path: &Path, max: u32) -> Result<Option<DynamicImage>> {
        init();
        unsafe {
            let w = wide(path);
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
            let side = max as i32;
            let bitmap = item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY)?;
            let mut b = BITMAP::default();
            GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut b).cast()));
            let (w, h) = (b.bmWidth, b.bmHeight.abs());
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            let _ = DeleteObject(bitmap.into());
            if rows != h {
                return Ok(None);
            }
            // premultiplied BGRA over the same matte as everywhere else
            let img = RgbImage::from_fn(w as u32, h as u32, |x, y| {
                let i = (y as usize * w as usize + x as usize) * 4;
                let over = |c: u8, m: u8| (c as u32 + m as u32 * (255 - px[i + 3] as u32) / 255).min(255) as u8;
                let m = crate::media::MATTE;
                image::Rgb([over(px[i + 2], m[0]), over(px[i + 1], m[1]), over(px[i], m[2])])
            });
            Ok(Some(DynamicImage::ImageRgb8(img)))
        }
    }

    #[derive(Default)]
    struct Events {
        ready: AtomicBool,
        failed: AtomicU32,
        detail: AtomicU32,
    }

    #[implement(IMFMediaEngineNotify)]
    struct Listener(Arc<Events>);

    impl IMFMediaEngineNotify_Impl for Listener_Impl {
        fn EventNotify(&self, event: u32, p1: usize, p2: u32) -> Result<()> {
            match MF_MEDIA_ENGINE_EVENT(event as i32) {
                MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => self.0.ready.store(true, Relaxed),
                MF_MEDIA_ENGINE_EVENT_ERROR => {
                    self.0.detail.store(p2, Relaxed);
                    self.0.failed.store(p1.max(1) as u32, Relaxed);
                }
                _ => {}
            }
            Ok(())
        }
    }

    pub fn play(path: &Path, volume: f64, cmds: &Receiver<Cmd>, status: &Mutex<Status>, wake: &dyn Fn()) -> Result<()> {
        init();
        // a machine without a sound device can still show the picture
        match run(path, volume, cmds, status, wake, false) {
            Err(_) if status.lock().unwrap().time == 0.0 => run(path, volume, cmds, status, wake, true),
            r => r,
        }
    }

    fn run(path: &Path, volume: f64, cmds: &Receiver<Cmd>, status: &Mutex<Status>, wake: &dyn Fn(), mute: bool) -> Result<()> {
        unsafe {
            let events = Arc::new(Events::default());
            let listener: IMFMediaEngineNotify = Listener(events.clone()).into();
            let a = attributes(2)?;
            a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &listener)?;
            a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, BGRA)?;
            let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let flags = if mute { MF_MEDIA_ENGINE_FORCEMUTE.0 as u32 } else { 0 };
            let engine: IMFMediaEngineEx = factory.CreateInstance(flags, &a)?.cast()?;
            let r = drive(&engine, &events, path, volume, cmds, status, wake);
            let _ = engine.Shutdown();
            r
        }
    }

    fn drive(engine: &IMFMediaEngineEx, events: &Events, path: &Path, volume: f64, cmds: &Receiver<Cmd>, status: &Mutex<Status>, wake: &dyn Fn()) -> Result<()> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            engine.SetSourceFromByteStream(&stream(path)?, &BSTR::from(path.to_string_lossy().as_ref()))?;
            engine.SetLoop(true)?;
            engine.SetVolume(volume)?;
            engine.Play()?;
            let mut surface: Option<(IWICBitmap, i32, i32)> = None;
            let mut shown = i64::MIN;
            loop {
                let first = match cmds.recv_timeout(Duration::from_millis(5)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                };
                let mut seek = None;
                for c in first.into_iter().chain(cmds.try_iter()) {
                    match c {
                        Cmd::Play(true) => engine.Play()?,
                        Cmd::Play(false) => engine.Pause()?,
                        Cmd::Seek(t) => seek = Some(t), // only the last one while scrubbing
                        Cmd::Volume(v) => engine.SetVolume(v)?,
                        Cmd::Speed(v) => engine.SetPlaybackRate(v)?,
                    }
                }
                if let Some(t) = seek {
                    engine.SetCurrentTime(t)?;
                }
                let failed = events.failed.load(Relaxed);
                if failed != 0 {
                    let code = events.detail.load(Relaxed);
                    let what = match failed {
                        3 => "The video is damaged",
                        4 => "Windows has no codec for this video",
                        _ => "The video could not be played",
                    };
                    return Err(Error::new(E_FAIL, format!("{what} (0x{code:08x})")));
                }
                if !events.ready.load(Relaxed) {
                    continue;
                }
                if surface.is_none() {
                    let (mut w, mut h) = (0, 0);
                    engine.GetNativeVideoSize(Some(&mut w), Some(&mut h))?;
                    // no window shows more than this, and copying frames is what costs time
                    let k = (1920.0 / w.max(h).max(1) as f64).min(1.0);
                    let (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
                    let b = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad)?;
                    surface = Some((b, w as i32, h as i32));
                }
                let (bitmap, w, h) = surface.as_ref().unwrap();
                let mut frame = None;
                // the same time stamp again means there is nothing new yet
                if let Ok(t) = engine.OnVideoStreamTick()
                    && t != shown
                    && engine.TransferVideoFrame(bitmap, None, &RECT { left: 0, top: 0, right: *w, bottom: *h }, None).is_ok()
                {
                    shown = t;
                    frame = Some(read(bitmap, *w, *h)?);
                }
                let mut s = status.lock().unwrap();
                let playing = !engine.IsPaused().as_bool();
                let news = frame.is_some() || s.playing != playing;
                if frame.is_some() {
                    s.frame = frame;
                }
                s.time = engine.GetCurrentTime();
                s.length = Some(engine.GetDuration()).filter(|d| d.is_finite()).unwrap_or(0.0);
                s.playing = playing;
                drop(s);
                if news {
                    wake();
                }
            }
        }
    }

    unsafe fn read(bitmap: &IWICBitmap, w: i32, h: i32) -> Result<ColorImage> {
        unsafe {
            let lock = bitmap.Lock(&WICRect { X: 0, Y: 0, Width: w, Height: h }, WICBitmapLockRead.0 as u32)?;
            let stride = lock.GetStride()? as usize;
            let (mut len, mut p) = (0, std::ptr::null_mut());
            lock.GetDataPointer(&mut len, &mut p)?;
            let data = std::slice::from_raw_parts(p, len as usize);
            let mut px = Vec::with_capacity((w * h) as usize);
            for row in data.chunks(stride).take(h as usize) {
                px.extend(row[..w as usize * 4].chunks_exact(4).map(|c| Color32::from_rgb(c[2], c[1], c[0])));
            }
            Ok(ColorImage::new([w as usize, h as usize], px))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 40)
    }

    /// Colours a little inside the four corners: top left, top right, bottom left, bottom right.
    fn corners(w: usize, h: usize, at: impl Fn(usize, usize) -> [u8; 3]) -> [[u8; 3]; 4] {
        [at(4, 4), at(w - 5, 4), at(4, h - 2), at(w - 5, h - 2)]
    }

    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    const WHITE: [u8; 3] = [255, 255, 255];

    #[test]
    fn headers_give_size_and_length() {
        let a = probe(&clip("clip.mp4")).unwrap();
        assert_eq!((a.w, a.h), (320, 180));
        assert!((a.secs - 2.0).abs() < 0.1, "{a:?}");
        let b = probe(&clip("turned.mp4")).unwrap();
        assert_eq!((b.w, b.h), (180, 320));
        let c = probe(&clip("clip.webm")).unwrap();
        assert_eq!((c.w, c.h), (320, 180));
        assert!((c.secs - 2.0).abs() < 0.1, "{c:?}");
        assert_eq!(probe(&clip("../Cargo.toml")), None);
    }

    #[test]
    fn posters_are_upright() {
        for (name, size, want) in [("clip.mp4", (320, 180), [RED, GREEN, BLUE, WHITE]), ("turned.mp4", (180, 320), [GREEN, WHITE, RED, BLUE])] {
            let Some(p) = poster(&clip(name)) else {
                assert!(!cfg!(windows), "no poster for {name}");
                return; // no ffmpeg on this machine
            };
            let p = p.to_rgb8();
            assert_eq!(p.dimensions(), size, "{name}");
            let got = corners(size.0 as usize, size.1 as usize, |x, y| p.get_pixel(x as u32, y as u32).0);
            assert!(got.iter().zip(want).all(|(a, b)| near(*a, b)), "{name}: {got:?}");
        }
    }

    #[cfg(windows)]
    fn wait(p: &Player, what: &str, ok: impl Fn(&mut Status) -> bool) {
        for _ in 0..500 {
            if ok(&mut p.status.lock().unwrap()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let s = p.status.lock().unwrap();
        panic!("{what}: time {} length {} playing {} error {:?}", s.time, s.length, s.playing, s.error);
    }

    #[cfg(windows)]
    #[test]
    fn plays_seeks_and_pauses() {
        for (name, size, want) in [("clip.mp4", [320, 180], [RED, GREEN, BLUE, WHITE]), ("turned.mp4", [180, 320], [GREEN, WHITE, RED, BLUE])] {
            let p = Player::open(&clip(name), 0.0, || ());
            wait(&p, "first frame", |s| s.frame.is_some());
            {
                let s = p.status.lock().unwrap();
                let f = s.frame.as_ref().unwrap();
                assert_eq!(f.resolution(), size, "{name}");
                let got = corners(size[0], size[1], |x, y| {
                    let c = f.pixels()[y * size[0] + x];
                    [c.r(), c.g(), c.b()]
                });
                assert!(got.iter().zip(want).all(|(a, b)| near(*a, b)), "{name}: {got:?}");
                assert!((s.length - 2.0).abs() < 0.2);
            }
            wait(&p, "time moves", |s| s.time > 0.3);
            p.send(Cmd::Play(false));
            wait(&p, "pause", |s| !s.playing);
            p.status.lock().unwrap().frame = None;
            p.send(Cmd::Seek(1.5));
            wait(&p, "seek while paused", |s| (s.time - 1.5).abs() < 0.1 && s.frame.is_some());
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_broken_file_reports_an_error() {
        let p = Player::open(&clip("../Cargo.toml"), 0.0, || ());
        wait(&p, "error", |s| s.error.is_some());
    }
}
