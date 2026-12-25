'use client';

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { clamp } from '@/lib/layout';
import { usePoster } from '@/lib/posters';
import { useCachedThumbSrc } from '@/lib/thumbCache';
import { useSettings } from '@/lib/settings';
import type { MediaItem } from '@/lib/types';
import { subscribeThumbs, thumbUrl, thumbVersion } from '@/lib/urls';

/** On-screen flight pad for touch / mouse users: press and hold to move. */
function Pad({ keys }: { keys: React.RefObject<Set<string>> }) {
  const hold = (code: string) => ({
    onPointerDown: (e: React.PointerEvent) => {
      e.preventDefault();
      keys.current?.add(code);
    },
    onPointerUp: () => keys.current?.delete(code),
    onPointerLeave: () => keys.current?.delete(code),
    onPointerCancel: () => keys.current?.delete(code),
    onContextMenu: (e: React.MouseEvent) => e.preventDefault(),
  });
  return (
    <div className="dpad" aria-label="Camera controls">
      <span />
      <button title="Forward (W)" {...hold('KeyW')}>↑</button>
      <button title="Up (Space)" {...hold('Space')}>⤒</button>
      <button title="Left (A)" {...hold('KeyA')}>←</button>
      <button title="Back (S)" {...hold('KeyS')}>↓</button>
      <button title="Right (D)" {...hold('KeyD')}>→</button>
      <span />
      <button title="Down (Ctrl)" {...hold('ControlLeft')}>⤓</button>
      <button title="Faster (Shift)" className="fast" {...hold('ShiftLeft')}>
        ⇧
      </button>
      <span />
    </div>
  );
}

function Card3DImg({ item }: { item: MediaItem }) {
  useSyncExternalStore(subscribeThumbs, thumbVersion, thumbVersion);
  const src = useCachedThumbSrc(thumbUrl(item, 256));
  // eslint-disable-next-line @next/next/no-img-element
  return src ? <img src={src} alt="" draggable={false} /> : <div className="vph" />;
}

/** Videos and models in the gallery: a still only if one already exists (rendering one here would stutter). */
function Card3DStill({ item }: { item: MediaItem }) {
  const src = usePoster(item, true, false);
  // eslint-disable-next-line @next/next/no-img-element
  return src ? <img src={src} alt="" draggable={false} /> : <div className="vph"><span>{item.kind === 'video' ? '▶' : '◆'}</span></div>;
}

type Mode3D = 'sphere' | 'helix' | 'wall' | 'cloud';
const MODES: { id: Mode3D; label: string }[] = [
  { id: 'sphere', label: 'Sphere' },
  { id: 'helix', label: 'Helix' },
  { id: 'wall', label: 'Wall' },
  { id: 'cloud', label: 'Cloud' },
];
const P = 800; // CSS perspective px. Eye sits at z=P; we express camera as "e" = eye z relative to stage origin.

type Card = { item: MediaItem; w: number; h: number; t: string; z: number };
type Cfg = { cards: Card[]; e: number; eMin: number; eMax: number; ty: number; tyLim: number; rx: number; back: boolean };

