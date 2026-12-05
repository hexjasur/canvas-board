import type { Camera, Rect } from './types';

export const MIN_Z = 0.02;
export const MAX_Z = 3;
export const INSET_TOP = 72; // tab bar height; fit-to-rect centres in the area below it

const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));

export type CameraApi = ReturnType<typeof createCamera>;

/**
 * The camera lives OUTSIDE React state on purpose: pan/zoom write straight to the DOM
 * (transform on the world div) so 60fps never triggers a React render.
 * Screen = world * z + (x, y).
 */
export function createCamera() {
  let vp: HTMLDivElement | null = null;
  let world: HTMLDivElement | null = null;
  const c: Camera = { x: 0, y: 0, z: 1 };
  let w = 1;
  let h = 1;
  let insetLeft = 0;
  const subs = new Set<(c: Camera) => void>();
  let flyRaf = 0;
  let flingRaf = 0;
  let zoomRaf = 0;
  let zt: { z: number; cx: number; cy: number } | null = null;

  function apply() {
    if (world) {
      world.style.transform = `translate3d(${c.x}px,${c.y}px,0) scale(${c.z})`;
      world.style.setProperty('--z', String(c.z));
      world.style.setProperty('--inv', String(clamp(0.9 / c.z, 1, 7)));
    }
    if (vp) {
      let s = 40 * c.z;
      while (s < 18) s *= 4;
      vp.style.setProperty('--gs', `${s}px`);
      vp.style.setProperty('--gx', `${c.x}px`);
      vp.style.setProperty('--gy', `${c.y}px`);
    }
    subs.forEach((f) => f(c));
  }

  function cancelMotion() {
    cancelAnimationFrame(flyRaf);
    cancelAnimationFrame(flingRaf);
    flyRaf = flingRaf = 0;
  }
  function stop() {
    cancelMotion();
    cancelAnimationFrame(zoomRaf);
    zoomRaf = 0;
    zt = null;
  }

  function zoomTo(cx: number, cy: number, z: number) {
    z = clamp(z, MIN_Z, MAX_Z);
    const wx = (cx - c.x) / c.z;
    const wy = (cy - c.y) / c.z;
    c.z = z;
    c.x = cx - wx * z;
    c.y = cy - wy * z;
    apply();
  }

  function zoomStep() {
    zoomRaf = 0;
    if (!zt) return;
    const nz = c.z + (zt.z - c.z) * 0.25;
    const done = Math.abs(nz - zt.z) / zt.z < 0.002;
    zoomTo(zt.cx, zt.cy, done ? zt.z : nz);
    if (done) zt = null;
    else zoomRaf = requestAnimationFrame(zoomStep);
  }

  const api = {
    setViewport(el: HTMLDivElement | null) {
      vp = el;
      if (el) {
        const r = el.getBoundingClientRect();
        w = r.width;
        h = r.height;
        apply();
      }
    },
    setWorld(el: HTMLDivElement | null) {
      world = el;
      apply();
    },
    /** px covered on the left by UI (sidebar) — fit() centres in what's left */
    setInsetLeft(px: number) {
      insetLeft = px;
    },
    resize(nw: number, nh: number) {
      w = nw;
      h = nh;
      subs.forEach((f) => f(c));
    },
    get: (): Camera => ({ ...c }),
    viewSize: () => ({ w, h }),
    subscribe(fn: (c: Camera) => void) {
      subs.add(fn);
      return () => {
        subs.delete(fn);
      };
    },
    /** client (mouse) coords -> world coords */
    toWorld(clientX: number, clientY: number) {
      const r = vp?.getBoundingClientRect();
      return { x: (clientX - (r?.left ?? 0) - c.x) / c.z, y: (clientY - (r?.top ?? 0) - c.y) / c.z };
    },
    stop,
    cancelMotion,
    set(n: Camera) {
      stop();
      c.x = n.x;
      c.y = n.y;
      c.z = clamp(n.z, MIN_Z, MAX_Z);
      apply();
    },
    panBy(dx: number, dy: number) {
      c.x += dx;
      c.y += dy;
      apply();
    },
    /** smooth wheel zoom about a screen point (viewport-relative px) */
    zoomSmooth(cx: number, cy: number, factor: number) {
      cancelMotion();
      const cur = zt?.z ?? c.z;
      zt = { z: clamp(cur * factor, MIN_Z, MAX_Z), cx, cy };
      if (!zoomRaf) zoomRaf = requestAnimationFrame(zoomStep);
    },
    zoomBy(factor: number) {
      api.zoomSmooth(w / 2, (h + INSET_TOP) / 2, factor);
    },
    /** camera that frames `r` in the area below the tab bar */
    fitCamera(r: Rect, pad = 90): Camera {
      const availH = h - INSET_TOP;
      const availW = w - insetLeft;
      const z = clamp(Math.min((availW - pad * 2) / r.w, (availH - pad * 2) / r.h), MIN_Z, 1.2);
      return { z, x: insetLeft + availW / 2 - (r.x + r.w / 2) * z, y: INSET_TOP + availH / 2 - (r.y + r.h / 2) * z };
    },
    fitRect(r: Rect, animate = true, pad = 90) {
      const t = api.fitCamera(r, pad);
      if (animate) api.flyTo(t);
      else api.set(t);
    },
    centerOn(wx: number, wy: number, animate = false) {
      const t = { z: c.z, x: w / 2 - wx * c.z, y: (h + INSET_TOP) / 2 - wy * c.z };
      if (animate) api.flyTo(t, 350);
      else api.set(t);
    },
    /** animated move; interpolates the focal point + log-zoom so it arcs nicely */
    flyTo(to: Camera, ms = 650) {
      stop();
      const from = { ...c };
      const t0 = performance.now();
      const fc = { x: (w / 2 - from.x) / from.z, y: (h / 2 - from.y) / from.z };
      const tc = { x: (w / 2 - to.x) / to.z, y: (h / 2 - to.y) / to.z };
      const step = (now: number) => {
        const t = Math.min(1, (now - t0) / ms);
        const e = 1 - Math.pow(1 - t, 3);
        const z = from.z * Math.pow(to.z / from.z, e);
        const cx = fc.x + (tc.x - fc.x) * e;
        const cy = fc.y + (tc.y - fc.y) * e;
        c.z = z;
        c.x = w / 2 - cx * z;
        c.y = h / 2 - cy * z;
        apply();
        flyRaf = t < 1 ? requestAnimationFrame(step) : 0;
      };
      flyRaf = requestAnimationFrame(step);
    },
    /** inertia after a pan release; vx/vy in px per 16.7ms frame */
    fling(vx: number, vy: number) {
      cancelMotion();
      let last = performance.now();
      const step = (now: number) => {
        const dt = Math.min(48, now - last);
        last = now;
        const k = Math.pow(0.94, dt / 16.7);
        vx *= k;
        vy *= k;
        c.x += vx * (dt / 16.7);
        c.y += vy * (dt / 16.7);
        apply();
        flingRaf = Math.hypot(vx, vy) > 0.08 ? requestAnimationFrame(step) : 0;
      };
      flingRaf = requestAnimationFrame(step);
    },
  };
  return api;
}
