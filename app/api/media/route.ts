import path from 'node:path';
import config from '@/board.config';
import { getItems } from '@/lib/scan';
import { DEMO_ITEMS, demoEnabled } from '@/lib/demo';

export const runtime = 'nodejs';
export const dynamic = 'force-dynamic';

export async function GET(req: Request) {
  const force = new URL(req.url).searchParams.get('refresh') === '1';
  const items = await getItems(force);
  if (!items.length) {
    if (!demoEnabled()) return Response.json({ root: path.basename(config.root), demo: false, count: 0, items: [] });
    return Response.json({ root: 'demo', demo: true, count: DEMO_ITEMS.length, items: DEMO_ITEMS });
  }
  return Response.json({ root: path.basename(config.root), demo: false, count: items.length, items });
}
