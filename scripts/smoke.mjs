// Smoke test used by CI and `npm run smoke`. Expects a running server (default http://localhost:3000)
// started with an EMPTY media root, so the demo templates are what gets served.
const base = process.env.BASE_URL ?? 'http://localhost:3000';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;
const check = (name, ok, extra = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${extra ? `  (${extra})` : ''}`);
  if (!ok) failed++;
};

// wait for the server
let up = false;
for (let i = 0; i < 60 && !up; i++) {
  try {
    up = (await fetch(`${base}/api/health`)).ok;
  } catch {
    await sleep(1000);
  }
}
if (!up) {
  console.error(`server did not come up at ${base}`);
  process.exit(1);
}

const health = await (await fetch(`${base}/api/health`)).json();
check('GET /api/health', health.ok === true && health.service === 'canvas-board');

const page = await fetch(base);
const html = await page.text();
check('GET / serves the app', page.status === 200 && html.includes('<html'));

const media = await (await fetch(`${base}/api/media`)).json();
check('GET /api/media returns items', Array.isArray(media.items) && media.items.length > 0, `${media.items?.length} items, demo=${media.demo}`);

const first = media.items[0];
const q = encodeURIComponent(first.id);
const thumb = await fetch(`${base}/api/thumb?p=${q}&w=256`);
check('GET /api/thumb serves an image', thumb.status === 200 && (thumb.headers.get('content-type') ?? '').startsWith('image/'));
const file = await fetch(`${base}/api/file?p=${q}`);
check('GET /api/file serves the original', file.status === 200);

for (const evil of ['../../etc/passwd', '..%2f..%2fetc%2fpasswd', '/etc/passwd', 'x.txt']) {
  const r = await fetch(`${base}/api/file?p=${evil}`);
  check(`path guard rejects ${evil}`, r.status === 400 || r.status === 404, `status ${r.status}`);
}

const st = await fetch(`${base}/api/state`);
check('GET /api/state responds', st.status === 200);

process.exit(failed ? 1 : 0);
