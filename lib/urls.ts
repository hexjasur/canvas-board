import type { MediaItem } from './types';

export const fileUrl = (it: MediaItem) => `/api/file?p=${encodeURIComponent(it.id)}&v=${it.mtime}`;
export const thumbUrl = (it: MediaItem, w: 256 | 640 | 1280) =>
  `/api/thumb?p=${encodeURIComponent(it.id)}&w=${w}&v=${it.mtime}`;
