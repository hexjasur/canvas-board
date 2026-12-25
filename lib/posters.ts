'use client';

/**
 * Still images for files the browser cannot show as a picture (videos, 3D models).
 * A poster is made at most once per file, one file at a time, only for tiles
 * that are actually on screen, and kept in IndexedDB. The board then holds a
 * small image instead of a live decoder per tile.
 */
import { useEffect, useSyncExternalStore } from 'react';
import { getCachedThumb, putCachedThumb } from './thumbCache';
import type { MediaItem } from './types';
import { fileUrl } from './urls';

const VIDEO_PX = 640;
const TIMEOUT_MS = 10_000;
/** bigger models get a poster only after they have been opened once: parsing them unasked can stall the app */
export const AUTO_POSTER_MAX_BYTES = 100 * 1024 * 1024;

/** object URL, or null when no poster can be made */
const done = new Map<string, string | null>();
/** waiting to be generated: key -> item and how many tiles still want it */
const queue = new Map<string, { item: MediaItem; refs: number }>();
let version = 0;
let busy = false;
let paused = false;
let usedRenderer = false;
const subs = new Set<() => void>();

const subscribe = (cb: () => void) => {
  subs.add(cb);
  return () => {
    subs.delete(cb);
  };
};
const getVersion = () => version;

const keyOf = (it: MediaItem) => `poster:${fileUrl(it)}|${it.mtime}|${it.size}`;

function settle(key: string, blob: Blob | null) {
  queue.delete(key);
  done.set(key, blob ? URL.createObjectURL(blob) : null);
  version++;
  subs.forEach((f) => f());
}

/** Hold generation back while something else (the viewer) needs the CPU and GPU. */
export function setPostersPaused(value: boolean) {
  paused = value;
  if (!paused) void pump();
}

async function pump() {
  if (busy || paused) return;
  busy = true;
  try {
    for (;;) {
      if (paused) break;
      const next = queue.entries().next().value;
      if (!next) break;
      const [key, { item }] = next;
      let blob: Blob | null = null;
      try {
        if (item.kind === 'model') {
          usedRenderer = true;
          const { renderModelPoster } = await import('./model');
          blob = await renderModelPoster(fileUrl(item));
        } else blob = await captureVideo(fileUrl(item));
        if (blob) await putCachedThumb(key, blob);
      } catch {
        /* unsupported codec, broken or compressed-in-an-unknown-way file: keep the placeholder */
      }
      settle(key, blob);
    }
  } finally {
    busy = false;
    // give the hidden WebGL context back once there is nothing left to draw
    if (usedRenderer && (!queue.size || paused)) {
      usedRenderer = false;
      void import('./model').then((m) => !busy && m.releasePosterRenderer()).catch(() => {});
    }
  }
}

function captureVideo(url: string): Promise<Blob | null> {
  return new Promise((resolve) => {
    const v = document.createElement('video');
    const finish = (blob: Blob | null) => {
      clearTimeout(timer);
      v.onloadeddata = v.onseeked = v.onerror = null;
      v.removeAttribute('src');
      v.load(); // releases the decoder
      resolve(blob);
    };
    const timer = setTimeout(() => finish(null), TIMEOUT_MS);
    v.muted = true;
    v.playsInline = true;
    v.preload = 'auto';
    v.crossOrigin = 'anonymous'; // desktop asset URLs: keeps the canvas readable
    v.onerror = () => finish(null);
    v.onloadeddata = () => {
      v.currentTime = Math.min(0.1, (v.duration || 1) / 2);
    };
    v.onseeked = () => {
      try {
        const k = Math.min(1, VIDEO_PX / Math.max(v.videoWidth, v.videoHeight));
        const c = document.createElement('canvas');
        c.width = Math.max(1, Math.round(v.videoWidth * k));
        c.height = Math.max(1, Math.round(v.videoHeight * k));
        c.getContext('2d')!.drawImage(v, 0, 0, c.width, c.height);
        c.toBlob(finish, 'image/webp', 0.8);
      } catch {
        finish(null);
      }
    };
    v.src = url;
  });
}

/** Stores a poster made elsewhere (the viewer), unless there already is one. */
export function offerPoster(item: MediaItem, make: () => Promise<Blob | null>) {
  const key = keyOf(item);
  if (done.get(key)) return;
  const made = make(); // start now: the WebGL buffer is only readable in this task
  void made.then(async (blob) => {
    if (!blob || done.get(key)) return;
    await putCachedThumb(key, blob);
    settle(key, blob);
  });
}

/** A poster already in memory, without asking for one. */
export const peekPoster = (it: MediaItem) => done.get(keyOf(it)) ?? null;

/**
 * Poster URL for `item`, or null while there is none. With `generate` false only
 * the cache is consulted (used where generating would stutter the animation).
 */
export function usePoster(item: MediaItem, enabled: boolean, generate = true): string | null {
  useSyncExternalStore(subscribe, getVersion, getVersion);
  const key = enabled ? keyOf(item) : '';

  useEffect(() => {
    if (!key || done.has(key)) return;
    let cancelled = false;
    let queued = false;
    void getCachedThumb(key).then((blob) => {
      if (cancelled || done.has(key)) return;
      if (blob) return settle(key, blob);
      if (!generate || (item.kind === 'model' && item.size > AUTO_POSTER_MAX_BYTES)) return;
      const entry = queue.get(key);
      if (entry) entry.refs++;
      else queue.set(key, { item, refs: 1 });
      queued = true;
      void pump();
    });
    return () => {
      cancelled = true;
      if (!queued) return;
      const entry = queue.get(key);
      if (entry && --entry.refs <= 0) queue.delete(key); // scrolled away: no longer needed
    };
  }, [key, item, generate]);

  return (key && done.get(key)) || null;
}
