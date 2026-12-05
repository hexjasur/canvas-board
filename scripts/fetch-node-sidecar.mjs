// Downloads a copy of Node.js to use as the Tauri "sidecar" binary that runs
// the bundled Next.js standalone server (see src-tauri/tauri.conf.json's
// `bundle.externalBin`). Node's own CDN (nodejs.org) isn't reachable from
// every build environment, so this pulls the same binaries GitHub Actions'
// hosted runners use, from the `actions/node-versions` GitHub repo, which
// mirrors every Node release as plain GitHub release assets.
//
// Usage: node scripts/fetch-node-sidecar.mjs <rust-target-triple>
//   e.g. node scripts/fetch-node-sidecar.mjs x86_64-pc-windows-msvc
import { execFileSync } from 'node:child_process';
import { createWriteStream, existsSync, mkdirSync, renameSync, rmSync } from 'node:fs';
import { pipeline } from 'node:stream/promises';

const TRIPLES = {
  'x86_64-pc-windows-msvc': { platform: 'win32', arch: 'x64', archive: 'auto', bin: 'node.exe' },
  'x86_64-unknown-linux-gnu': { platform: 'linux', arch: 'x64', archive: 'auto', bin: 'bin/node' },
  'aarch64-apple-darwin': { platform: 'darwin', arch: 'arm64', archive: 'auto', bin: 'bin/node' },
  'x86_64-apple-darwin': { platform: 'darwin', arch: 'x64', archive: 'auto', bin: 'bin/node' },
};

const triple = process.argv[2];
const spec = TRIPLES[triple];
if (!spec) {
  console.error(`fetch-node-sidecar: unknown target triple "${triple}". Known: ${Object.keys(TRIPLES).join(', ')}`);
  process.exit(1);
}

const version = process.version.replace(/^v/, '');
const outDir = 'src-tauri/binaries';
const outName = `node-${triple}${spec.bin.endsWith('.exe') ? '.exe' : ''}`;
mkdirSync(outDir, { recursive: true });

const manifestRes = await fetch('https://raw.githubusercontent.com/actions/node-versions/main/versions-manifest.json');
if (!manifestRes.ok) throw new Error(`manifest fetch failed: ${manifestRes.status}`);
const manifest = await manifestRes.json();

const entry = manifest.find((v) => v.version === version);
const file = entry?.files.find((f) => f.platform === spec.platform && f.arch === spec.arch);
if (!file) {
  throw new Error(`No actions/node-versions build for Node ${version} / ${spec.platform}-${spec.arch}. Pin a Node version this script covers.`);
}

console.log(`fetch-node-sidecar: downloading Node ${version} for ${triple} from ${file.download_url}`);
const tmp = `.node-sidecar-${triple}`;
rmSync(tmp, { recursive: true, force: true });
mkdirSync(tmp, { recursive: true });
// The manifest is the source of truth for the archive format (Windows assets are .7z, not .zip).
const ext = file.download_url.endsWith('.7z') ? '7z' : file.download_url.endsWith('.zip') ? 'zip' : 'tar.gz';
const archivePath = `${tmp}/node.${ext}`;

const res = await fetch(file.download_url);
if (!res.ok || !res.body) throw new Error(`download failed: ${res.status}`);
await pipeline(res.body, createWriteStream(archivePath));

if (ext === '7z') {
  // 7-Zip ships on GitHub's Windows runners; on Linux/macOS install p7zip (`brew install p7zip`, `apt install p7zip-full`).
  execFileSync('7z', ['x', '-y', archivePath, `-o${tmp}`], { stdio: 'inherit' });
} else if (ext === 'zip') {
  execFileSync('unzip', ['-q', archivePath, '-d', tmp]);
} else {
  execFileSync('tar', ['-xzf', archivePath, '-C', tmp]);
}

// actions/node-versions archives are flat (no top-level node-vX.Y.Z folder);
// handle a nested layout too in case that ever changes upstream.
const { existsSync: exists, readdirSync } = await import('node:fs');
const flat = `${tmp}/${spec.bin}`;
const nested = readdirSync(tmp).find((n) => n.startsWith('node-'));
const src = exists(flat) ? flat : `${tmp}/${nested}/${spec.bin}`;
renameSync(src, `${outDir}/${outName}`);
execFileSync('chmod', ['+x', `${outDir}/${outName}`]).toString?.();
rmSync(tmp, { recursive: true, force: true });
console.log(`fetch-node-sidecar: wrote ${outDir}/${outName}`);
