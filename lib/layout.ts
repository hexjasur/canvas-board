import type { MediaItem, Rect } from './types';

export const TILE_W = 240;
export const GAP = 14;

export const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

export function tileH(it: MediaItem, tw = TILE_W) {
  const r = it.w > 0 && it.h > 0 ? it.h / it.w : 0.75;
  return Math.round(tw * clamp(r, 0.35, 2.4));
}

export function hueOf(s: string) {
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return h % 360;
}

export type Cluster = { key: string; label: string; count: number; rect: Rect; hue: number };
export type Layout = { pos: Record<string, Rect>; clusters: Cluster[] };

/** Greedy shortest-column masonry. Appending items never moves earlier ones. */
export function masonry(items: MediaItem[], cols: number, tw = TILE_W, gap = GAP) {
  const colH = new Array<number>(cols).fill(0);
  const pos: Record<string, Rect> = {};
  for (const it of items) {
    let c = 0;
    for (let i = 1; i < cols; i++) if (colH[i] < colH[c]) c = i;
    const h = tileH(it, tw);
    pos[it.id] = { x: c * (tw + gap), y: colH[c], w: tw, h };
    colH[c] += h + gap;
  }
  return { pos, w: cols * tw + (cols - 1) * gap, h: Math.max(0, ...colH) - gap };
}

/** One cluster per folder, clusters shelf-packed into a big rectangle. */
export function layoutFolders(items: MediaItem[]): Layout {
  const groups = new Map<string, MediaItem[]>();
  for (const it of items) {
    const g = groups.get(it.folder);
    if (g) g.push(it);
    else groups.set(it.folder, [it]);
  }
  const keys = [...groups.keys()].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
  const HEAD = 100;
  const CG = 260;
  const boxes = keys.map((k) => {
    const list = groups.get(k)!;
    const cols = clamp(Math.round(Math.sqrt(list.length) * 1.2), 1, 12);
    return { k, list, m: masonry(list, cols) };
  });
  if (!boxes.length) return { pos: {}, clusters: [] };

  const area = boxes.reduce((s, b) => s + (b.m.w + CG) * (b.m.h + HEAD + CG), 0);
  const rowW = Math.max(...boxes.map((b) => b.m.w), Math.sqrt(area) * 1.6);

  const pos: Record<string, Rect> = {};
  const clusters: Cluster[] = [];
  let x = 0;
  let y = 0;
  let rowH = 0;
  for (const b of boxes) {
    if (x > 0 && x + b.m.w > rowW) {
      x = 0;
      y += rowH + CG;
      rowH = 0;
    }
    for (const [id, r] of Object.entries(b.m.pos)) pos[id] = { ...r, x: x + r.x, y: y + HEAD + r.y };
    clusters.push({
      key: b.k,
      label: b.k || '/',
      count: b.list.length,
      rect: { x, y, w: b.m.w, h: b.m.h + HEAD },
      hue: hueOf(b.k),
    });
    x += b.m.w + CG;
    rowH = Math.max(rowH, b.m.h + HEAD);
  }
  return { pos, clusters };
}

/** Everything in one big masonry, newest first. */
export function layoutFlow(items: MediaItem[]): Layout {
  const sorted = [...items].sort((a, b) => b.mtime - a.mtime);
  const cols = clamp(Math.round(Math.sqrt(sorted.length) * 1.15), 1, 40);
  return { pos: masonry(sorted, cols).pos, clusters: [] };
}

/** Tabs: fixed 6-column masonry in insertion order. */
export function layoutTab(items: MediaItem[]): Layout {
  return { pos: masonry(items, 6).pos, clusters: [] };
}

export function unionRects(rs: Rect[]): Rect | null {
  if (!rs.length) return null;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const r of rs) {
    x0 = Math.min(x0, r.x);
    y0 = Math.min(y0, r.y);
    x1 = Math.max(x1, r.x + r.w);
    y1 = Math.max(y1, r.y + r.h);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}
