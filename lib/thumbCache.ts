'use client';

import { useEffect, useRef, useState } from 'react';

/**
 * A small, best-effort IndexedDB cache for server-rendered thumbnails
 * (`/api/thumb?...`). The server already serves those with a 1-year
 * immutable Cache-Control header, so the browser's own HTTP cache already
 * helps a lot — this exists on top of it so a large archive still opens
 * instantly after the HTTP cache has been pressured out by everything else
 * the browser keeps (and so it keeps working if the response is ever served
 * without caching headers, e.g. behind a proxy that strips them).
 *
 * Every call is wrapped so a missing/broken IndexedDB (private browsing,
 * quota, unsupported runtime) just falls back to loading the URL directly —
 * this must never be able to make a thumbnail fail to show.
 */

const DB_NAME = 'canvas-board-thumbs';
const STORE = 'blobs';
const DB_VERSION = 1;
const MAX_ENTRIES = 2000;

let dbPromise: Promise<IDBDatabase | null> | null = null;

function openDb(): Promise<IDBDatabase | null> {
  if (dbPromise) return dbPromise;
  dbPromise = new Promise((resolve) => {
    if (typeof indexedDB === 'undefined') {
      resolve(null);
      return;
    }
    try {
      const req = indexedDB.open(DB_NAME, DB_VERSION);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(STORE)) {
          const os = db.createObjectStore(STORE, { keyPath: 'key' });
          os.createIndex('ts', 'ts');
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
      req.onblocked = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
  return dbPromise;
}

export async function getCachedThumb(key: string): Promise<Blob | null> {
  const db = await openDb();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(STORE, 'readonly');
      const req = tx.objectStore(STORE).get(key);
      req.onsuccess = () => resolve((req.result?.blob as Blob | undefined) ?? null);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

let evicting = false;
function evictIfNeeded(db: IDBDatabase) {
  if (evicting) return;
  evicting = true;
  try {
    const countReq = db.transaction(STORE, 'readonly').objectStore(STORE).count();
    countReq.onsuccess = () => {
      const over = countReq.result - MAX_ENTRIES;
      if (over <= 0) {
        evicting = false;
        return;
      }
      try {
        const tx = db.transaction(STORE, 'readwrite');
        const idx = tx.objectStore(STORE).index('ts');
        let dropped = 0;
        const toDrop = over + 150; // trim a little extra so eviction isn't constant
        const cursorReq = idx.openCursor();
        cursorReq.onsuccess = () => {
          const cur = cursorReq.result;
          if (!cur || dropped >= toDrop) {
            evicting = false;
            return;
          }
          cur.delete();
          dropped++;
          cur.continue();
        };
        cursorReq.onerror = () => {
          evicting = false;
        };
      } catch {
        evicting = false;
      }
    };
    countReq.onerror = () => {
      evicting = false;
    };
  } catch {
    evicting = false;
  }
}

export async function putCachedThumb(key: string, blob: Blob): Promise<void> {
  const db = await openDb();
  if (!db) return;
  try {
    const tx = db.transaction(STORE, 'readwrite');
    tx.objectStore(STORE).put({ key, blob, ts: Date.now() });
    tx.oncomplete = () => evictIfNeeded(db);
  } catch {
    /* best-effort */
  }
}

const CACHEABLE = '/api/thumb';

/**
 * Resolves a thumbnail URL through the cache, returning an object URL once
 * ready. Non-cacheable sources (desktop `asset://`/`blob:` URLs, originals)
 * pass straight through unchanged. Returns null only while a cacheable URL
 * is still being resolved, so callers can render a lightweight placeholder
 * instead of a half-loaded `<img>`.
 */
export function useCachedThumbSrc(url: string | null): string | null {
  const [src, setSrc] = useState<string | null>(url && !url.startsWith(CACHEABLE) ? url : null);
  const objUrlRef = useRef<string | null>(null);

  useEffect(() => {
    if (!url) {
      setSrc(null);
      return;
    }
    if (!url.startsWith(CACHEABLE)) {
      setSrc(url);
      return;
    }
    let cancelled = false;
    setSrc(null);
    (async () => {
      let blob = await getCachedThumb(url);
      if (!blob) {
        try {
          const r = await fetch(url);
          if (r.ok) {
            blob = await r.blob();
            void putCachedThumb(url, blob);
          }
        } catch {
          /* offline or blocked — fall back to a direct <img src> below */
        }
      }
      if (cancelled) return;
      if (blob) {
        const obj = URL.createObjectURL(blob);
        objUrlRef.current = obj;
        setSrc(obj);
      } else {
        setSrc(url);
      }
    })();
    return () => {
      cancelled = true;
      if (objUrlRef.current) {
        URL.revokeObjectURL(objUrlRef.current);
        objUrlRef.current = null;
      }
    };
  }, [url]);

  return src;
}
