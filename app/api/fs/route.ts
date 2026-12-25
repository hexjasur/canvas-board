import fs from 'node:fs/promises';
import path from 'node:path';
import config from '@/board.config';
import { stateDir } from '@/lib/scan';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

const MEDIA = new Set([...config.imageExt, ...config.videoExt, ...config.modelExt].map((e) => e.toLowerCase()));

/** Root-relative id -> absolute path, only if it is strictly inside the media root. */
function absFor(rel: string): string | null {
  if (!rel || rel.includes('\0') || rel.includes('\\')) return null;
  const abs = path.resolve(config.root, rel);
  const r = path.relative(config.root, abs);
  if (r === '' || r.split(path.sep)[0] === '..' || path.isAbsolute(r)) return null;
  return abs;
}

function cleanName(name: unknown): string | null {
  if (typeof name !== 'string') return null;
  const n = name.trim();
  if (!n || n === '.' || n === '..' || n.length > 240 || /[\\/\0]/.test(n)) return null;
  return n;
}

/** Like `absFor`, but "" means the root itself — a valid move destination, unlike an item id. */
function destDirFor(rel: string): string | null {
  if (rel.includes('\0') || rel.includes('\\')) return null;
  if (rel === '') return config.root;
  const abs = path.resolve(config.root, rel);
  const r = path.relative(config.root, abs);
  if (r.split(path.sep)[0] === '..' || path.isAbsolute(r)) return null;
  return abs;
}

const err = (status: number, msg: string) => new Response(msg, { status });

/**
 * Moves a file or folder to the board's trash folder (<stateDir>/trash), so
 * it can be recovered by hand. A file must be a media file; any folder
 * (strictly inside the root — absFor already refused the root itself) goes
 * whole, with everything it contains.
 */
async function trash(abs: string) {
  const st = await fs.stat(abs).catch(() => null);
  if (!st) return err(404, 'not found');
  if (st.isFile() && !MEDIA.has(path.extname(abs).toLowerCase())) return err(400, 'not a media file');
  if (!st.isFile() && !st.isDirectory()) return err(400, 'not a file or folder');
  const dir = path.join(stateDir, 'trash');
  await fs.mkdir(dir, { recursive: true });
  const dest = path.join(dir, `${Date.now()}-${path.basename(abs)}`);
  try {
    await fs.rename(abs, dest);
  } catch {
    // different device (e.g. Docker volume) -> copy then remove
    if (st.isDirectory()) {
      await fs.cp(abs, dest, { recursive: true });
      await fs.rm(abs, { recursive: true, force: true });
    } else {
      await fs.copyFile(abs, dest);
      await fs.unlink(abs);
    }
  }
  return Response.json({ ok: true });
}

/** Renames a file or folder inside the root. Returns the new root-relative id. */
async function rename(rel: string, abs: string, newName: string) {
  const st = await fs.stat(abs).catch(() => null);
  if (!st) return err(404, 'not found');
  if (st.isFile() && !MEDIA.has(path.extname(abs).toLowerCase())) return err(400, 'not a media file');
  const target = path.join(path.dirname(abs), newName);
  if (await fs.stat(target).then(() => true, () => false)) return err(409, 'A file or folder with this name already exists.');
  await fs.rename(abs, target);
  const newRel = path.relative(config.root, target).split(path.sep).join('/');
  return Response.json({ ok: true, id: newRel });
}

/** Moves a file or folder into another folder in the root. Returns the new root-relative id. */
async function move(rel: string, abs: string, destFolder: string) {
  const st = await fs.stat(abs).catch(() => null);
  if (!st) return err(404, 'not found');
  if (st.isFile() && !MEDIA.has(path.extname(abs).toLowerCase())) return err(400, 'not a media file');
  const destDir = destDirFor(destFolder);
  if (destDir === null) return err(400, 'bad destination');
  const destOk = destDir === config.root || (await fs.stat(destDir).then((s) => s.isDirectory(), () => false));
  if (!destOk) return err(400, 'Destination is not a folder.');
  if (st.isDirectory()) {
    const rel2 = path.relative(abs, destDir);
    if (rel2 === '' || (!rel2.startsWith('..') && !path.isAbsolute(rel2))) return err(400, "Can't move a folder into itself.");
  }
  const target = path.join(destDir, path.basename(abs));
  if (target === abs) return Response.json({ ok: true, id: rel }); // already there
  if (await fs.stat(target).then(() => true, () => false)) return err(409, 'A file or folder with this name already exists.');
  try {
    await fs.rename(abs, target);
  } catch {
    if (st.isDirectory()) {
      await fs.cp(abs, target, { recursive: true });
      await fs.rm(abs, { recursive: true, force: true });
    } else {
      await fs.copyFile(abs, target);
      await fs.unlink(abs);
    }
  }
  const newRel = path.relative(config.root, target).split(path.sep).join('/');
  return Response.json({ ok: true, id: newRel });
}

export async function POST(req: Request) {
  let body: { op?: string; id?: string; newName?: unknown; destFolder?: unknown };
  try {
    body = await req.json();
  } catch {
    return err(400, 'bad json');
  }
  const abs = absFor(String(body.id ?? ''));
  if (!abs) return err(400, 'bad path');
  if (body.op === 'trash') return trash(abs);
  if (body.op === 'rename') {
    const name = cleanName(body.newName);
    if (!name) return err(400, 'Invalid name.');
    return rename(String(body.id), abs, name);
  }
  if (body.op === 'move') {
    if (typeof body.destFolder !== 'string') return err(400, 'bad destination');
    return move(String(body.id), abs, body.destFolder);
  }
  return err(400, 'unknown op');
}
