'use client';

import { useEffect, useState } from 'react';
import { isDesktop, onRootChanged, openRecent, pickFolder, removeRecent, type AppStateDto } from '@/lib/desktop';

const fmtAgo = (ts: number) => {
  const s = Date.now() / 1000 - ts;
  if (s < 90) return 'just now';
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400 * 2) return `${Math.round(s / 3600)}h ago`;
  return `${Math.round(s / 86400)}d ago`;
};

/**
 * Desktop-only overlay shown over the (already visible, demo-mode) board
 * until a real folder has been chosen. Dropping a folder anywhere on the
 * window works too — the native handler lives in Rust and this component
 * just reacts to the `root-changed` event it fires.
 */
export default function FolderGate({ onReady }: { onReady: (s: AppStateDto) => void }) {
  const [state, setState] = useState<AppStateDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!isDesktop()) return;
    import('@/lib/desktop').then(({ getAppState }) =>
      getAppState().then((s) => {
        setState(s);
        setOpen(!!s && !s.root);
      }),
    );
    const un = onRootChanged((s) => {
      setState(s);
      setBusy(false);
      if (s.root) {
        setOpen(false);
        onReady(s);
      }
    });
    return () => {
      void un.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!isDesktop() || !open) return null;

  const choose = async () => {
    setBusy(true);
    const s = await pickFolder();
    if (!s) setBusy(false); // user cancelled the dialog
  };
  const openOne = async (path: string) => {
    setBusy(true);
    await openRecent(path);
  };

  return (
    <div className="gate">
      <div className="gatecard">
        <div className="gatelogo">▣</div>
        <h2>Choose a folder to browse</h2>
        <p className="dim">Pick any folder of images and videos, or drop one anywhere on this window.</p>
        <button className="gatebtn" onClick={choose} disabled={busy}>
          {busy ? 'Opening…' : 'Choose folder…'}
        </button>
        {!!state?.recents.length && (
          <div className="gaterecents">
            <div className="gatehead">Recent</div>
            {state.recents.map((r) => (
              <div key={r.path} className="gaterow">
                <button className="gatename" onClick={() => openOne(r.path)} disabled={busy} title={r.path}>
                  {r.name}
                </button>
                <span className="dim">{fmtAgo(r.lastOpened)}</span>
                <button
                  className="gatex"
                  title="Remove from recents"
                  onClick={async (e) => {
                    e.stopPropagation();
                    const s = await removeRecent(r.path);
                    if (s) setState(s);
                  }}
                >
                  ×
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
