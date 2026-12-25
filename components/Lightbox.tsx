'use client';

import dynamic from 'next/dynamic';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { MediaItem } from '@/lib/types';
import { fileUrl } from '@/lib/urls';

// three.js is downloaded the first time a model is opened, not before
const ModelViewer = dynamic(() => import('./ModelViewer'), { ssr: false, loading: () => <div className="mvmsg">Loading viewer…</div> });

const fmtSize = (b: number) => (b > 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.round(b / 1e3)} KB`);
const fmtDate = (ms: number) => {
  if (!ms) return '';
  try {
    return new Date(ms).toLocaleString(undefined, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  } catch {
    return '';
  }
};

const MIN_ZOOM = 1;
const MAX_ZOOM = 6;

type ZoomState = { z: number; x: number; y: number; drag: boolean; px: number; py: number };

export default function Lightbox({
  list,
  index,
  onIndex,
  onClose,
}: {
  list: MediaItem[];
  index: number;
  onIndex: (i: number) => void;
  onClose: () => void;
}) {
  const it = list[index];
  const rootRef = useRef<HTMLDivElement>(null);
  const mediaRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);

  const [info, setInfo] = useState(true);
  const [fs, setFs] = useState(false);
  const [copied, setCopied] = useState(false);
  const [amb, setAmb] = useState('#0a0a0c');

  // zoom/pan lives outside React state (same pattern as the board camera): we only
  // bump a counter to re-render, so dragging never fights React's own scheduling.
  const zs = useRef<ZoomState>({ z: 1, x: 0, y: 0, drag: false, px: 0, py: 0 });
  const [, bump] = useState(0);
  const force = () => bump((n) => n + 1);

  useEffect(() => {
    zs.current = { z: 1, x: 0, y: 0, drag: false, px: 0, py: 0 };
    setAmb('#0a0a0c');
    force();
  }, [it?.id]);

  /** sample a tiny canvas off the loaded image for an ambient backdrop colour */
  const sampleAmbient = useCallback(() => {
    const img = imgRef.current;
    if (!img) return;
    try {
      const c = document.createElement('canvas');
      c.width = 24;
      c.height = 24;
      const ctx = c.getContext('2d', { willReadFrequently: true });
      if (!ctx) return;
      ctx.drawImage(img, 0, 0, 24, 24);
      const { data } = ctx.getImageData(0, 0, 24, 24);
      let r = 0, g = 0, b = 0, n = 0;
      for (let i = 0; i < data.length; i += 4) {
        r += data[i]; g += data[i + 1]; b += data[i + 2]; n++;
      }
      if (!n) return;
      setAmb(`rgb(${Math.round(r / n)} ${Math.round(g / n)} ${Math.round(b / n)})`);
    } catch {
      /* canvas tainted by a cross-origin source (e.g. desktop asset protocol) — keep default */
    }
  }, []);

  const toggleFullscreen = useCallback(() => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void rootRef.current?.requestFullscreen().catch(() => {});
  }, []);

  const copyPath = useCallback(async () => {
    if (!it) return;
    const p = it.folder ? `${it.folder}/${it.name}` : it.name;
    try {
      await navigator.clipboard.writeText(p);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      /* clipboard unavailable */
    }
  }, [it]);

  const resetZoom = useCallback(() => {
    zs.current.z = 1;
    zs.current.x = 0;
    zs.current.y = 0;
    force();
  }, []);

  useEffect(() => {
    const onFsChange = () => setFs(!!document.fullscreenElement);
    document.addEventListener('fullscreenchange', onFsChange);
    return () => document.removeEventListener('fullscreenchange', onFsChange);
  }, []);

  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if (e.key === 'ArrowRight') onIndex((index + 1) % list.length);
      else if (e.key === 'ArrowLeft') onIndex((index - 1 + list.length) % list.length);
      else if (e.key === 'i' || e.key === 'I') setInfo((v) => !v);
      else if (e.key === 'f' || e.key === 'F') toggleFullscreen();
      else if (e.key === '0') resetZoom();
    };
    window.addEventListener('keydown', kd);
    return () => window.removeEventListener('keydown', kd);
  }, [index, list.length, onIndex, toggleFullscreen, resetZoom]);

  // native (non-passive) wheel listener — React's onWheel is passive by default,
  // which would make preventDefault() here a no-op (and log a console warning)
  useEffect(() => {
    const el = mediaRef.current;
    if (!el || it?.kind !== 'image') return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const s = zs.current;
      const nz = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, s.z * Math.exp(-e.deltaY * 0.0016)));
      s.z = nz;
      if (nz <= MIN_ZOOM + 0.001) {
        s.x = 0;
        s.y = 0;
      }
      force();
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [it?.id, it?.kind]);

  const onPointerDown = (e: React.PointerEvent) => {
    const s = zs.current;
    if (s.z <= 1) return;
    s.drag = true;
    s.px = e.clientX;
    s.py = e.clientY;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const s = zs.current;
    if (!s.drag) return;
    s.x += e.clientX - s.px;
    s.y += e.clientY - s.py;
    s.px = e.clientX;
    s.py = e.clientY;
    force();
  };
  const onPointerUp = () => {
    zs.current.drag = false;
  };
  const onDblClick = () => {
    const s = zs.current;
    s.z = s.z > 1 ? 1 : 2.4;
    s.x = 0;
    s.y = 0;
    force();
  };

  if (!it) return null;
  const z = zs.current;

  return (
    <div ref={rootRef} className="lightbox" style={{ ['--amb' as string]: amb } as React.CSSProperties} onClick={onClose}>
      <div className="lbamb" />
      <div
        ref={mediaRef}
        className="lbmedia"
        onClick={(e) => e.stopPropagation()}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onDoubleClick={onDblClick}
      >
        {it.kind === 'image' ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img
            ref={imgRef}
            key={it.id}
            src={fileUrl(it)}
            alt={it.name}
            crossOrigin="anonymous"
            onLoad={sampleAmbient}
            style={{
              transform: `translate(${z.x}px, ${z.y}px) scale(${z.z})`,
              cursor: z.z > 1 ? (z.drag ? 'grabbing' : 'grab') : 'zoom-in',
            }}
          />
        ) : it.kind === 'model' ? (
          <ModelViewer key={it.id} item={it} />
        ) : (
          <video key={it.id} src={fileUrl(it)} controls autoPlay loop />
        )}
      </div>

      <button className="lbnav l" onClick={(e) => { e.stopPropagation(); onIndex((index - 1 + list.length) % list.length); }}>‹</button>
      <button className="lbnav r" onClick={(e) => { e.stopPropagation(); onIndex((index + 1) % list.length); }}>›</button>

      <div className="lbtop" onClick={(e) => e.stopPropagation()}>
        <button className={`lbico${copied ? ' on' : ''}`} title="Copy path" onClick={() => void copyPath()}>
          {copied ? '✓' : '⧉'}
        </button>
        <button className={`lbico${info ? ' on' : ''}`} title="Info (I)" onClick={() => setInfo((v) => !v)}>
          ⓘ
        </button>
        <button className={`lbico${fs ? ' on' : ''}`} title="Fullscreen (F)" onClick={toggleFullscreen}>
          {fs ? '⤡' : '⤢'}
        </button>
        <button className="lbico" title="Close (Esc)" onClick={onClose}>
          ✕
        </button>
      </div>

      {info && (
        <div className="lbinfo" onClick={(e) => e.stopPropagation()}>
          <b title={it.folder ? `${it.folder}/${it.name}` : it.name}>{it.name}</b>
          <span>{it.folder || '/'}</span>
          <span>
            {it.w && it.kind !== 'model' ? `${it.w}×${it.h} · ` : ''}
            {fmtSize(it.size)}
            {it.mtime ? ` · ${fmtDate(it.mtime)}` : ''} · {index + 1}/{list.length}
            {z.z > 1 ? ` · ${Math.round(z.z * 100)}%` : ''}
          </span>
        </div>
      )}
    </div>
  );
}
