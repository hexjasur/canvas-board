'use client';

import { memo, useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { flushSync } from 'react-dom';
import type { CameraApi } from '@/lib/camera';
import type { Cluster } from '@/lib/layout';
import { TILE_W } from '@/lib/layout';
import { peekPoster, usePoster } from '@/lib/posters';
import { useCachedThumbSrc } from '@/lib/thumbCache';
import type { MediaItem, Rect } from '@/lib/types';
import { fileUrl, subscribeThumbs, thumbUrl, thumbVersion } from '@/lib/urls';

export type TileData = { item: MediaItem; rect: Rect; active: boolean; hue: number };

type Props = {
  cam: CameraApi;
  tiles: TileData[];
  clusters: Cluster[];
  selected: Set<string>;
  onSelect: (ids: string[]) => void;
  onCommitMove: (moves: Record<string, { x: number; y: number }>) => void;
  onDrop: (ids: string[], dropId: string) => void;
  onDropHover: (dropId: string | null) => void;
  onOpen: (id: string) => void;
  onRenameFolder: (path: string) => void;
};

/* ------------------------------------------------------------------ tiles */

/** Thumbnail with a fallback: if the thumbnail fails to load, show the original file. */
function ThumbImg({
  item,
  w,
  className,
  onLoad,
}: {
  item: MediaItem;
  w: 256 | 640 | 1280;
  className: string;
  onLoad?: () => void;
}) {
  const [useOriginal, setUseOriginal] = useState(false);
  const rawSrc = useOriginal ? fileUrl(item) : thumbUrl(item, w);
  const src = useCachedThumbSrc(rawSrc);
  if (!src) return null; // briefly, while the cache/network resolves — the card's own colour shows through
  return (
    // eslint-disable-next-line @next/next/no-img-element
    <img
      className={className}
      src={src}
      alt=""
      draggable={false}
      decoding="async"
      onLoad={onLoad}
      onError={() => setUseOriginal(true)}
    />
  );
}

function HiImg({ item, w }: { item: MediaItem; w: 640 | 1280 }) {
  const [on, setOn] = useState(false);
  return <ThumbImg item={item} w={w} className={`hi${on ? ' on' : ''}`} onLoad={() => setOn(true)} />;
}

const TileView = memo(
  function TileView({
    t,
    lod,
    selected,
    register,
  }: {
    t: TileData;
    lod: number;
    selected: boolean;
    register: (id: string, el: HTMLElement | null) => void;
  }) {
    // re-render this tile when native thumbnails arrive
    useSyncExternalStore(subscribeThumbs, thumbVersion);
    const { item, rect, active, hue } = t;
    const ref = useCallback((el: HTMLDivElement | null) => register(item.id, el), [register, item.id]);
    const isVideo = item.kind === 'video';
    // a video decoder exists only for the tile under the pointer; the rest show a still
    const [hover, setHover] = useState(false);
    const isModel = item.kind === 'model';
    const poster = usePoster(item, isVideo ? lod >= 2 : isModel && lod > 0);
    return (
      <div
        ref={ref}
        data-tile={item.id}
        className={`tile${selected ? ' sel' : ''}${active ? '' : ' dim'}`}
        style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h, ['--hue' as string]: hue } as React.CSSProperties}
      >
        <div
          className="card"
          onMouseEnter={isVideo ? () => setHover(true) : undefined}
          onMouseLeave={isVideo ? () => setHover(false) : undefined}
        >
          {lod > 0 && item.kind === 'image' && (
            <>
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <ThumbImg item={item} w={256} className="lo" />
              {lod >= 2 && <HiImg key={lod} item={item} w={lod >= 3 ? 1280 : 640} />}
            </>
          )}
          {(isVideo || isModel) && lod > 0 && (
            <div className="vph">
              <span>{isVideo ? '▶' : poster ? '' : '◆'}</span>
            </div>
          )}
          {/* eslint-disable-next-line @next/next/no-img-element */}
          {poster && <img className="hi on" src={poster} alt="" draggable={false} />}
          {isVideo && hover && lod >= 2 && (
            <video className="hi on" src={fileUrl(item)} autoPlay muted loop playsInline draggable={false} />
          )}
          {(isVideo || isModel) && <span className="badge">{isVideo ? 'VIDEO' : '3D'}</span>}
          <span className="cap">{item.name}</span>
        </div>
      </div>
    );
  },
  (a, b) =>
    a.lod === b.lod &&
    a.selected === b.selected &&
    a.register === b.register &&
    a.t.item === b.t.item &&
    a.t.active === b.t.active &&
    a.t.hue === b.t.hue &&
    a.t.rect.x === b.t.rect.x &&
    a.t.rect.y === b.t.rect.y &&
    a.t.rect.w === b.t.rect.w &&
    a.t.rect.h === b.t.rect.h,
);

