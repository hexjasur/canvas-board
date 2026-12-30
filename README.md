<p align="center">
  <img src="assets/logo.svg" width="112" alt="Canvas Board logo">
</p>

<h1 align="center">Canvas Board</h1>

<p align="center">
  An infinite canvas for browsing every image and video in a folder.<br>
  Pan, zoom, drag things around, sort them into tabs, or fly through them in 3D.<br>
  A Windows app written in Rust and drawn directly on the GPU.
</p>

<p align="center">
  <a href="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml"><img src="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/hexjasur/canvas-board/releases/latest"><img src="https://img.shields.io/github/v/release/hexjasur/canvas-board?color=d2ff37&label=Windows" alt="Latest version"></a>
  <img src="https://img.shields.io/badge/Rust-wgpu%20%2B%20egui-b7410e?logo=rust&logoColor=white" alt="Rust, wgpu, egui">
</p>

<p align="center">
  <img src="docs/board.webp" alt="Folders laid out as clusters on the infinite canvas" width="880">
</p>

## Download

From the [latest release](https://github.com/hexjasur/canvas-board/releases/latest):

| File | |
|---|---|
| `…-setup.exe` | installs for the current user, no administrator rights needed; adds shortcuts and "Open in Canvas Board" for folders in Explorer, and updates itself |
| `…-portable.zip` | unpack and run |

The files are not code-signed, so SmartScreen may ask the first time: *More info → Run anyway*.

### Older version: Tauri edition

[**v1.2.0**](https://github.com/hexjasur/canvas-board/releases/tag/v1.2.0) is the last version built with Tauri. It is no longer developed, but stays available, also for macOS (Apple Silicon) and Linux. Its source is at the [`v1.2.0` tag](https://github.com/hexjasur/canvas-board/tree/v1.2.0).

It does not update itself to version 2 and reports an update error when it starts. Install version 2, then uninstall the old one from Windows settings. Version 2 takes over the tabs of a folder the first time you open it, but not the positions of tiles.

## Features

- **Boards.** Folders, Flow (newest first), Timeline (a cluster per month, by the date a photo was taken) and Colors (by hue). Tabs hold hand-picked tiles. Sphere, Helix, Wall and Cloud show any of them in 3D.
- **Undo.** `Ctrl+Z` / `Ctrl+Y` for everything: moved tiles, tabs, hidden folders, renamed and moved files, files sent to the trash. `R` puts moved tiles back in place, the selected ones or all of them.
- **Viewer.** Double-click a tile. Arrows, a row of thumbnails, swiping or the side buttons of the mouse step through the board. Zoom, turn and mirror (the file stays as it is), see size, camera and exposure. GIF, WebP and PNG animations play.
- **Videos** play inside the window with sound, seeking and speed control. Tiles show a frame and the length.
- **Files.** Rename, move by dragging tiles onto a folder in the sidebar, copy to another folder, copy a picture to the clipboard, move to trash. Nothing is ever overwritten.
- **Find similar** pictures to any tile, and **Find copies**: the same picture saved more than once, also at another size or quality.
- **Slideshow** from 2 to 20 seconds a picture, and full screen.
- **Live folder.** New, changed and deleted files show up on their own.
- **Tray.** Closing the window keeps the app ready in the tray; quit from its menu or with `Ctrl+Q`.
- **Updates.** Once a day the app asks GitHub whether there is a newer version and offers it. The setup is checked against its published checksum, and nothing is installed without your click. The portable copy opens the download page instead. The check can be turned off under *Tools*.

<table>
  <tr>
    <td width="50%"><img src="docs/viewer.webp" alt="The viewer with a row of thumbnails"><br><sub><b>Viewer</b> with thumbnails, zoom, turning and slideshow</sub></td>
    <td width="50%"><img src="docs/sphere.webp" alt="Pictures around the viewer on a sphere"><br><sub><b>Sphere</b>: stand inside your archive</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/menu.webp" alt="Right-click menu of a tile"><br><sub><b>Right-click</b> for everything that can be done with a tile</sub></td>
    <td width="50%"></td>
  </tr>
</table>

## Keyboard and mouse

| Input | Action |
|---|---|
| drag background · wheel | pan · zoom to the cursor |
| drag a tile | move it; onto a tab, **+** or a folder in the sidebar to put it there |
| `Shift` + click · `Shift` + drag | select several |
| double-click · `Enter` | open the viewer |
| `Ctrl+Z` · `Ctrl+Y` · `R` | undo · redo · reset positions |
| `3` | 2D ⇄ 3D |
| `/` | search |
| `F2` · `Del` | rename · remove from tab, or move to trash |
| `P` · `F11` | slideshow · full screen |
| `?` | all shortcuts, on the board and in the viewer |

## Formats

JPEG, PNG, WebP, GIF, BMP, TIFF, ICO and SVG are read by the app itself.
HEIC and AVIF work when Windows has the extension for them.
Videos play when Windows has the codec: MP4 and MOV with H.264 always, HEVC, VP9 and AV1 when their extensions are installed.
The N editions of Windows come without the media components; install Microsoft's Media Feature Pack there first.
For anything else the viewer offers to open the file in another program.

Tabs and positions are kept in `%APPDATA%\canvas-board-native`; nothing is added to your folders.

## Building

```bash
cargo run --release -- /path/to/photos    # add --stats (or press F3) for timings
cargo test
```

It also builds on Linux and macOS, without the tray icon and with videos opening in another program; previews of videos there need `ffmpeg` on the `PATH`.

| File in `src/` | What it does |
|---|---|
| `media.rs` | folder scan, dates and rotation from EXIF, disk-cached thumbnails |
| `video.rs` | video headers, preview frames, playback through Media Foundation |
| `similar.rs` | picture fingerprints: similar, copies, colour order |
| `loader.rs` | worker threads; what is on screen goes first |
| `layout.rs`, `view.rs` | board layouts and 3D shapes; 2D and 3D cameras over one projection |
| `gpu.rs`, `tiles.wgsl` | texture pools and the single draw call |
| `store.rs`, `files.rs` | saved tabs, positions and cameras; changes on disk |
| `tray.rs`, `window.rs` | tray icon and single instance; where the window opens |
| `update.rs` | looks for, checks and installs a newer version |
| `app.rs`, `app/` | window and input; menus and undo, viewer, updates |

`installer.nsi` is the Windows setup.

## Releasing

Raise `version` in `Cargo.toml`, update `RELEASE_NOTES.md`, and push the tag `v<version>`. [`ci.yml`](.github/workflows/ci.yml) tests on Windows, installs the result, lets it update itself, uninstalls it, and publishes the installer and the portable zip. Installed copies offer the new version within a day.
