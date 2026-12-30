<p align="center">
  <img src="assets/logo.svg" width="112" alt="canvas-board logo">
</p>

<h1 align="center">canvas-board</h1>

<p align="center">
  An infinite canvas for browsing every image and video in a project folder.<br>
  Pan, zoom, drag things around, sort them into tabs, or fly through them in 3D.<br>
  A Windows app written in Rust, and a web app you can host yourself.
</p>

<p align="center">
  <a href="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml"><img src="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/hexjasur/canvas-board/releases/tag/v2.0.0"><img src="https://img.shields.io/badge/Windows-v2.0.0-d2ff37" alt="Version 2.0.0 for Windows"></a>
  <img src="https://img.shields.io/badge/Rust-wgpu-b7410e?logo=rust&logoColor=white" alt="Rust, wgpu">
  <img src="https://img.shields.io/badge/Next.js-16-black?logo=nextdotjs" alt="Next.js 16">
  <img src="https://img.shields.io/badge/React-19-149eca?logo=react&logoColor=white" alt="React 19">
  <img src="https://img.shields.io/badge/TypeScript-5-3178c6?logo=typescript&logoColor=white" alt="TypeScript">
</p>

<p align="center">
  <img src="docs/overview.webp" alt="Folders laid out as clusters on the infinite canvas" width="880">
</p>

## Features

- **Infinite canvas.** Drag the background to pan (with inertia), wheel or pinch to zoom toward the cursor. Only tiles near the viewport are rendered and thumbnail size follows zoom, so thousands of files stay smooth.
- **Folders become clusters.** Every folder is laid out as its own labelled group. `G` switches to *Flow*, one big newest-first stream. A folder tree and a minimap help you jump around.
- **Move things.** Press and hold a tile and it lifts, then drag it anywhere. Edges auto-scroll, positions are saved. Shift-click or shift-drag selects several and moves them together.
- **Tabs.** Drop a tile on a tab to add it, drop it on **+** to start a new tab. Double-click a tab to rename it.
- **3D gallery.** Sphere, Helix, Wall and Cloud modes show the current tab or the whole board. Drag to look, wheel to fly, click to open.
- **Viewer.** Double-click or Enter opens the original file with arrow-key browsing. Videos preview on hover.
- **Search and filters.** Filter by name, folder, or images/videos. Hide folders from the sidebar.
- **Privacy blur.** `B` blurs all thumbnails; hovering a tile reveals it.
- **Demo mode.** With no media on disk it fills itself with generated gradient templates, so a fresh clone never looks empty.

<table>
  <tr>
    <td width="50%"><img src="docs/cluster.webp" alt="Zoomed into one folder cluster"><br><sub><b>Zoom into a folder</b> — thumbnails sharpen as you get closer.</sub></td>
    <td width="50%"><img src="docs/drag-to-tab.webp" alt="Dragging a tile onto the + tab"><br><sub><b>Drag onto a tab</b> — the tile lifts and the tab lights up.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/tabs.webp" alt="A tab holding the dropped tiles"><br><sub><b>Tabs</b> — each one has its own layout and camera.</sub></td>
    <td width="50%"><img src="docs/3d-sphere.webp" alt="3D sphere gallery"><br><sub><b>3D sphere</b> — stand inside your archive.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/3d-helix.webp" alt="3D helix gallery"><br><sub><b>Helix</b></sub></td>
    <td width="50%"><img src="docs/3d-cloud.webp" alt="3D cloud gallery"><br><sub><b>Cloud</b> — fly through with the wheel.</sub></td>
  </tr>
</table>


## Desktop app v2 (Windows)

Version 2 is written from scratch in Rust and draws the board directly on the GPU, with no browser inside. It has the same canvas, tabs and 3D gallery, and adds:

- **Full viewer**: arrows and swiping, a row of thumbnails, zoom, turning and mirroring, camera details, slideshow, moving GIFs.
- **Video playback** in the window, with sound, seeking and speed, through the codecs Windows already has.
- **Undo** (`Ctrl+Z`) for everything, including files that were renamed, moved or sent to the trash; `R` puts moved tiles back in place.
- **Timeline** and **Colors** boards, **Find similar** and **Find copies**.
- **Rename and move files** from the board; the folder is watched, so changes show up on their own.
- **Tray icon**: closing the window keeps the app ready in the tray.