/* ---------------------------------------------------------------- gestures */

type Gesture =
  | { kind: 'pan'; id: number; sx: number; sy: number; lx: number; ly: number; moved: boolean; clearOnClick: boolean; samples: { t: number; x: number; y: number }[] }
  | { kind: 'marquee'; id: number; sx: number; sy: number; base: string[] }
  | DragG;

type DragG = {
      kind: 'press' | 'drag';
      id: number;
      tileId: string;
      sx: number;
      sy: number;
      px: number;
      py: number;
      startWorld: { x: number; y: number };
      dragIds: string[];
      shift: boolean;
      wasSelected: boolean;
      dx: number;
      dy: number;
      drop: string | null;
      timer: ReturnType<typeof setTimeout> | null;
      raf: number;
};

export default function Viewport({ cam, tiles, clusters, selected, onSelect, onCommitMove, onDrop, onDropHover, onOpen, onRenameFolder }: Props) {
  const [vis, setVis] = useState<{ ids: string[]; lod: number }>({ ids: [], lod: 1 });
  const tilesRef = useRef(tiles);
  tilesRef.current = tiles;
  const selRef = useRef(selected);
  selRef.current = selected;
  const propsRef = useRef({ onSelect, onCommitMove, onDrop, onDropHover, onOpen, onRenameFolder });
  propsRef.current = { onSelect, onCommitMove, onDrop, onDropHover, onOpen, onRenameFolder };

  const byId = useMemo(() => new Map(tiles.map((t) => [t.item.id, t])), [tiles]);
  const byIdRef = useRef(byId);
  byIdRef.current = byId;

  const els = useRef(new Map<string, HTMLElement>());
  const register = useCallback((id: string, el: HTMLElement | null) => {
    if (el) els.current.set(id, el);
    else els.current.delete(id);
  }, []);

  const vpEl = useRef<HTMLDivElement | null>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const ghostRef = useRef<HTMLDivElement>(null);
  const gs = useRef<Gesture | null>(null);
  /** last press on a folder label, to recognise a double-click (see onPointerDown) */
  const lastLabelClick = useRef<{ key: string; t: number } | null>(null);
  /** same, for a tile: pointer capture retargets the native dblclick event to the
   *  viewport, so opening the viewer on double-click is detected here instead */
  const lastTileClick = useRef<{ id: string; t: number } | null>(null);
  const space = useRef(false);

  /* ---- visibility culling + level of detail ---- */
  const raf = useRef(0);
  const recalc = useCallback(() => {
    raf.current = 0;
    const c = cam.get();
    const { w, h } = cam.viewSize();
    const m = 0.5;
    const x0 = -c.x / c.z - (w * m) / c.z;
    const y0 = -c.y / c.z - (h * m) / c.z;
    const x1 = (w - c.x) / c.z + (w * m) / c.z;
    const y1 = (h - c.y) / c.z + (h * m) / c.z;
    const ids: string[] = [];
    for (const t of tilesRef.current) {
      const r = t.rect;
      if (r.x + r.w >= x0 && r.x <= x1 && r.y + r.h >= y0 && r.y <= y1) ids.push(t.item.id);
    }
    const px = TILE_W * c.z * (window.devicePixelRatio || 1);
    let lod = px < 40 ? 0 : px < 300 ? 1 : px < 700 ? 2 : 3;
    if (ids.length > 350) lod = 0;
    setVis((prev) => {
      if (prev.lod === lod && prev.ids.length === ids.length && prev.ids.every((v, i) => v === ids[i])) return prev;
      return { ids, lod };
    });
  }, [cam]);
  const schedule = useCallback(() => {
    if (!raf.current) raf.current = requestAnimationFrame(recalc);
  }, [recalc]);

  useEffect(() => {
    const un = cam.subscribe(schedule);
    return () => {
      un();
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [cam, schedule]);
  useEffect(() => {
    schedule();
  }, [tiles, schedule]);

  /* ---- resize + wheel + space-to-pan ---- */
  useEffect(() => {
    const vp = vpEl.current!;
    const ro = new ResizeObserver(() => {
      const r = vp.getBoundingClientRect();
      cam.resize(r.width, r.height);
    });
    ro.observe(vp);

    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = vp.getBoundingClientRect();
      let dy = e.deltaY;
      let dx = e.deltaX;
      if (e.deltaMode === 1) {
        dy *= 16;
        dx *= 16;
      } else if (e.deltaMode === 2) {
        dy *= r.height;
        dx *= r.width;
      }
      if (!e.ctrlKey && Math.abs(dx) > Math.abs(dy)) {
        cam.cancelMotion();
        cam.panBy(-dx, 0); // trackpad sideways / shift+wheel
        return;
      }
      cam.zoomSmooth(e.clientX - r.left, e.clientY - r.top, Math.exp(-dy * (e.ctrlKey ? 0.012 : 0.0018)));
    };
    vp.addEventListener('wheel', onWheel, { passive: false });

    const typing = () => {
      const a = document.activeElement as HTMLElement | null;
      return !!a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.isContentEditable);
    };
    const kd = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !typing()) {
        e.preventDefault();
        space.current = true;
        vp.classList.add('grab');
      }
    };
    const ku = (e: KeyboardEvent) => {
      if (e.code === 'Space') {
        space.current = false;
        vp.classList.remove('grab');
      }
    };
    window.addEventListener('keydown', kd);
    window.addEventListener('keyup', ku);
    return () => {
      ro.disconnect();
      vp.removeEventListener('wheel', onWheel);
      window.removeEventListener('keydown', kd);
      window.removeEventListener('keyup', ku);
    };
  }, [cam]);

  /* ---- drag helpers ---- */
  const setLift = (ids: string[], cls: 'held' | 'lifted', on: boolean) => {
    for (const id of ids) els.current.get(id)?.classList.toggle(cls, on);
  };
  const clearDrag = (ids: string[]) => {
    for (const id of ids) {
      const el = els.current.get(id);
      if (!el) continue;
      el.style.removeProperty('--dx');
      el.style.removeProperty('--dy');
      el.classList.remove('held', 'lifted');
    }
    document.body.classList.remove('dragging');
    vpEl.current?.classList.remove('over-drop');
  };

  const updateDrag = (g: DragG) => {
    const wp = cam.toWorld(g.px, g.py);
    g.dx = wp.x - g.startWorld.x;
    g.dy = wp.y - g.startWorld.y;
    for (const id of g.dragIds) {
      const el = els.current.get(id);
      if (!el) continue;
      el.style.setProperty('--dx', `${g.dx}px`);
      el.style.setProperty('--dy', `${g.dy}px`);
    }
    const hit = (document.elementFromPoint(g.px, g.py) as HTMLElement | null)?.closest<HTMLElement>('[data-drop]');
    const drop = hit?.dataset.drop ?? null;
    if (drop !== g.drop) {
      g.drop = drop;
      propsRef.current.onDropHover(drop);
      vpEl.current?.classList.toggle('over-drop', !!drop);
    }
    const ghost = ghostRef.current;
    if (ghost) {
      ghost.style.display = drop ? 'block' : 'none';
      ghost.style.transform = `translate(${g.px - 44}px, ${g.py - 34}px) rotate(-4deg)`;
    }
  };

  const startDrag = (g: DragG) => {
    g.kind = 'drag';
    if (g.timer) clearTimeout(g.timer);
    setLift(g.dragIds, 'lifted', true);
    document.body.classList.add('dragging');
    const ghost = ghostRef.current;
    const first = byIdRef.current.get(g.dragIds[0])?.item;
    if (ghost && first) {
      const preview = first.kind === 'image' ? thumbUrl(first, 256) : peekPoster(first);
      ghost.style.backgroundImage = preview ? `url(${preview})` : 'none';
      ghost.dataset.count = g.dragIds.length > 1 ? String(g.dragIds.length) : '';
    }
    const vp = vpEl.current!;
    const loop = () => {
      if (gs.current !== g || g.kind !== 'drag') return;
      const r = vp.getBoundingClientRect();
      const EDGE = 60;
      const lx = g.px - r.left;
      const ly = g.py - r.top;
      let vx = 0;
      let vy = 0;
      if (lx < EDGE) vx = (EDGE - lx) / EDGE;
      else if (lx > r.width - EDGE) vx = -(lx - (r.width - EDGE)) / EDGE;
      if (ly > r.height - EDGE) vy = -(ly - (r.height - EDGE)) / EDGE;
      if (vx || vy) {
        cam.panBy(vx * 18, vy * 18);
        updateDrag(g);
      }
      g.raf = requestAnimationFrame(loop);
    };
    g.raf = requestAnimationFrame(loop);
    updateDrag(g);
  };

  const finishDrag = (g: DragG) => {
    cancelAnimationFrame(g.raf);
    const ghost = ghostRef.current;
    if (ghost) ghost.style.display = 'none';
    propsRef.current.onDropHover(null);

    if (g.drop) {
      // dropped on a tab: add there, fly the tiles back home
      propsRef.current.onDrop(g.dragIds, g.drop);
      for (const id of g.dragIds) els.current.get(id)?.classList.add('snap');
      clearDrag(g.dragIds);
      setTimeout(() => g.dragIds.forEach((id) => els.current.get(id)?.classList.remove('snap')), 350);
      return;
    }
    if (Math.abs(g.dx) < 1 && Math.abs(g.dy) < 1) {
      clearDrag(g.dragIds);
      return;
    }
    const moves: Record<string, { x: number; y: number }> = {};
    for (const id of g.dragIds) {
      const r = byIdRef.current.get(id)?.rect;
      if (r) moves[id] = { x: Math.round(r.x + g.dx), y: Math.round(r.y + g.dy) };
    }
    flushSync(() => propsRef.current.onCommitMove(moves)); // new left/top committed…
    clearDrag(g.dragIds); // …then drop the temporary offset in the same frame
  };

  /* ---- pointer handlers ---- */
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (gs.current || (e.button !== 0 && e.button !== 1 && e.button !== 2)) return;
    // second click on a folder label -> rename. Checked here, not in onDoubleClick:
    // pointer capture (for panning) would retarget the dblclick event to the viewport.
    const folderEl = (e.target as HTMLElement).closest<HTMLElement>('[data-folder]');
    if (folderEl && e.button === 0) {
      const key = folderEl.dataset.folder ?? '';
      const now = performance.now();
      const last = lastLabelClick.current;
      if (last && last.key === key && now - last.t < 420) {
        lastLabelClick.current = null;
        if (key) propsRef.current.onRenameFolder(key);
        return;
      }
      lastLabelClick.current = { key, t: now };
      // a label press should not pan or clear selection on its own, so stop here
      return;
    }
    const vp = vpEl.current!;
    cam.cancelMotion();
    if (e.button === 1 || e.button === 2) e.preventDefault();
    const panBtn = e.button === 1 || e.button === 2 || space.current;
    const tileEl = (e.target as HTMLElement).closest<HTMLElement>('[data-tile]');
    vp.setPointerCapture(e.pointerId);

    if (!panBtn && tileEl) {
      const id = tileEl.dataset.tile!;
      if (!e.shiftKey) {
        const now = performance.now();
        const last = lastTileClick.current;
        if (last && last.id === id && now - last.t < 420) {
          lastTileClick.current = null;
          vp.releasePointerCapture(e.pointerId);
          propsRef.current.onOpen(id);
          return;
        }
        lastTileClick.current = { id, t: now };
      }
      const sel = selRef.current;
      const was = sel.has(id);
      let next: string[];
      let dragIds: string[];
      if (e.shiftKey) {
        if (was) {
          next = [...sel].filter((x) => x !== id);
          dragIds = [];
        } else {
          next = [...sel, id];
          dragIds = next;
        }
      } else if (was) {
        next = [...sel];
        dragIds = next;
      } else {
        next = [id];
        dragIds = next;
      }
      propsRef.current.onSelect(next);
      const g: DragG = {
        kind: 'press', id: e.pointerId, tileId: id, sx: e.clientX, sy: e.clientY, px: e.clientX, py: e.clientY,
        startWorld: cam.toWorld(e.clientX, e.clientY), dragIds, shift: e.shiftKey, wasSelected: was,
        dx: 0, dy: 0, drop: null, timer: null, raf: 0,
      };
      // press-and-hold: tile "lifts" before it even moves
      g.timer = setTimeout(() => {
        if (gs.current === g && g.kind === 'press') setLift(g.dragIds, 'held', true);
      }, 160);
      gs.current = g;
    } else if (!panBtn && e.shiftKey) {
      const r = vp.getBoundingClientRect();
      gs.current = { kind: 'marquee', id: e.pointerId, sx: e.clientX - r.left, sy: e.clientY - r.top, base: [...selRef.current] };
    } else if (!panBtn) {
      propsRef.current.onSelect([]);
    } else {
      vp.classList.add('panning');
      gs.current = { kind: 'pan', id: e.pointerId, sx: e.clientX, sy: e.clientY, lx: e.clientX, ly: e.clientY, moved: false, clearOnClick: e.button !== 2, samples: [{ t: performance.now(), x: e.clientX, y: e.clientY }] };
    }
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const g = gs.current;
    if (!g || e.pointerId !== g.id) return;
    if (g.kind === 'pan') {
      cam.panBy(e.clientX - g.lx, e.clientY - g.ly);
      g.lx = e.clientX;
      g.ly = e.clientY;
      if (!g.moved && Math.hypot(e.clientX - g.sx, e.clientY - g.sy) > 3) g.moved = true;
      const now = performance.now();
      g.samples.push({ t: now, x: e.clientX, y: e.clientY });
      while (g.samples.length > 2 && now - g.samples[0].t > 90) g.samples.shift();
    } else if (g.kind === 'press') {
      g.px = e.clientX;
      g.py = e.clientY;
      if (g.dragIds.length && Math.hypot(e.clientX - g.sx, e.clientY - g.sy) > 4) startDrag(g);
    } else if (g.kind === 'drag') {
      g.px = e.clientX;
      g.py = e.clientY;
      updateDrag(g);
    } else if (g.kind === 'marquee') {
      const r = vpEl.current!.getBoundingClientRect();
      const x = e.clientX - r.left;
      const y = e.clientY - r.top;
      const box = boxRef.current!;
      const bx = Math.min(g.sx, x);
      const by = Math.min(g.sy, y);
      const bw = Math.abs(x - g.sx);
      const bh = Math.abs(y - g.sy);
      box.style.display = 'block';
      box.style.transform = `translate(${bx}px,${by}px)`;
      box.style.width = `${bw}px`;
      box.style.height = `${bh}px`;
      const c = cam.get();
      const wx0 = (bx - c.x) / c.z, wy0 = (by - c.y) / c.z, wx1 = (bx + bw - c.x) / c.z, wy1 = (by + bh - c.y) / c.z;
      const hit = new Set(g.base);
      for (const t of tilesRef.current) {
        const q = t.rect;
        if (t.active && q.x < wx1 && q.x + q.w > wx0 && q.y < wy1 && q.y + q.h > wy0) hit.add(t.item.id);
      }
      propsRef.current.onSelect([...hit]);
    }
  };

  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const g = gs.current;
    if (!g || e.pointerId !== g.id) return;
    gs.current = null;
    const vp = vpEl.current!;
    try {
      vp.releasePointerCapture(e.pointerId);
    } catch {
      /* already released */
    }
    vp.classList.remove('panning');
    if (g.kind === 'pan') {
      if (!g.moved && g.clearOnClick) propsRef.current.onSelect([]);
      else {
        const a = g.samples[0];
        const b = g.samples[g.samples.length - 1];
        const dt = b.t - a.t;
        if (dt > 0 && performance.now() - b.t < 80) {
          const vx = ((b.x - a.x) / dt) * 16.7;
          const vy = ((b.y - a.y) / dt) * 16.7;
          if (Math.hypot(vx, vy) > 1.5) cam.fling(vx, vy);
        }
      }
    } else if (g.kind === 'press') {
      if (g.timer) clearTimeout(g.timer);
      setLift(g.dragIds, 'held', false);
      if (!g.shift && g.wasSelected && selRef.current.size > 1) propsRef.current.onSelect([g.tileId]);
    } else if (g.kind === 'drag') {
      finishDrag(g);
    } else if (g.kind === 'marquee') {
      if (boxRef.current) boxRef.current.style.display = 'none';
    }
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    const folder = (e.target as HTMLElement).closest<HTMLElement>('[data-folder]');
    if (folder) {
      if (folder.dataset.folder) propsRef.current.onRenameFolder(folder.dataset.folder);
      return;
    }
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-tile]');
    if (el) propsRef.current.onOpen(el.dataset.tile!);
  };

  return (
    <div
      ref={(el) => {
        vpEl.current = el;
        cam.setViewport(el);
      }}
      className="viewport"
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onDoubleClick={onDoubleClick}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div ref={cam.setWorld} className="world">
        {clusters.map((c) => (
          <div
            key={c.key}
            className="clabel"
            data-folder={c.key || undefined}
            style={{ left: c.rect.x, top: c.rect.y, ['--hue' as string]: c.hue } as React.CSSProperties}
          >
            <b title={c.key ? 'Double-click to rename' : c.label}>{c.label.split('/').pop() || '/'}</b>
            <i>{c.count}</i>
          </div>
        ))}
        {vis.ids.map((id) => {
          const t = byId.get(id);
          return t ? <TileView key={id} t={t} lod={vis.lod} selected={selected.has(id)} register={register} /> : null;
        })}
      </div>
      <div ref={boxRef} className="marquee" />
      <div ref={ghostRef} className="ghost" />
    </div>
  );
}
