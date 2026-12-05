import fs from 'node:fs/promises';
import path from 'node:path';
import { stateDir } from '@/lib/scan';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

const file = path.join(stateDir, 'state.json');

export async function GET() {
  try {
    return new Response(await fs.readFile(file, 'utf8'), { headers: { 'Content-Type': 'application/json' } });
  } catch {
    return Response.json(null);
  }
}

export async function POST(req: Request) {
  const text = await req.text();
  if (text.length > 8_000_000) return new Response('too big', { status: 413 });
  try {
    JSON.parse(text);
  } catch {
    return new Response('bad json', { status: 400 });
  }
  await fs.mkdir(stateDir, { recursive: true });
  const tmp = `${file}.tmp`;
  await fs.writeFile(tmp, text);
  await fs.rename(tmp, file);
  return Response.json({ ok: true });
}
