# Canvas Board 2

The board drawn directly on the GPU (Rust, wgpu, egui), with no webview and no Node.
Version 1, the Tauri app, lives in `src-tauri/` and is not changed by this one.

![Folders laid out as clusters](../docs/native-board.webp)

![The viewer with its row of thumbnails](../docs/native-viewer.webp)

## What it can do

- **Boards.** Folders, Flow (newest first), Timeline (a cluster per month, by the date a photo was taken) and Colors (by hue). Tabs hold hand-picked tiles. Sphere, Helix, Wall and Cloud show any of them in 3D.
- **Undo.** `Ctrl+Z` / `Ctrl+Y` for everything: moved tiles, tabs, hidden folders, renamed and moved files, files sent to the trash. `R` puts moved tiles back in place, the selected ones or all of them.
- **Videos** play inside the window with sound, seeking and speed control. Tiles show a frame and the length. Windows' own codecs do the work, so nothing extra is installed.
- **Viewer.** Double-click a tile. Arrows, a row of thumbnails, swiping or the side buttons of the mouse step through the board; the next picture is read ahead. Wheel and double-click zoom, `R` turns, `H` and `V` mirror (the file stays as it is), `I` shows size, camera and exposure. GIF, WebP and PNG animations play.
- **Files.** Rename (`F2`), move by dragging tiles onto a folder in the sidebar, copy to another folder, copy a picture to the clipboard, move to trash. Nothing is ever overwritten.
- **Find similar** pictures to any tile, and **Find copies**: the same picture saved more than once, also at another size or quality.
- **Slideshow** (`P`) from 2 to 20 seconds a picture, and full screen (`F11`).
- **Live folder.** New, changed and deleted files show up on their own.
- **Tray** (Windows). Closing the window keeps the app in the tray; quit from its menu or with `Ctrl+Q`. Starting the app again brings the running copy to the front.

Right-click a tile or the background for all of this. `?` lists the shortcuts, on the board and in the viewer.

## Download (Windows)

Each [release](https://github.com/hexjasur/canvas-board/releases/tag/v2.0.0) has two files:

| File | |
|---|---|
| `…-setup.exe` | installs for the current user without administrator rights; adds Start menu and desktop shortcuts, "Open in Canvas Board" for folders in Explorer, and an uninstaller |
| `…-portable.zip` | unpack and run |

Neither is code-signed, so SmartScreen may ask the first time: *More info → Run anyway*.
Tabs and positions are kept in `%APPDATA%\canvas-board-native` either way.

## Formats

JPEG, PNG, WebP, GIF, BMP, TIFF, ICO and SVG are read by the app itself.
HEIC and AVIF work on Windows when Windows has the extension for them.
Videos play when Windows has the codec: MP4 and MOV with H.264 always, HEVC, VP9 and AV1 when their extensions are installed.
The N editions of Windows come without the media components; install Microsoft's Media Feature Pack there first.
For anything else the viewer offers to open the file in another program.

## Building

```bash
cargo run --release -- /path/to/photos          # add --stats (or press F3) for timings
cargo test
cargo build --release --target x86_64-pc-windows-gnu   # Windows .exe from Linux, needs mingw-w64
```

Linux and macOS builds have no tray icon and open videos in another program; previews of videos there need `ffmpeg` on the `PATH`.

[`native.yml`](../.github/workflows/native.yml) tests on Windows, including real playback, then installs the setup, checks the tray and uninstalls.
To release, raise `version` in `Cargo.toml` and push a tag `v<version>`; the workflow publishes both files with the text of `RELEASE_NOTES.md`.
The release is never marked as *latest*, because v1 looks for its own updates there and shows an error at every start when it finds none.

| File | What it does |
|---|---|
| `media.rs` | folder scan, dates and rotation from EXIF, disk-cached thumbnails |
| `video.rs` | video headers, preview frames, playback through Media Foundation |
| `similar.rs` | picture fingerprints: similar, copies, colour order |
| `loader.rs` | worker threads; what is on screen goes first |
| `layout.rs` | board layouts and 3D shapes |
| `view.rs` | 2D and 3D cameras over one projection |
| `gpu.rs`, `tiles.wgsl` | texture pools and the single draw call |
| `store.rs` | saved tabs, positions, cameras (same JSON as the web app) |
| `files.rs`, `tray.rs`, `window.rs` | changes on disk; tray icon and single instance; where the window opens |
| `app.rs`, `app/` | window and input; menus and undo in `actions.rs`, viewer in `viewer.rs` and `pictures.rs` |
| `installer.nsi` | the Windows setup |

Tabs made in v1 are picked up the first time a folder is opened; after that the two keep separate files.

Not here yet: auto-update, demo mode.
