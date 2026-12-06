import { convertFileSrc } from '@tauri-apps/api/core';
import { isDesktop } from './desktop';
import type { MediaItem } from './types';

/** Full path of the open folder on desktop (set after each scan). */
let desktopRoot: string | null = null;
export const setDesktopRoot = (p: string | null) => {
  desktopRoot = p;
};

/* Desktop thumbnails: the Rust side makes them in the background and reports
   [id, path] batches; tiles subscribe and re-render when a batch arrives. */
const thumbs = new Map<string, string>();
let thumbVer = 0;
const subs = new Set<() => void>();
export const subscribeThumbs = (cb: () => void) => {
  subs.add(cb);
  return () => {
    subs.delete(cb);
  };
};
export const thumbVersion = () => thumbVer;
export function addThumbs(pairs: [string, string][]) {
  for (const [id, path] of pairs) thumbs.set(id, convertFileSrc(path));
  thumbVer++;
  subs.forEach((f) => f());
}
export function resetThumbs() {
  thumbs.clear();
  thumbVer++;
  subs.forEach((f) => f());
}

const local = (it: MediaItem) =>
  isDesktop() && desktopRoot ? convertFileSrc(`${desktopRoot}/${it.id}`) : null;

export const fileUrl = (it: MediaItem) =>
  local(it) ?? `/api/file?p=${encodeURIComponent(it.id)}&v=${it.mtime}`;

// Desktop: the native thumbnail when ready, else the original file.
export const thumbUrl = (it: MediaItem, w: 256 | 640 | 1280) =>
  (isDesktop() && thumbs.get(it.id)) || local(it) || `/api/thumb?p=${encodeURIComponent(it.id)}&w=${w}&v=${it.mtime}`;
