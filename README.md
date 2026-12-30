<p align="center">
  <img src="assets/logo.svg" width="112" alt="canvas-board logo">
</p>

<h1 align="center">canvas-board</h1>

<p align="center">
  An infinite canvas for browsing every image and video in a project folder.<br>
  Pan, zoom, drag things around, sort them into tabs, or fly through them in 3D.
</p>

<p align="center">
  <a href="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml"><img src="https://github.com/hexjasur/canvas-board/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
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


## Desktop app

canvas-board also ships as a native desktop app (Windows, macOS, Linux) built with [Tauri](https://tauri.app). It bundles the same Next.js app as a small background server, so it works exactly like the web version — same canvas, tabs, 3D — plus:

- **Pick a folder on launch.** First run shows a folder picker; the board underneath is already live in demo mode while you choose.
- **Recent folders**, remembered across launches, one click to reopen.
- **Drag a folder straight onto the window** to open it — no dialog needed.
- **System tray**: closing the window keeps the app running in the tray; the tray menu can show the window, check for updates, or quit.
- **Auto-update**: checks a few seconds after launch and via the tray menu; downloads, verifies the signature, and offers a one-click restart to install.

Download the installer for your OS from the [latest release](https://github.com/hexjasur/canvas-board/releases/latest). Windows (`.exe`), macOS (`.dmg`, Apple Silicon) and Linux (`.deb`) are published. Auto-update works on Windows and macOS; on Linux, update by installing the newer `.deb`.

### Desktop development

```bash
npm install
npm run desktop:dev     # runs the Next dev server + opens the Tauri window
```

`npm run desktop:build` produces a local installer the same way CI does:

```bash
npm run desktop:build
```

The desktop app is a static build (`npm run build:desktop`) served by Tauri. It has no Node server; scanning, thumbnails and saved layouts run in Rust.

## Native app (Rust, Windows)

[`native/`](native/README.md) holds a second desktop app that draws the board directly on the GPU, with no webview. It has the same canvas, tabs and 3D gallery, and adds:

- **Undo** (`Ctrl+Z`) for everything, including files that were renamed, moved or sent to the trash; `R` puts moved tiles back in place.
- **Video playback** in the window, with sound, seeking and speed, through the codecs Windows already has.
- **Full viewer**: arrows and swiping, a row of thumbnails, zoom, turning and mirroring, camera details, slideshow, moving GIFs.
- **Timeline** and **Colors** boards, **Find similar** and **Find copies**.
- **Rename and move files** from the board; the folder is watched, so changes show up on their own.
- **Tray icon**, and two ways to get it: an installer (`setup.exe`) or a portable `.zip`.

<table>
  <tr>
    <td width="50%"><img src="docs/native-board.webp" alt="The native app showing folder clusters"><br><sub><b>Native board</b></sub></td>
    <td width="50%"><img src="docs/native-menu.webp" alt="Right-click menu of a tile"><br><sub><b>Right-click</b> — everything that can be done with a tile.</sub></td>
  </tr>
</table>

Native releases are tagged `native-v…` on the [releases page](https://github.com/hexjasur/canvas-board/releases).

## Quick start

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

Pushing a tag like `v1.0.0` runs [`.github/workflows/release.yml`](.github/workflows/release.yml), which builds signed installers for Windows, macOS (Apple Silicon) and Linux and publishes them to a GitHub Release, along with a `latest.json` manifest the desktop app's auto-updater reads.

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
