'use client';

import { useEffect, useState } from 'react';
import { checkForUpdate, isDesktop, onCheckUpdatesRequested, relaunchApp, type UpdateStatus } from '@/lib/desktop';

/**
 * Silent auto-check a few seconds after launch (shows only when an update is found),
 * and the tray's "Check for Updates…" which always answers — checking, up to date, or why not.
 */
export default function UpdateToast() {
  const [status, setStatus] = useState<UpdateStatus>({ state: 'idle' });

  useEffect(() => {
    if (!isDesktop()) return;
    const t = setTimeout(() => void checkForUpdate(setStatus), 4000);
    const un = onCheckUpdatesRequested(() => void checkForUpdate(setStatus, { manual: true }));
    return () => {
      clearTimeout(t);
      void un.then((f) => f());
    };
  }, []);

  // the "you're up to date" answer fades on its own; errors and results stay until closed
  useEffect(() => {
    if (status.state !== 'uptodate') return;
    const t = setTimeout(() => setStatus({ state: 'idle' }), 3500);
    return () => clearTimeout(t);
  }, [status]);

  if (status.state === 'idle') return null;

  return (
    <div className="update-toast" role="status">
      {status.state === 'checking' && <span>Checking for updates…</span>}
      {status.state === 'uptodate' && <span>You’re on the latest version ✓</span>}
      {status.state === 'available' && <span>Update {status.version} found — downloading…</span>}
      {status.state === 'downloading' && <span>Downloading update… {status.percent}%</span>}
      {status.state === 'ready' && (
        <>
          <span>Update ready.</span>
          <button onClick={() => void relaunchApp()}>Restart</button>
        </>
      )}
      {status.state === 'error' && <span className="dim">{status.message}</span>}
      {status.state !== 'downloading' && status.state !== 'available' && (
        <button className="uclose" onClick={() => setStatus({ state: 'idle' })} title="Close">
          ✕
        </button>
      )}
    </div>
  );
}
