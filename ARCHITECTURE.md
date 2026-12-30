# Architecture (for whoever extends this next)

This describes the web app, which v1 of the desktop app (`src-tauri/`) wraps. Version 2 is a separate program in Rust; its files are listed in [`native/README.md`](native/README.md).

**Server** (`app/api/*`, `lib/scan.ts`, `board.config.ts`)
- `GET /api/media` — recursive scan → `MediaItem[]` (id = posix path relative to root, natural size via sharp, cached in `.canvas-board/dims.json`).
- `GET /api/file?p=` — original file, HTTP Range (video seek), path-traversal guarded by `resolveSafe`.
- `GET /api/thumb?p=&w=256|640|1280` — cached webp, max 4 parallel sharp jobs.
- `GET/POST /api/state` — persisted UI state (`Persisted` in `lib/types.ts`).

- `lib/demo.ts` — when the scan finds nothing, `/api/media` returns generated gradient SVG tiles (`__demo__/…` ids) and `/api/thumb` + `/api/file` serve them from memory.

**Client**
- `lib/camera.ts` — camera is a plain object, NOT React state. Writes `transform` on the world div directly (60fps, no re-render). Screen = world·z + (x,y). Has smooth wheel zoom, flyTo, fling, fit.
- `lib/layout.ts` — pure functions: `layoutFolders` (masonry per folder + shelf packing), `layoutFlow`, `layoutTab`. Manual positions are `overrides[boardKey][id]` layered on top.
- `components/Viewport.tsx` — culling (only tiles near the viewport render), LOD (0 colour block / 256 / 640 / 1280 thumbs by on-screen size), and ALL pointer gestures: pan, tile drag (writes CSS vars `--dx/--dy` straight to the DOM, commits on release), marquee, drop-on-tab via `elementFromPoint` + `[data-drop]`.
- `components/Board.tsx` — owns data, tabs, selection, search, persistence, keyboard.
- `components/Gallery3D.tsx` — CSS-3D modes; camera also in refs + rAF loop.
- Boards: key `all:folders`, `all:flow`, or a tab id. Each has its own saved camera + overrides.

**Extension points:** add a layout → `lib/layout.ts` + `LayoutMode`; add a 3D mode → `build()` in `Gallery3D.tsx`;
tags/AI captions → add fields to `MediaItem` in `scan.ts`, filter inside the `tiles` memo in `Board.tsx`.
