import { convertFileSrc } from '@tauri-apps/api/core';
import { isDesktop } from './desktop';
import type { MediaItem } from './types';

/** Full path of the open folder on desktop (set after each scan). */
export const setDesktopRoot = (_p: string | null) => {};

/* Desktop thumbnails: the Rust side makes them in the background and reports
   [id, small, large] batches; tiles subscribe and re-render when a batch arrives.
   null = no thumbnail can be made for this file. */
const thumbs = new Map<string, { s: string; l: string } | null>();
let thumbVer = 0;
const subs = new Set<() => void>();
export const subscribeThumbs = (cb: () => void) => {
  subs.add(cb);
  return () => {
    subs.delete(cb);
  };
};
export const thumbVersion = () => thumbVer;
export function addThumbs(batch: [string, string, string][]) {
  for (const [id, s, l] of batch) thumbs.set(id, s && l ? { s: convertFileSrc(s), l: convertFileSrc(l) } : null);
  thumbVer++;
  subs.forEach((f) => f());
}
export function resetThumbs() {
  thumbs.clear();
  thumbVer++;
  subs.forEach((f) => f());
}

const local = (it: MediaItem) => (isDesktop() && it.path ? convertFileSrc(it.path) : null);

export const fileUrl = (it: MediaItem) =>
  local(it) ?? `/api/file?p=${encodeURIComponent(it.id)}&v=${it.mtime}`;

/**
 * Desktop: '' while the native thumbnail is still being made (show a placeholder:
 * loading originals meanwhile costs ~100 MB of RAM per large photo), the
 * original only when no thumbnail can be made at all.
 */
export const thumbUrl = (it: MediaItem, w: 256 | 640 | 1280) => {
  const original = local(it);
  if (!original) return `/api/thumb?p=${encodeURIComponent(it.id)}&w=${w}&v=${it.mtime}`;
  const t = thumbs.get(it.id);
  if (t === undefined) return '';
  if (t === null) return original;
  return w <= 256 ? t.s : t.l;
};
