import fs from 'node:fs/promises';
import path from 'node:path';
import crypto from 'node:crypto';
import sharp from 'sharp';
import { demoResponse } from '@/lib/demo';
import { resolveSafe, stateDir } from '@/lib/scan';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

const SIZES = [256, 640, 1280];
const LIMIT = 4; // parallel sharp jobs
const thumbDir = path.join(stateDir, 'thumbs');

let active = 0;
const waiting: Array<() => void> = [];
async function limited<T>(fn: () => Promise<T>): Promise<T> {
  if (active >= LIMIT) await new Promise<void>((r) => waiting.push(r));
  active++;
  try {
    return await fn();
  } finally {
    active--;
    waiting.shift()?.();
  }
}

const inflight = new Map<string, Promise<Buffer>>();

/** On-demand webp thumbnails, cached on disk in .canvas-board/thumbs. */
export async function GET(req: Request) {
  const sp = new URL(req.url).searchParams;
  const p = sp.get('p') ?? '';
  const demo = demoResponse(p);
  if (demo) return demo;
  const asked = Number(sp.get('w'));
  const width = SIZES.includes(asked) ? asked : 640;
  const abs = resolveSafe(p);
  if (!abs) return new Response('bad path', { status: 400 });
  const st = await fs.stat(abs).catch(() => null);
  if (!st?.isFile()) return new Response('not found', { status: 404 });

  const key = crypto.createHash('sha1').update(`${p}|${st.mtimeMs}|${st.size}|${width}`).digest('hex').slice(0, 24);
  const out = path.join(thumbDir, `${key}.webp`);
  const headers = { 'Content-Type': 'image/webp', 'Cache-Control': 'public, max-age=31536000, immutable' };

  try {
    return new Response(new Uint8Array(await fs.readFile(out)), { headers });
  } catch {
    /* not cached yet */
  }

  let job = inflight.get(key);
  if (!job) {
    job = limited(async () => {
      const buf = await sharp(abs, { failOn: 'none', limitInputPixels: false })
        .rotate()
        .resize({ width, withoutEnlargement: true })
        .webp({ quality: width <= 256 ? 70 : 80 })
        .toBuffer();
      await fs.mkdir(thumbDir, { recursive: true });
      await fs.writeFile(out, buf).catch(() => {});
      return buf;
    }).finally(() => inflight.delete(key));
    inflight.set(key, job);
  }
  try {
    return new Response(new Uint8Array(await job), { headers });
  } catch {
    // unsupported by sharp (e.g. some HEIC) -> fall back to the original
    return new Response(null, { status: 302, headers: { Location: `/api/file?p=${encodeURIComponent(p)}` } });
  }
}
