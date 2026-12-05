'use client';

import { useEffect, useState } from 'react';
import { checkForUpdate, isDesktop, onCheckUpdatesRequested, relaunchApp, type UpdateStatus } from '@/lib/desktop';

/** Silent auto-check a few seconds after launch, plus the tray's "Check for Updates…" item. Only renders anything once an update is actually found. */
export default function UpdateToast() {
  const [status, setStatus] = useState<UpdateStatus>({ state: 'idle' });

  useEffect(() => {
    if (!isDesktop()) return;
    const t = setTimeout(() => void checkForUpdate(setStatus), 4000);
    const un = onCheckUpdatesRequested(() => void checkForUpdate(setStatus));
    return () => {
      clearTimeout(t);
      void un.then((f) => f());
    };
  }, []);

  if (status.state === 'idle' || status.state === 'none') return null;

  return (
    <div className="update-toast">
      {status.state === 'available' && <span>Update {status.version} found — downloading…</span>}
      {status.state === 'downloading' && <span>Downloading update… {status.percent}%</span>}
      {status.state === 'ready' && (
        <>
          <span>Update ready.</span>
          <button onClick={() => void relaunchApp()}>Restart now</button>
        </>
      )}
      {status.state === 'error' && <span className="dim">Update check failed: {status.message}</span>}
    </div>
  );
}
