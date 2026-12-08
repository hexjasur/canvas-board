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
      {status.state === 'checking' && <span>Yangilanish tekshirilmoqda…</span>}
      {status.state === 'uptodate' && <span>Siz eng so‘nggi versiyadasiz ✓</span>}
      {status.state === 'available' && <span>Yangilanish {status.version} topildi — yuklanmoqda…</span>}
      {status.state === 'downloading' && <span>Yangilanish yuklanmoqda… {status.percent}%</span>}
      {status.state === 'ready' && (
        <>
          <span>Yangilanish tayyor.</span>
          <button onClick={() => void relaunchApp()}>Qayta ishga tushirish</button>
        </>
      )}
      {status.state === 'error' && <span className="dim">{status.message}</span>}
      {status.state !== 'downloading' && status.state !== 'available' && (
        <button className="uclose" onClick={() => setStatus({ state: 'idle' })} title="Yopish">
          ✕
        </button>
      )}
    </div>
  );
}
