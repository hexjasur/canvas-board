Canvas Board 2 is a new Windows app written from scratch in Rust. It draws the board directly on the GPU, with no browser inside.

## Download

| File | |
|---|---|
| **setup.exe** | installs for the current user, no administrator rights needed |
| **portable.zip** | unpack and run |

The files are not code-signed, so SmartScreen may ask the first time: *More info → Run anyway*.

## New since v1

- **Full viewer**: next and previous with arrows, swiping or the side buttons of the mouse, a row of thumbnails, zoom to the cursor, turning and mirroring, camera details, slideshow, moving GIF and WebP pictures.
- **Video playback** in the window with sound, seeking and speed control, through the codecs of Windows.
- **Undo and redo** (`Ctrl+Z`, `Ctrl+Y`) for everything, including renamed, moved and deleted files. `R` puts moved tiles back in place.
- **Timeline** and **Colors** boards, **Find similar** and **Find copies**.
- **Rename and move files** on the board. The folder is watched, so changes show up on their own.
- **Tray icon**, and "Open in Canvas Board" when right-clicking a folder in Explorer.

Press `?` for the shortcuts.

## Coming from v1

Version 2 installs next to v1 and takes over the tabs of a folder the first time you open it. Tile positions are not taken over. v1 does not update itself to v2. For macOS and Linux, [v1.2.0](https://github.com/hexjasur/canvas-board/releases/tag/v1.2.0) remains the current version.