**Download** from the [v2.0.0 release](https://github.com/hexjasur/canvas-board/releases/tag/v2.0.0):

| File | |
|---|---|
| [`canvas-board_2.0.0_x64-setup.exe`](https://github.com/hexjasur/canvas-board/releases/download/v2.0.0/canvas-board_2.0.0_x64-setup.exe) | installs for the current user, no administrator rights needed |
| [`canvas-board_2.0.0_x64-portable.zip`](https://github.com/hexjasur/canvas-board/releases/download/v2.0.0/canvas-board_2.0.0_x64-portable.zip) | unpack and run |

The files are not code-signed, so SmartScreen may ask the first time: *More info → Run anyway*.

<table>
  <tr>
    <td width="50%"><img src="docs/native-board.webp" alt="Version 2 showing folder clusters"><br><sub><b>The board</b></sub></td>
    <td width="50%"><img src="docs/native-viewer.webp" alt="The viewer with a row of thumbnails"><br><sub><b>The viewer</b> — thumbnails, zoom, turning, slideshow.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/native-menu.webp" alt="Right-click menu of a tile"><br><sub><b>Right-click</b> — everything that can be done with a tile.</sub></td>
    <td width="50%"></td>
  </tr>
</table>

The source is in [`native/`](native/README.md), with the full feature list, supported formats and build steps.

**Coming from v1?** Version 2 installs next to it and takes over the tabs of a folder the first time you open it there. Tile positions are not taken over. v1 does not update itself to v2; once you are happy with v2, uninstall v1 from Windows settings.

## Desktop app v1 (macOS, Linux, Windows)

Version 1 is built with [Tauri](https://tauri.app) around the web app below. It remains the version for macOS and Linux: [v1.2.0](https://github.com/hexjasur/canvas-board/releases/tag/v1.2.0) has a `.dmg` (Apple Silicon), a `.deb` and a Windows installer. It opens a folder from a picker or by dropping it onto the window, remembers recent folders, lives in the tray, and updates itself on Windows and macOS.

```bash
npm install
npm run desktop:dev     # Next dev server + the Tauri window
npm run desktop:build   # a local installer, the same way CI does it
```

It is a static build (`npm run build:desktop`) served by Tauri. It has no Node server; scanning, thumbnails and saved layouts run in Rust.

## Web app

### Quick start

```bash
npm install
npm run dev        # http://localhost:3000
```

The board scans `MEDIA_ROOT`. By default that is the **parent** of this folder, so you can drop `canvas-board/` straight into the project you want to browse. To point somewhere else:

```bash
# macOS / Linux
MEDIA_ROOT=/path/to/your/media npm run dev

# Windows (PowerShell)
$env:MEDIA_ROOT="D:\PhotosFolder"; npm run dev
```

The first time a file is shown, a thumbnail is generated into `.canvas-board/thumbs` (a few seconds for very large PNGs, instant afterwards). Press **↻** in the header after adding files.

### Production

```bash
npm run build
npm run start      # honours PORT
```

### Docker

```bash
docker build -t canvas-board .
docker run -p 3000:3000 -v "$PWD/media:/app/media" canvas-board
```

The image scans `/app/media`. Container filesystems are ephemeral, so mount a volume if you want tabs and positions (`.canvas-board/state.json`) to survive restarts. A health check is served at `/api/health`.

## Keyboard and mouse

In the web app and v1. Version 2 uses the same keys and adds more; press `?` there for the list.

| Input | Action |
|---|---|
| drag background · wheel / pinch | pan with inertia · zoom to cursor |
| drag a tile | move it, edges auto-scroll |
| drop a tile on a tab · on **+** | add to that tab · create a new tab |
| shift + click · shift + drag | multi-select · marquee |
| double-click · `Enter` | open the viewer (`←` `→` `Esc`) |
| `Space` + drag · middle button | pan even when starting on a tile |
| `F` · `0` · `+` `-` | fit all · 100% · zoom |
| `G` | layout: folders / flow |
| `3` | 2D ⇄ 3D |
| `B` | blur thumbnails |
| `/` | search |
| `Ctrl+A` · `Esc` · `Del` | select all · clear · remove from tab |
| `Alt+1…9` | switch tab |
| `?` | show all shortcuts |

## Configuration

Everything server-side lives in [`board.config.ts`](board.config.ts):

| Option | Meaning |
|---|---|
| `root` | folder to scan (`MEDIA_ROOT` env overrides) |
| `ignoreDirs` | directory names skipped everywhere (`node_modules`, `.git`, `cache`, `gui`, …) |
| `imageExt`, `videoExt` | file types that appear on the board |
| `maxFiles` | safety cap for the scan |

State (tabs, positions, camera, layout) is stored in `.canvas-board/state.json`, mirrored to `localStorage` as a fallback.

## Demo mode

If the media root contains no images, the board shows about 100 generated gradient templates (Aurora, Dusk, Neon, Ocean, Ember) and a `DEMO` pill in the header. Add real files under `MEDIA_ROOT` and press ↻; demo mode switches itself off. The generator is [`lib/demo.ts`](lib/demo.ts).

## How it works

The camera is a plain object that writes `transform` straight to the DOM, so panning never triggers a React render. Tiles are culled against the viewport and given a level of detail from their on-screen size. Server routes scan the folder, stream originals with HTTP Range support, and cache `sharp` thumbnails on disk. See [ARCHITECTURE.md](ARCHITECTURE.md) for the file-by-file tour.

## Releasing

**v2, the Rust app.** Raise `version` in `native/Cargo.toml`, update `native/RELEASE_NOTES.md`, and push the tag `v<version>`. [`native.yml`](.github/workflows/native.yml) tests on Windows, installs and starts the result, and publishes the installer and the portable zip. These releases are not marked *latest* on purpose: v1 looks for its updates in the latest release and would report an error at every start.

**v1, the Tauri app.** Tags `v1.*` run [`release.yml`](.github/workflows/release.yml), which builds signed installers for Windows, macOS (Apple Silicon) and Linux, along with the `latest.json` its updater reads. Raising the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` on `master` creates the tag; keep that version at `1.x`.

This needs two repository secrets (**Settings → Secrets and variables → Actions**), generated once with `npx tauri signer generate`:

- `TAURI_SIGNING_PRIVATE_KEY` — the private key
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — its password

The matching public key is already in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`); only the private half needs to be in CI.

## Development

```bash
npm run typecheck
npm run build
npm run start &
npm run smoke      # health, media, thumbnails, path-traversal guard
```

[CI](.github/workflows/ci.yml) runs the same checks on every push and pull request, and also builds the Docker image and smoke-tests the running container.

The logo lives in [`assets/logo.svg`](assets/logo.svg) and doubles as the favicon (`app/icon.svg`).
