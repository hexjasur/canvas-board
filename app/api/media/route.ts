import path from 'node:path';
import config from '@/board.config';
import { getItems } from '@/lib/scan';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

export async function GET(req: Request) {
  const force = new URL(req.url).searchParams.get('refresh') === '1';
  const items = await getItems(force);
  return Response.json({ root: path.basename(config.root), count: items.length, items });
}
