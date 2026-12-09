// Tests for the web build's file operations (POST /api/fs): rename, move, trash, and the
// path guards. Starts the built standalone server (run `npm run build` first) on a free
// port against a throwaway media root, so nothing real is touched.
//
//   npm run test:fs
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtemp, mkdir, writeFile, readdir, stat, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import net from 'node:net';

const PNG = Buffer.from(
  '89504e470d0a1a0a0000000d49484452000000010000000108020000009077053d0000000a49444154789c6360000002000100ffff03000006000557bfabd40000000049454e44ae426082',
  'hex',
);

let proc;
let base;
let root;
let stateDir;

const freePort = () =>
  new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
    srv.on('error', reject);
  });

const post = (body) =>
  fetch(`${base}/api/fs`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

const exists = (rel) => stat(path.join(root, rel)).then(() => true, () => false);

before(async () => {
  const tmp = await mkdtemp(path.join(tmpdir(), 'cb-fs-'));
  root = path.join(tmp, 'media');
  stateDir = path.join(tmp, 'state');
  await mkdir(path.join(root, 'Src', 'Sub'), { recursive: true });
  await mkdir(path.join(root, 'Dest'), { recursive: true });
  await mkdir(stateDir, { recursive: true });
  await writeFile(path.join(root, 'Src', 'a.png'), PNG);
  await writeFile(path.join(root, 'Src', 'Sub', 'b.png'), PNG);
  await writeFile(path.join(root, 'Dest', 'a.png'), PNG); // clashes with Src/a.png when moved

  const port = await freePort();
  base = `http://127.0.0.1:${port}`;
  proc = spawn(process.execPath, ['.next-standalone/server.js'], {
    env: { ...process.env, MEDIA_ROOT: root, CANVAS_STATE_DIR: stateDir, PORT: String(port), HOSTNAME: '127.0.0.1' },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  for (let i = 0; i < 60; i++) {
    try {
      if ((await fetch(`${base}/api/health`)).ok) return;
    } catch {
      /* not up yet */
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error('server did not start');
});

after(async () => {
  proc?.kill();
  if (root) await rm(path.dirname(root), { recursive: true, force: true });
});

test('rename a file on disk', async () => {
  await writeFile(path.join(root, 'Src', 'rename-me.png'), PNG);
  const res = await post({ op: 'rename', id: 'Src/rename-me.png', newName: 'renamed.png' });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true, id: 'Src/renamed.png' });
  assert.equal(await exists('Src/rename-me.png'), false);
  assert.equal(await exists('Src/renamed.png'), true);
});

test('rename refuses a name that already exists (409)', async () => {
  const res = await post({ op: 'rename', id: 'Src/renamed.png', newName: 'a.png' }); // Src/a.png exists
  assert.equal(res.status, 409);
  assert.equal(await exists('Src/renamed.png'), true, 'source untouched on clash');
});

test('rename rejects invalid names (400)', async () => {
  for (const bad of ['', '..', 'a/b.png', 'a\\b.png']) {
    const res = await post({ op: 'rename', id: 'Src/renamed.png', newName: bad });
    assert.equal(res.status, 400, `name ${JSON.stringify(bad)}`);
  }
});

test('move a file into another folder on disk', async () => {
  const res = await post({ op: 'move', id: 'Src/Sub/b.png', destFolder: 'Dest' });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true, id: 'Dest/b.png' });
  assert.equal(await exists('Src/Sub/b.png'), false);
  assert.equal(await exists('Dest/b.png'), true);
});

test('move refuses a name clash (409)', async () => {
  // Src/a.png and Dest/a.png both exist
  const res = await post({ op: 'move', id: 'Src/a.png', destFolder: 'Dest' });
  assert.equal(res.status, 409);
  assert.equal(await exists('Src/a.png'), true, 'source untouched on clash');
});

test('move a folder into itself is refused (400)', async () => {
  const res = await post({ op: 'move', id: 'Src', destFolder: 'Src/Sub' });
  assert.equal(res.status, 400);
});

test('move rejects path traversal in the destination (400)', async () => {
  for (const dest of ['../etc', 'Dest/../..', '/etc']) {
    const res = await post({ op: 'move', id: 'Src/a.png', destFolder: dest });
    assert.equal(res.status, 400, `dest ${dest}`);
  }
});

test('move to the root (empty destination)', async () => {
  const res = await post({ op: 'move', id: 'Dest/b.png', destFolder: '' });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true, id: 'b.png' });
  assert.equal(await exists('b.png'), true);
});

test('trash a whole folder, nested contents included', async () => {
  await mkdir(path.join(root, 'Gone', 'Deep'), { recursive: true });
  await writeFile(path.join(root, 'Gone', 'Deep', 'x.png'), PNG);
  const res = await post({ op: 'trash', id: 'Gone' });
  assert.equal(res.status, 200);
  assert.equal(await exists('Gone'), false);
  const trashed = await readdir(path.join(stateDir, 'trash'));
  assert.ok(trashed.some((n) => n.endsWith('-Gone')), 'folder present in trash');
});

test('trash refuses the root and traversal ids', async () => {
  for (const id of ['', '..', '../outside']) {
    const res = await post({ op: 'trash', id });
    assert.ok(res.status === 400 || res.status === 404, `id ${JSON.stringify(id)} -> ${res.status}`);
  }
});

test('unknown op is rejected (400)', async () => {
  const res = await post({ op: 'explode', id: 'Src' });
  assert.equal(res.status, 400);
});
