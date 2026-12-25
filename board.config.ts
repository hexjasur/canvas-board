import path from 'node:path';

/**
 * Server-side config. Edit here, or override the root with the MEDIA_ROOT env var.
 *
 * Default root = parent folder of canvas-board/, i.e. drop this folder INSIDE your
 * ImagesFolder/ project and it scans everything around it. To point elsewhere:
 *   Windows (PowerShell):  $env:MEDIA_ROOT="D:\ImagesFolder"; npm run dev
 */
const config = {
  root: process.env.MEDIA_ROOT
    ? path.resolve(process.env.MEDIA_ROOT)
    : path.resolve(process.cwd(), '..'),

  /** Directory names skipped anywhere in the tree (case-insensitive). Dot-folders are always skipped. */
  ignoreDirs: [
    'node_modules', '.git', '.next', 'canvas-board', '__pycache__',
    // Ren'Py game internals — remove any of these if you DO want them on the board:
    'cache', 'saves', 'libs', 'gui',
  ],

  imageExt: ['.jpg', '.jpeg', '.png', '.webp', '.gif', '.avif', '.bmp', '.tif', '.tiff', '.svg'],
  videoExt: ['.mp4', '.webm', '.mov', '.m4v', '.mkv', '.ogv'],

  /** 3D models. Only .glb: a .gltf points at separate files the app does not serve. */
  modelExt: ['.glb'],

  /** Safety cap for the scan. */
  maxFiles: 20000,
};

export default config;
