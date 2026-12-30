# canvas-board native

The board drawn directly on the GPU (Rust, wgpu, egui) with no webview and no Node.
It lives next to the Tauri app and does not change it.

```bash
cargo run --release -- /path/to/photos          # add --stats (or press F3) for timings
cargo test
cargo build --release --target x86_64-pc-windows-gnu   # Windows .exe from Linux, needs mingw-w64
```

| File | What it does |
|---|---|
| `media.rs` | folder scan, EXIF rotation, disk-cached thumbnails |
| `loader.rs` | worker threads; what is on screen goes first |
| `layout.rs` | folders / flow / tab layouts, 3D shapes |
| `view.rs` | 2D and 3D cameras over one projection |
| `gpu.rs`, `tiles.wgsl` | texture pools and the single draw call |
| `store.rs` | saved tabs, positions, cameras (same JSON as the web app) |
| `app.rs` | window, input, panels |

Tabs made in the Tauri app are picked up the first time a folder is opened; after that the two keep separate files.

Not here yet: video playback (videos open in the system player), SVG and AVIF pictures,
renaming and moving files on disk, tray icon, auto-update, demo mode.
