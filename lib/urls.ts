import { convertFileSrc } from '@tauri-apps/api/core';
import { isDesktop } from './desktop';
import type { MediaItem } from './types';

/** Full path of the open folder on desktop (set after each scan). */
let desktopRoot: string | null = null;
export const setDesktopRoot = (p: string | null) => {
  desktopRoot = p;
};

const local = (it: MediaItem) =>
  isDesktop() && desktopRoot ? convertFileSrc(`${desktopRoot}/${it.id}`) : null;

export const fileUrl = (it: MediaItem) =>
  local(it) ?? `/api/file?p=${encodeURIComponent(it.id)}&v=${it.mtime}`;

// Desktop shows the original file for thumbnails for now; native thumbnails come next.
export const thumbUrl = (it: MediaItem, w: 256 | 640 | 1280) =>
  local(it) ?? `/api/thumb?p=${encodeURIComponent(it.id)}&w=${w}&v=${it.mtime}`;