const seeded = (i: number) => {
  const x = Math.sin(i * 127.1 + 311.7) * 43758.5453;
  return x - Math.floor(x);
};
function mulberry(a: number) {
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const ratio = (it: MediaItem) => clamp(it.w > 0 && it.h > 0 ? it.h / it.w : 0.75, 0.5, 1.8);
/** fit the card inside a `box`x`box` cell, keeping aspect (so neighbours never intersect) */
const fit = (it: MediaItem, box: number) => {
  const r = clamp(ratio(it), 0.66, 1.5);
  return r >= 1 ? { w: box / r, h: box } : { w: box, h: box * r };
};

function build(mode: Mode3D, list: MediaItem[]): Cfg {
  const n = list.length;
  const base = { ty: 0, tyLim: 0, rx: 0, back: false };
  if (mode === 'sphere') {
    const R = clamp(380 + n * 2.2, 560, 1100);
    const box = clamp(Math.sqrt((4 * Math.PI * R * R) / n) * 0.74, 60, 240);
    const cards = list.map((item, i) => {
      const lat = Math.asin(1 - (2 * (i + 0.5)) / n);
      const lon = i * 2.399963;
      return { item, ...fit(item, box), z: 0, t: `rotateY(${lon}rad) rotateX(${lat}rad) translateZ(${-R}px)` };
    });
    return { ...base, cards, e: R * 0.3, eMin: -R * 0.75, eMax: R * 0.7 };
  }
  if (mode === 'helix') {
    const k = 16;
    const box = 150;
    const R = (k * box * 1.12) / (2 * Math.PI);
    const rowH = box * 1.08;
    const cards = list.map((item, i) => {
      const y = (i / k - n / k / 2) * rowH;
      return { item, ...fit(item, box), z: 0, t: `rotateY(${(i * 360) / k}deg) translateY(${y}px) translateZ(${R}px)` };
    });
    return { ...base, cards, e: R * 3.4, eMin: R * 1.15, eMax: R * 6, rx: -6, tyLim: (n / k) * rowH * 0.5, back: true };
  }
  if (mode === 'wall') {
    const rows = Math.max(1, Math.round(Math.sqrt(n / 3.2)));
    const cols = Math.ceil(n / rows);
    const box = 170;
    const R = clamp((cols * box * 1.1) / (2 * Math.PI), 380, 1900);
    const rowH = box * 1.08;
    const cards = list.map((item, i) => {
      const r = Math.floor(i / cols);
      const c = i % cols;
      return { item, ...fit(item, box), z: 0, t: `rotateY(${((c + (r % 2) * 0.5) * 360) / cols}deg) translateY(${(r - (rows - 1) / 2) * rowH}px) translateZ(${-R}px)` };
    });
    return { ...base, cards, e: 0, eMin: -R * 0.6, eMax: R * 0.5, tyLim: (rows * rowH) / 2 };
  }
  const cards = list.map((item, i) => {
    const box = 150 + seeded(i) * 150;
    const x = (seeded(i * 3 + 1) - 0.5) * 2800;
    const y = (seeded(i * 3 + 2) - 0.5) * 1600;
    const z = -seeded(i * 3 + 3) * 8000;
    return { item, ...fit(item, box), z, t: `translate3d(${x}px,${y}px,${z}px)` };
  });
  return { ...base, cards, e: 700, eMin: -8000, eMax: 900 };
}

type Props = { items: MediaItem[]; blur: boolean; onOpen: (id: string) => void };

const gyroSupported = () =>
  typeof window !== 'undefined' && (('DeviceOrientationEvent' in window) || ('ondeviceorientation' in window));

export default function Gallery3D({ items, blur, onOpen }: Props) {
  const [mode, setMode] = useState<Mode3D>('sphere');
  const [count, setCount] = useState(180);
  const [seed, setSeed] = useState(1);
  const [auto, setAuto] = useState(true);
  const [gyro, setGyro] = useState(false);
  const [gyroOk, setGyroOk] = useState(false);
  useEffect(() => setGyroOk(gyroSupported()), []);

  const list = useMemo(() => {
    if (items.length <= count) return items;
    const rnd = mulberry(seed * 9973);
    const idx = items.map((_, i) => i);
    for (let i = idx.length - 1; i > 0; i--) {
      const j = Math.floor(rnd() * (i + 1));
      [idx[i], idx[j]] = [idx[j], idx[i]];
    }
    return idx.slice(0, count).map((i) => items[i]);
  }, [items, count, seed]);

  const cfg = useMemo(() => build(mode, list), [mode, list]);

  const scene = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const fogRef = useRef<HTMLDivElement>(null);
  const cardEls = useRef<(HTMLDivElement | null)[]>([]);
  const st = useRef({ rx: 0, ry: 0, x: 0, ty: 0, e: 0, eT: 0, vry: 0, drag: false, moved: 0, px: 0, py: 0, mx: 0, my: 0 });
  const keys = useRef(new Set<string>());
  const autoRef = useRef(auto);
  autoRef.current = auto;
  const cfgRef = useRef(cfg);
  cfgRef.current = cfg;
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const gyroRef = useRef(gyro);
  gyroRef.current = gyro;
  const settings = useSettings();
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  // reset camera when the arrangement changes
  useEffect(() => {
    const s = st.current;
    s.rx = cfg.rx;
    s.ry = 0;
    s.x = 0;
    s.ty = 0;
    s.e = s.eT = cfg.e;
    s.vry = 0;
  }, [cfg]);

  // render loop writes straight to the DOM
  useEffect(() => {
    let raf = 0;
    let previousTime = 0;
    const tick = (time: number) => {
      const s = st.current;
      const c = cfgRef.current;
      const cloud = modeRef.current === 'cloud';
      const step = previousTime ? Math.min(time - previousTime, 50) * 0.54 : 0;
      previousTime = time;
      s.e += (s.eT - s.e) * 0.12;
      {
        const pressed = keys.current;
        const prefs = settingsRef.current;
        const fast = pressed.has('ShiftLeft') || pressed.has('ShiftRight') ? 2.6 : 1;
        const sp = step * prefs.moveSpeed * fast;
        if (sp) {
          if (pressed.has('KeyA')) s.x = clamp(s.x - sp, -2400, 2400);
          if (pressed.has('KeyD')) s.x = clamp(s.x + sp, -2400, 2400);
          if (pressed.has('KeyW')) s.eT = clamp(s.eT - sp, c.eMin, c.eMax);
          if (pressed.has('KeyS')) s.eT = clamp(s.eT + sp, c.eMin, c.eMax);
          // Space rises, Ctrl sinks: the stage moves the other way, so the view climbs/drops
          if (pressed.has('Space')) s.ty = clamp(s.ty + sp, -2400, 2400);
          if (pressed.has('ControlLeft') || pressed.has('ControlRight')) s.ty = clamp(s.ty - sp, -2400, 2400);
        }
      }
      if (!s.drag) {
        if (!cloud) {
          if (autoRef.current && Math.abs(s.vry) < 0.02) s.ry += 0.08;
          s.ry += s.vry;
          s.vry *= 0.95;
        }
      }
      let rx = s.rx;
      let ry = s.ry;
      if (cloud) {
        ry = s.mx * 14 + s.ry;
        rx = -s.my * 10 + s.rx;
      } else if (gyroRef.current) {
        // tilt the phone to look around, same feel as the cloud's mouse-look
        ry = s.ry + s.mx * 20;
        rx = clamp(s.rx - s.my * 16, -80, 80);
      }
      if (stage.current) stage.current.style.transform = `translate3d(${-s.x}px,${s.ty}px,${P - s.e}px) rotateX(${rx}deg) rotateY(${ry}deg)`;
      if (cloud) {
        const els = cardEls.current;
        for (let i = 0; i < c.cards.length; i++) {
          const el = els[i];
          if (!el) continue;
          const d = s.e - c.cards[i].z;
          const op = d < 40 ? 0 : d < 300 ? (d - 40) / 260 : Math.max(0, 1 - (d - 300) / 5200);
          el.style.opacity = op.toFixed(3);
          el.style.visibility = op <= 0.01 ? 'hidden' : 'visible';
          // fog: things far from the camera desaturate and darken instead of just vanishing
          const fogAmt = clamp(Math.abs(d) / 3400, 0, 1);
          el.style.filter = fogAmt > 0.02 ? `brightness(${(1 - fogAmt * 0.55).toFixed(2)}) saturate(${(1 - fogAmt * 0.45).toFixed(2)})` : '';
        }
      }
      if (fogRef.current) {
        // atmospheric vignette that thickens the further the camera sits from the
        // arrangement's natural resting distance — a cheap, mode-agnostic depth cue
        const range = c.eMax - c.eMin || 1;
        const t = clamp((s.e - c.eMin) / range, 0, 1);
        const amt = 0.12 + 0.34 * Math.abs(t - 0.5) * 2;
        fogRef.current.style.opacity = String(clamp(amt, 0.1, 0.55));
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  useEffect(() => {
    keys.current.clear();
    const CODES = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'Space', 'ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight']);
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing = !!target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable || target.tagName === 'SELECT');
      if (typing || e.altKey || e.metaKey || !CODES.has(e.code)) return;
      // the modifier keys themselves are fine; other letters with Ctrl are shortcuts
      if (e.ctrlKey && !e.code.startsWith('Control')) return;
      e.preventDefault();
      keys.current.add(e.code);
    };
    const onKeyUp = (e: KeyboardEvent) => keys.current.delete(e.code);
    const clearKeys = () => keys.current.clear();
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', clearKeys);
    return () => {
      keys.current.clear();
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', clearKeys);
    };
  }, []);

  // reset opacity/fog when leaving cloud
  useEffect(() => {
    if (mode !== 'cloud') cardEls.current.forEach((el) => el && ((el.style.opacity = ''), (el.style.visibility = ''), (el.style.filter = '')));
  }, [mode, cfg]);

  // phone/tablet gyroscope look: tilt the device to look around instead of dragging
  useEffect(() => {
    if (!gyro) return;
    const onOrient = (e: DeviceOrientationEvent) => {
      const s = st.current;
      const beta = e.beta ?? 0; // front-back tilt, roughly -180..180
      const gamma = e.gamma ?? 0; // left-right tilt, roughly -90..90
      s.mx = clamp(gamma / 45, -1, 1);
      s.my = clamp((beta - 45) / 45, -1, 1);
    };
    window.addEventListener('deviceorientation', onOrient);
    return () => window.removeEventListener('deviceorientation', onOrient);
  }, [gyro]);

  const toggleGyro = useCallback(async () => {
    if (gyro) {
      setGyro(false);
      return;
    }
    const DOE = (window as unknown as { DeviceOrientationEvent?: { requestPermission?: () => Promise<string> } }).DeviceOrientationEvent;
    if (DOE?.requestPermission) {
      try {
        if ((await DOE.requestPermission()) !== 'granted') return;
      } catch {
        return;
      }
    }
    setGyro(true);
  }, [gyro]);

  // wheel to fly
  useEffect(() => {
    const el = scene.current!;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const c = cfgRef.current;
      const s = st.current;
      const range = c.eMax - c.eMin;
      s.eT = clamp(s.eT + e.deltaY * range * 0.0009, c.eMin, c.eMax);
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  const onDown = (e: React.PointerEvent) => {
    const s = st.current;
    s.drag = true;
    s.moved = 0;
    s.px = e.clientX;
    s.py = e.clientY;
    s.vry = 0;
    scene.current!.setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent) => {
    const s = st.current;
    const r = scene.current!.getBoundingClientRect();
    s.mx = (e.clientX - r.left) / r.width - 0.5;
    s.my = (e.clientY - r.top) / r.height - 0.5;
    if (!s.drag) return;
    const dx = e.clientX - s.px;
    const dy = e.clientY - s.py;
    s.px = e.clientX;
    s.py = e.clientY;
    s.moved += Math.abs(dx) + Math.abs(dy);
    const m = modeRef.current;
    const c = cfgRef.current;
    const prefs = settingsRef.current;
    const kx = prefs.mouseSens * (prefs.invertX ? -1 : 1);
    const ky = prefs.mouseSens * (prefs.invertY ? -1 : 1);
    s.ry += dx * 0.25 * kx;
    s.vry = dx * 0.12 * kx;
    if (m === 'sphere' || m === 'cloud') s.rx = clamp(s.rx - dy * 0.25 * ky, -80, 80);
    else s.ty = clamp(s.ty + dy * ky, -c.tyLim, c.tyLim);
  };
  const onUp = (e: React.PointerEvent) => {
    st.current.drag = false;
    try {
      scene.current!.releasePointerCapture(e.pointerId);
    } catch {
      /* noop */
    }
  };

  return (
    <div className={`g3d${blur ? ' blur' : ''}`}>
      <div ref={scene} className="scene" onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp} onContextMenu={(e) => e.preventDefault()}>
        <div ref={stage} className="stage">
          {cfg.cards.map((c, i) => (
            <div
              key={`${mode}:${c.item.id}`}
              ref={(el) => {
                cardEls.current[i] = el;
              }}
              className={`c3${cfg.back ? ' nb' : ''}`}
              style={{ width: c.w, height: c.h, marginLeft: -c.w / 2, marginTop: -c.h / 2, transform: c.t }}
            >
              <div
                className="c3in"
                onClick={() => {
                  if (st.current.moved < 6) onOpen(c.item.id);
                }}
              >
                {c.item.kind === 'image' ? <Card3DImg item={c.item} /> : <Card3DStill item={c.item} />}
              </div>
            </div>
          ))}
        </div>
        <div ref={fogRef} className="fog" />
      </div>
      <Pad keys={keys} />
      <div className="g3bar">
        {MODES.map((m) => (
          <button key={m.id} className={mode === m.id ? 'on' : ''} onClick={() => setMode(m.id)}>
            {m.label}
          </button>
        ))}
        <span className="sep" />
        <select value={count} onChange={(e) => setCount(Number(e.target.value))}>
          {[60, 120, 180, 260, 400].map((n) => (
            <option key={n} value={n}>
              {n} items
            </option>
          ))}
        </select>
        <button onClick={() => setSeed((s) => s + 1)} title="Pick a different random set">
          Shuffle
        </button>
        <button className={auto ? 'on' : ''} onClick={() => setAuto((a) => !a)}>
          Auto-rotate
        </button>
        {gyroOk && (
          <button className={gyro ? 'on' : ''} onClick={() => void toggleGyro()} title="Tilt your device to look around">
            Gyro
          </button>
        )}
        <span className="hint">
          {list.length}/{items.length} · drag to look · wheel to fly · WASD move · Space ↑ · Ctrl ↓ · Shift fast · click to open
        </span>
      </div>
    </div>
  );
}
