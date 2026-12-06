// Static build for the desktop app. Route handlers in app/api need a server, so
// for this build the folder is moved aside (Next ignores `_`-prefixed folders),
// the app is exported to ./out, and the folder is put back in every case.
import { rename } from 'node:fs/promises';
import { spawnSync } from 'node:child_process';

const api = 'app/api';
const hidden = 'app/_api';

await rename(api, hidden);
let status = 1;
try {
  const r = spawnSync('npx', ['next', 'build', '--webpack'], {
    stdio: 'inherit',
    shell: true,
    env: { ...process.env, DESKTOP_BUILD: '1' },
  });
  status = r.status ?? 1;
} finally {
  await rename(hidden, api);
}
process.exit(status);
