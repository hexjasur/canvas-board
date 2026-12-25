import fs from 'node:fs/promises';
import path from 'node:path';
import sharp from 'sharp';
import config from '@/board.config';
import type { MediaItem } from './types';

sharp.cache(false); // don't keep file handles open (matters on Windows)
sharp.concurrency(2);

// The desktop app points this at a writable per-folder cache dir. Without it the
// default (inside the app's install folder) is often read-only, so dims and
// thumbnails were never saved and every launch re-scanned from scratch.
export const stateDir = process.env.CANVAS_STATE_DIR || path.join(process.cwd(), '.canvas-board');

const IMG = new Set(config.imageExt);
const VID = new Set(config.videoExt);
const MODEL = new Set(config.modelExt);
const IGNORE = new Set(config.ignoreDirs.map((s) => s.toLowerCase()));

/** Resolve a root-relative path safely. Returns null if it escapes the root. */
export function resolveSafe(rel: string): string | null {
  if (!rel || rel.includes('\0')) return null;
  const abs = path.resolve(config.root, rel);
  const r = path.relative(config.root, abs);
  if (r === '' || r.startsWith('..') || path.isAbsolute(r)) return null;
  const ext = path.extname(abs).toLowerCase();
  if (!IMG.has(ext) && !VID.has(ext) && !MODEL.has(ext)) return null;
  return abs;
}

type Raw = { rel: string; abs: string; kind: MediaItem['kind']; mtime: number; size: number };

async function walk(absDir: string, relDir: string, out: Raw[]) {
  let entries;
  try {
    entries = await fs.readdir(absDir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const e of entries) {
    if (out.length >= config.maxFiles) return;
    const abs = path.join(absDir, e.name);
    const rel = relDir ? `${relDir}/${e.name}` : e.name;
    if (e.isDirectory()) {
      if (e.name.startsWith('.') || IGNORE.has(e.name.toLowerCase())) continue;
      await walk(abs, rel, out);
    } else if (e.isFile()) {
      const ext = path.extname(e.name).toLowerCase();
      const kind = IMG.has(ext) ? 'image' : VID.has(ext) ? 'video' : MODEL.has(ext) ? 'model' : null;
      if (!kind) continue;
      const st = await fs.stat(abs).catch(() => null);
      if (!st) continue;
      out.push({ rel, abs, kind, mtime: Math.round(st.mtimeMs), size: st.size });
    }
  }
}

// ---- dimension cache (so re-scans are instant) ----
const dimsFile = path.join(stateDir, 'dims.json');
type DimsCache = Record<string, [number, number]>;

async function loadDims(): Promise<DimsCache> {
  try {
    return JSON.parse(await fs.readFile(dimsFile, 'utf8'));
  } catch {
    return {};
  }
}

async function readDims(raws: Raw[]): Promise<Map<string, [number, number]>> {
  const cache = await loadDims();
  const out = new Map<string, [number, number]>();
  const todo: Raw[] = [];
  const key = (r: Raw) => `${r.rel}|${r.mtime}|${r.size}`;
  for (const r of raws) {
    if (r.kind === 'video') {
      out.set(r.rel, [1280, 720]);
      continue;
    }
    if (r.kind === 'model') {
      out.set(r.rel, [1000, 1000]); // no natural size: square tile
      continue;
    }
    const hit = cache[key(r)];
    if (hit) out.set(r.rel, hit);
    else todo.push(r);
  }
  let i = 0;
  const worker = async () => {
    while (i < todo.length) {
      const r = todo[i++];
      let d: [number, number] = [0, 0];
      try {
        const m = await sharp(r.abs, { failOn: 'none', limitInputPixels: false }).metadata();
        let w = m.width ?? 0;
        let h = m.pageHeight ?? m.height ?? 0;
        if (m.orientation && m.orientation >= 5) [w, h] = [h, w];
        d = [w, h];
      } catch {
        /* unreadable -> 0,0 (client falls back to 4:3) */
      }
      out.set(r.rel, d);
      cache[key(r)] = d;
    }
  };
  await Promise.all(Array.from({ length: 12 }, worker));
  if (todo.length) {
    // prune stale keys, then persist
    const live = new Set(raws.map(key));
    for (const k of Object.keys(cache)) if (!live.has(k)) delete cache[k];
    await fs.mkdir(stateDir, { recursive: true }).catch(() => {});
    await fs.writeFile(dimsFile, JSON.stringify(cache)).catch(() => {});
  }
  return out;
}

const natural = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

async function scan(): Promise<MediaItem[]> {
  const raws: Raw[] = [];
  await walk(config.root, '', raws);
  const dims = await readDims(raws);
  const items: MediaItem[] = raws.map((r) => {
    const slash = r.rel.lastIndexOf('/');
    const [w, h] = dims.get(r.rel) ?? [0, 0];
    return {
      id: r.rel,
      name: r.rel.slice(slash + 1),
      folder: slash === -1 ? '' : r.rel.slice(0, slash),
      kind: r.kind,
      w,
      h,
      mtime: r.mtime,
      size: r.size,
    };
  });
  items.sort((a, b) => natural.compare(a.id, b.id));
  return items;
}

type Slot = { at: number; items: MediaItem[]; pending: Promise<MediaItem[]> | null };
const g = globalThis as unknown as { __cbScan?: Slot };

export async function getItems(force = false): Promise<MediaItem[]> {
  const slot = (g.__cbScan ??= { at: 0, items: [], pending: null });
  if (slot.pending) return slot.pending;
  if (!force && slot.items.length && Date.now() - slot.at < 5000) return slot.items;
  slot.pending = scan()
    .then((items) => {
      slot.items = items;
      slot.at = Date.now();
      return items;
    })
    .finally(() => {
      slot.pending = null;
    });
  return slot.pending;
}
