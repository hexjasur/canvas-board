import type { MediaItem } from './types';

/**
 * Demo mode: when the media root contains no images at all (fresh clone, empty hosted
 * container), the board fills itself with generated gradient "template" tiles so it
 * never looks empty. They are plain SVGs served by /api/thumb and /api/file; nothing
 * is written to disk. As soon as real media shows up under MEDIA_ROOT, demo mode
 * switches itself off.
 */
export const DEMO_PREFIX = '__demo__/';

/** Website / Docker: on by default. Desktop app sets CANVAS_DEMO=off and asks for a folder instead. */
export const demoEnabled = () => process.env.CANVAS_DEMO !== 'off';

const THEMES = [
  { name: 'Aurora', n: 26, hues: [150, 190, 270] },
  { name: 'Dusk', n: 22, hues: [330, 20, 265] },
  { name: 'Neon', n: 20, hues: [75, 300, 190] },
  { name: 'Ocean', n: 18, hues: [200, 220, 170] },
  { name: 'Ember', n: 14, hues: [10, 35, 345] },
];
const SIZES: [number, number][] = [
  [800, 1000], [800, 600], [800, 800], [600, 900], [900, 600], [800, 1200], [1000, 700],
];

function hash(s: string) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}
function rng(seed: number) {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const DEMO_ITEMS: MediaItem[] = THEMES.flatMap((th) =>
  Array.from({ length: th.n }, (_, i) => {
    const [w, h] = SIZES[hash(`${th.name}${i}`) % SIZES.length];
    const name = `${th.name.toLowerCase()}-${String(i + 1).padStart(2, '0')}.svg`;
    return {
      id: `${DEMO_PREFIX}${th.name}/${name}`,
      name,
      folder: th.name,
      kind: 'image' as const,
      w,
      h,
      mtime: 1735689600000 - i * 86400000,
      size: 2048,
    };
  }),
);
const BY_ID = new Map(DEMO_ITEMS.map((i) => [i.id, i]));

/** Deterministic SVG for a demo id (null if the id is not a demo tile). */
export function demoSvg(id: string): string | null {
  const it = BY_ID.get(id);
  if (!it) return null;
  const th = THEMES.find((t) => t.name === it.folder)!;
  const r = rng(hash(id));
  const { w, h } = it;
  const m = Math.min(w, h);
  const h1 = Math.round(th.hues[Math.floor(r() * th.hues.length)] + r() * 30 - 15);
  const h2 = Math.round(h1 + 40 + r() * 70);
  const ang = Math.round(r() * 360);
  const kind = Math.floor(r() * 6);
  const num = id.slice(id.lastIndexOf('-') + 1, id.lastIndexOf('.'));
  const rx = () => (0.15 + r() * 0.7) * w;
  const ry = () => (0.15 + r() * 0.7) * h;

  let art = '';
  let defs = '';
  if (kind === 0) {
    for (let i = 0; i < 3; i++) {
      const rad = m * (0.3 + r() * 0.35);
      defs += `<radialGradient id="o${i}"><stop offset="0" stop-color="#fff" stop-opacity=".42"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>`;
      art += `<circle cx="${rx().toFixed(0)}" cy="${ry().toFixed(0)}" r="${rad.toFixed(0)}" fill="url(#o${i})"/>`;
    }
  } else if (kind === 1) {
    const cx = rx();
    const cy = ry();
    for (let i = 1; i <= 7; i++) art += `<circle cx="${cx.toFixed(0)}" cy="${cy.toFixed(0)}" r="${(i * m * 0.1).toFixed(0)}" fill="none" stroke="#fff" stroke-opacity="${(0.34 - i * 0.04).toFixed(2)}" stroke-width="${Math.max(2, m * 0.006).toFixed(1)}"/>`;
  } else if (kind === 2) {
    defs += `<pattern id="p" width="${(m * 0.07).toFixed(0)}" height="${(m * 0.07).toFixed(0)}" patternUnits="userSpaceOnUse" patternTransform="rotate(${30 + Math.round(r() * 30)})"><rect width="${(m * 0.025).toFixed(0)}" height="${(m * 0.07).toFixed(0)}" fill="#fff" fill-opacity=".13"/></pattern>`;
    art += `<rect width="${w}" height="${h}" fill="url(#p)"/>`;
  } else if (kind === 3) {
    defs += `<pattern id="p" width="${(m * 0.05).toFixed(0)}" height="${(m * 0.05).toFixed(0)}" patternUnits="userSpaceOnUse"><circle cx="${(m * 0.025).toFixed(1)}" cy="${(m * 0.025).toFixed(1)}" r="${(m * 0.006).toFixed(1)}" fill="#fff" fill-opacity=".3"/></pattern>`;
    art += `<rect width="${w}" height="${h}" fill="url(#p)"/>`;
  } else if (kind === 4) {
    for (let i = 0; i < 6; i++) {
      const y = h * (0.2 + i * 0.12);
      const a = h * (0.05 + r() * 0.08);
      art += `<path d="M0 ${y.toFixed(0)} C ${(w * 0.25).toFixed(0)} ${(y - a).toFixed(0)}, ${(w * 0.75).toFixed(0)} ${(y + a).toFixed(0)}, ${w} ${y.toFixed(0)}" fill="none" stroke="#fff" stroke-opacity="${(0.12 + i * 0.04).toFixed(2)}" stroke-width="${Math.max(2, m * 0.007).toFixed(1)}"/>`;
    }
  } else {
    for (let i = 0; i < 3; i++) {
      const s = m * (0.25 + r() * 0.3);
      art += `<rect x="${(rx() - s / 2).toFixed(0)}" y="${(ry() - s / 2).toFixed(0)}" width="${s.toFixed(0)}" height="${s.toFixed(0)}" rx="${(s * 0.18).toFixed(0)}" fill="#fff" fill-opacity="${(0.08 + r() * 0.1).toFixed(2)}" transform="rotate(${Math.round(r() * 60 - 30)} ${(w / 2).toFixed(0)} ${(h / 2).toFixed(0)})"/>`;
    }
  }

  const fs = Math.round(w * 0.045);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="g" gradientTransform="rotate(${ang} .5 .5)"><stop offset="0" stop-color="hsl(${h1} 78% 58%)"/><stop offset="1" stop-color="hsl(${h2} 72% 24%)"/></linearGradient><linearGradient id="v" x1="0" y1=".55" x2="0" y2="1"><stop offset="0" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".4"/></linearGradient>${defs}</defs><rect width="${w}" height="${h}" fill="url(#g)"/>${art}<rect width="${w}" height="${h}" fill="url(#v)"/><text x="${fs}" y="${h - fs}" font-family="ui-monospace,Menlo,Consolas,monospace" font-size="${fs}" fill="#fff" fill-opacity=".88">${it.folder.toLowerCase()} · ${num}</text></svg>`;
}

export function demoResponse(id: string): Response | null {
  const svg = demoSvg(id);
  if (!svg) return null;
  return new Response(svg, { headers: { 'Content-Type': 'image/svg+xml', 'Cache-Control': 'public, max-age=31536000, immutable' } });
}
