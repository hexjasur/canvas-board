# canvas-board

Infinite canvas for browsing every image/video in your project folder.
Next.js 16 (App Router) + React 19 + TypeScript. Only runtime dep besides React: `sharp` (thumbnails).

## Run (Windows / any OS)

1. Put this folder **inside** `ImagesFolder/` (next to `data/`, `scripts/`). It scans its parent folder.
   Or point anywhere: PowerShell `$env:MEDIA_ROOT="D:\ImagesFolder"` · bash `MEDIA_ROOT=/path npm run dev`
2. `npm install`
3. `npm run dev` → http://localhost:4321

First open generates thumbnails on demand into `.canvas-board/thumbs` (a few seconds for big PNGs; instant afterwards).
Ignored folders (`.git`, `cache`, `saves`, `libs`, `gui`, …) are listed in `board.config.ts`.

## Use

| | |
|---|---|
| right-drag anywhere / wheel | pan (inertia) / zoom to cursor |
| left-drag a tile | move it, edges auto-scroll; positions are saved |
| left-click background | clear selection |
| drag tile onto a tab | add to that tab; onto **+** = new tab; tile flies back |
| shift+click / shift+drag | multi-select / marquee (drag the whole group) |
| double-click, Enter | viewer (← → Esc) |
| `F` fit · `G` folders/flow · `3` 3D · `B` blur · `/` search · `?` all keys | |

3D mode (Sphere / Helix / Wall / Cloud) shows the current tab or the whole board; Shuffle picks another random set.
State (tabs, positions, camera) lives in `.canvas-board/state.json` (+ localStorage fallback).

## Demo mode

If the media root contains no images (fresh clone, empty hosted container), the board shows ~100 generated gradient
template tiles (Aurora / Dusk / Neon / Ocean / Ember) and a `DEMO` pill in the header, so it never looks empty.
Drop real files under `MEDIA_ROOT` and press ↻ — demo mode switches itself off. Code: `lib/demo.ts`.
