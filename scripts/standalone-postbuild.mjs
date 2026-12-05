// After `next build` (with output: 'standalone'), Next drops a minimal
// server + node_modules under .next/standalone but — by design — does not
// copy static assets or public/ into it (see Next's own standalone docs).
// This script does that, and moves the result to a top-level
// `.next-standalone/` folder, which is what src-tauri/tauri.conf.json's
// `bundle.resources` and `build.beforeBuildCommand` both expect.
import { cpSync, existsSync, rmSync } from 'node:fs';

const steps = [
  ['.next/standalone', '.next-standalone'],
];
for (const [from, to] of steps) {
  if (!existsSync(from)) {
    console.error(`standalone-postbuild: ${from} is missing — did "next build" run with output: 'standalone'?`);
    process.exit(1);
  }
  rmSync(to, { recursive: true, force: true });
  cpSync(from, to, { recursive: true });
}
cpSync('.next/static', '.next-standalone/.next/static', { recursive: true });
if (existsSync('public')) cpSync('public', '.next-standalone/public', { recursive: true });
console.log('standalone-postbuild: .next-standalone/ is ready (server.js + static + public).');
