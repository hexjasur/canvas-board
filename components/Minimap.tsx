'use client';

import { useCallback, useEffect, useMemo, useRef } from 'react';
import type { CameraApi } from '@/lib/camera';
import { unionRects } from '@/lib/layout';
import type { TileData } from './Viewport';

const W = 220;
const H = 150;

export default function Minimap({ cam, tiles }: { cam: CameraApi; tiles: TileData[] }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const bounds = useMemo(() => unionRects(tiles.map((t) => t.rect)), [tiles]);
  const map = useRef({ s: 1, ox: 0, oy: 0, bx: 0, by: 0 });
  const raf = useRef(0);

  const draw = useCallback(() => {
    raf.current = 0;
    const cv = ref.current;
    if (!cv || !bounds) return;
    const dpr = window.devicePixelRatio || 1;
    if (cv.width !== W * dpr) {
      cv.width = W * dpr;
      cv.height = H * dpr;
    }
    const ctx = cv.getContext('2d')!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    const pad = 8;
    const s = Math.min((W - pad * 2) / bounds.w, (H - pad * 2) / bounds.h);
    const ox = (W - bounds.w * s) / 2;
    const oy = (H - bounds.h * s) / 2;
    map.current = { s, ox, oy, bx: bounds.x, by: bounds.y };
    for (const t of tiles) {
      ctx.fillStyle = `hsla(${t.hue} 55% 58% / ${t.active ? 0.9 : 0.15})`;
      ctx.fillRect(ox + (t.rect.x - bounds.x) * s, oy + (t.rect.y - bounds.y) * s, Math.max(1, t.rect.w * s), Math.max(1, t.rect.h * s));
    }
    const c = cam.get();
    const { w, h } = cam.viewSize();
    ctx.strokeStyle = '#d4ff3a';
    ctx.lineWidth = 1.5;
    ctx.strokeRect(ox + (-c.x / c.z - bounds.x) * s, oy + (-c.y / c.z - bounds.y) * s, (w / c.z) * s, (h / c.z) * s);
  }, [bounds, tiles, cam]);

  const schedule = useCallback(() => {
    if (!raf.current) raf.current = requestAnimationFrame(draw);
  }, [draw]);

  useEffect(() => {
    schedule();
    const un = cam.subscribe(schedule);
    return () => {
      un();
      cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [cam, schedule]);

  const jump = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const m = map.current;
    cam.centerOn((e.clientX - r.left - m.ox) / m.s + m.bx, (e.clientY - r.top - m.oy) / m.s + m.by);
  };

  if (!bounds) return null;
  return (
    <canvas
      ref={ref}
      className="minimap"
      style={{ width: W, height: H }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        jump(e);
      }}
      onPointerMove={(e) => {
        if (e.buttons) jump(e);
      }}
    />
  );
}
