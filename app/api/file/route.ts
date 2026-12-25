import fs from 'node:fs/promises';
import { createReadStream } from 'node:fs';
import path from 'node:path';
import { Readable } from 'node:stream';
import { demoResponse } from '@/lib/demo';
import { resolveSafe } from '@/lib/scan';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

const MIME: Record<string, string> = {
  '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.png': 'image/png', '.webp': 'image/webp',
  '.gif': 'image/gif', '.avif': 'image/avif', '.bmp': 'image/bmp', '.svg': 'image/svg+xml',
  '.tif': 'image/tiff', '.tiff': 'image/tiff',
  '.mp4': 'video/mp4', '.m4v': 'video/mp4', '.webm': 'video/webm', '.mov': 'video/quicktime',
  '.mkv': 'video/x-matroska', '.ogv': 'video/ogg',
  '.glb': 'model/gltf-binary',
};

/** Streams the original file with HTTP Range support (needed for video seeking). */
export async function GET(req: Request) {
  const p = new URL(req.url).searchParams.get('p') ?? '';
  const demo = demoResponse(p);
  if (demo) return demo;
  const abs = resolveSafe(p);
  if (!abs) return new Response('bad path', { status: 400 });
  const st = await fs.stat(abs).catch(() => null);
  if (!st?.isFile()) return new Response('not found', { status: 404 });

  const type = MIME[path.extname(abs).toLowerCase()] ?? 'application/octet-stream';
  const headers: Record<string, string> = {
    'Content-Type': type,
    'Accept-Ranges': 'bytes',
    'Cache-Control': 'private, max-age=3600',
  };
  let start = 0;
  let end = st.size - 1;
  let status = 200;
  const range = req.headers.get('range');
  if (range) {
    const m = /bytes=(\d*)-(\d*)/.exec(range);
    if (m) {
      if (m[1] === '' && m[2] !== '') {
        start = Math.max(0, st.size - Number(m[2]));
      } else {
        start = m[1] ? Number(m[1]) : 0;
        if (m[2]) end = Math.min(end, Number(m[2]));
      }
      if (start > end || start >= st.size) {
        return new Response(null, { status: 416, headers: { 'Content-Range': `bytes */${st.size}` } });
      }
      status = 206;
      headers['Content-Range'] = `bytes ${start}-${end}/${st.size}`;
    }
  }
  headers['Content-Length'] = String(end - start + 1);
  const stream = createReadStream(abs, { start, end });
  return new Response(Readable.toWeb(stream) as ReadableStream, { status, headers });
}
