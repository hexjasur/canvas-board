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
 * Desktop-only folder picker. Opens on every launch (and from the header's folder button).
 * Shows recent folders in a small modal; "Choose folder…" opens the native dialog; dropping a
 * folder anywhere on the window also works (handled in Rust, announced via `root-changed`).
 * Closing is only possible once a folder is active.
 */
export default function FolderGate({
  open,
  onClose,
  onChanged,
}: {
  open: boolean;
  onClose: () => void;
  onChanged: () => void;
}) {
  const [state, setState] = useState<AppStateDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!isDesktop()) return;
    let un: (() => void) | undefined;
    import('@/lib/desktop').then(async ({ getAppState, onRootChanged: listen }) => {
      setState(await getAppState());
      un = await listen((s) => {
        setState(s);
        setBusy(false);
        onChanged();
      });
    });
    return () => un?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // refresh recents every time the modal opens
  useEffect(() => {
    if (!open || !isDesktop()) return;
    import('@/lib/desktop').then(({ getAppState }) => getAppState().then((s) => s && setState(s)));
    setError(null);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const kd = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && state?.root) onClose();
    };
    window.addEventListener('keydown', kd);
    return () => window.removeEventListener('keydown', kd);
  }, [open, state?.root, onClose]);

  if (!isDesktop() || !open) return null;

  const choose = async () => {
    setBusy(true);
    setError(null);
    try {
      const s = await pickFolder();
      if (!s) setBusy(false); // dialog cancelled
    } catch (e) {
      setBusy(false);
      setError(String(e));
    }
  };

  const openOne = async (path: string) => {
    setBusy(true);
    setError(null);
    try {
      const s = await openRecent(path);
      if (!s) setBusy(false);
    } catch (e) {
      setBusy(false);
      setError(String(e));
    }
  };

  return (
    <div className="gate" onClick={() => state?.root && onClose()}>
      <div className="gatecard" onClick={(e) => e.stopPropagation()}>
        <div className="gatetop">
          <div className="gatelogo">▣</div>
          <div>
            <h2>Open a folder</h2>
            <p className="dim">Images and videos in it appear on the canvas.</p>
          </div>
          {state?.root && (
            <button className="gatex big" onClick={onClose} title="Close (Esc)">
              ×
            </button>
          )}
        </div>

        <button className="gatebtn" onClick={choose} disabled={busy}>
          {busy ? 'Opening…' : 'Choose folder…'}
        </button>
        <p className="gatehint dim">or drop a folder anywhere on this window</p>

        {!!state?.recents.length && (
          <div className="gaterecents">
            <div className="gatehead">Recent folders</div>
            {state.recents.map((r) => (
              <div key={r.path} className="gaterow">
                <button className="gatename" onClick={() => openOne(r.path)} disabled={busy} title={r.path}>
                  <b>{r.name}</b>
                  <small>{r.path}</small>
                </button>
                <span className="gatetime">{fmtAgo(r.lastOpened)}</span>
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
        {error && <p className="gateerr">{error}</p>}
      </div>
    </div>
  );
}
