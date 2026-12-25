'use client';

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createCamera } from '@/lib/camera';
import {
  isDesktop,
  loadBoardStateDesktop,
  onScanProgress,
  onThumbsDesktop,
  saveBoardStateDesktop,
  scanMediaDesktop,
  startThumbsDesktop,
} from '@/lib/desktop';
import { addThumbs, resetThumbs, setDesktopRoot } from '@/lib/urls';
import { moveItem, renameItem, revealItem, trashItem } from '@/lib/fsops';
import { useSettings, setSettings } from '@/lib/settings';
import { ConfirmDialog, PromptDialog } from './Dialog';
import SettingsDialog from './SettingsDialog';
import { hueOf, layoutFlow, layoutFolders, layoutTab, unionRects } from '@/lib/layout';
import { DEFAULT_STATE, type Camera, type MediaItem, type Persisted, type Rect } from '@/lib/types';
import FolderGate from './FolderGate';
import { setPostersPaused } from '@/lib/posters';
import Gallery3D from './Gallery3D';
import Lightbox from './Lightbox';
import Minimap from './Minimap';
import Sidebar from './Sidebar';
import Tabs from './Tabs';
import UpdateToast from './UpdateToast';
import Viewport, { type TileData } from './Viewport';

const LS_KEY = 'canvas-board:state:v1';
const SIDEBAR_W = 240;
const PAN_STEP = 80; // screen px per arrow-key press
const RAIL_W = 28;
type Kind = 'all' | 'image' | 'video' | 'model';

export default function Board() {
  const cam = useMemo(() => createCamera(), []);

  const [items, setItems] = useState<MediaItem[]>([]);
  const [rootName, setRootName] = useState('');
  const [demo, setDemo] = useState(false);
  const [desk, setDesk] = useState(false);
  const [folderOpen, setFolderOpen] = useState(false);
  const [status, setStatus] = useState<'loading' | 'ready' | 'error'>('loading');
  // true for the whole scan, including re-scans after a folder is picked (status stays 'ready' then)
  const [scanning, setScanning] = useState(true);
  // running "files found" count from the desktop scan; 0 before the first batch (or on web, always)
  const [scanCount, setScanCount] = useState(0);
  const [persist, setPersist] = useState<Persisted>(DEFAULT_STATE);
  const [stateLoaded, setStateLoaded] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState<Kind>('all');
  const [mode, setMode] = useState<'2d' | '3d'>('2d');
  const [lbId, setLbId] = useState<string | null>(null);
  const [dropHover, setDropHover] = useState<string | null>(null);
  const [sidebar, setSidebar] = useState(true);
  const [help, setHelp] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const settings = useSettings();
  const [showSettings, setShowSettings] = useState(false);
  /** the one open dialog, if any: delete confirmation or a rename prompt */
  const [modal, setModal] = useState<
    | { kind: 'delete'; ids: string[] }
    | { kind: 'delete-folder'; path: string }
    | { kind: 'rename'; id: string; isFolder: boolean; name: string }
    | null
  >(null);

  const say = useCallback((msg: string) => {
    setToast(msg);
    window.clearTimeout((say as unknown as { t?: number }).t);
    (say as unknown as { t?: number }).t = window.setTimeout(() => setToast(null), 2200);
  }, []);
  /** Same, but doesn't auto-hide — for "still working" messages ahead of a slow rescan;
   *  the next `say()` (the result) replaces it and resumes the normal auto-hide. */
  const sayBusy = useCallback((msg: string) => {
    window.clearTimeout((say as unknown as { t?: number }).t);
    setToast(msg);
  }, [say]);
  // keeps a "Refreshing…"/"Scanning…" busy toast's count current as scan-progress events arrive
  useEffect(() => {
    if (!scanCount) return;
    setToast((t) => (t && /^(Refreshing|Scanning)/.test(t) ? `Refreshing… ${scanCount.toLocaleString()} files found` : t));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scanCount]);

  // native thumbnails arrive in batches from the background job
  useEffect(() => {
    if (!isDesktop()) return;
    let off: (() => void) | undefined;
    void onThumbsDesktop(addThumbs).then((f) => (off = f));
    return () => off?.();
  }, []);

  // running file count from the Rust side while a (re)scan is in flight
  useEffect(() => {
    if (!isDesktop()) return;
    let off: (() => void) | undefined;
    void onScanProgress(setScanCount).then((f) => (off = f));
    return () => off?.();
  }, []);

  /* ------------------------------------------------------------ load data */
  const loadMedia = useCallback(async (refresh = false) => {
    setScanning(true);
    setScanCount(0);
    try {
      if (isDesktop()) {
        const d = await scanMediaDesktop();
        setDesktopRoot(d.rootPath || null);
        resetThumbs();
        void startThumbsDesktop(d.items.filter((i) => i.kind === 'image').map((i) => i.id));
        setItems(d.items);
        setRootName(d.root);
        setDemo(false);
        setStatus('ready');
        return;
      }
      const r = await fetch(`/api/media${refresh ? '?refresh=1' : ''}`);
      if (!r.ok) throw new Error(String(r.status));
      const j = await r.json();
      setItems(j.items);
      setRootName(j.root);
      setDemo(!!j.demo);
      setStatus('ready');
    } catch {
      setStatus('error');
    } finally {
      setScanning(false);
    }
  }, []);

  const camerasRef = useRef<Record<string, Camera>>({});

  useEffect(() => {
    if (isDesktop()) {
      setDesk(true);
      setFolderOpen(true);
      // The desktop app has no browser context menu: right-click is for panning and
      // dragging on the board. Text fields keep the normal menu (copy/paste).
      const block = (e: MouseEvent) => {
        const t = e.target as HTMLElement | null;
        if (t?.closest('input, textarea, [contenteditable="true"]')) return;
        e.preventDefault();
      };
      document.addEventListener('contextmenu', block);
      return () => document.removeEventListener('contextmenu', block);
    }
  }, []);

  useEffect(() => {
    void loadMedia();
    (async () => {
      let s: Persisted | null = null;
      try {
        s = isDesktop()
          ? await loadBoardStateDesktop<Persisted>()
          : await (await fetch('/api/state')).json();
      } catch {
        /* offline */
      }
      if (!s) {
        try {
          s = JSON.parse(localStorage.getItem(LS_KEY) ?? 'null');
        } catch {
          /* ignore */
        }
      }
      if (s && s.v === 1) {
        const merged = { ...DEFAULT_STATE, ...s };
        camerasRef.current = merged.cameras ?? {};
        setPersist(merged);
      }
      setStateLoaded(true);
    })();
  }, [loadMedia]);

  const itemsById = useMemo(() => new Map(items.map((i) => [i.id, i])), [items]);

  // drop tab entries whose files no longer exist
  useEffect(() => {
    if (status !== 'ready' || !stateLoaded) return;
    setPersist((p) => {
      let changed = false;
      const tabs = p.tabs.map((t) => {
        const ids = t.ids.filter((id) => itemsById.has(id));
        if (ids.length !== t.ids.length) changed = true;
        return ids.length === t.ids.length ? t : { ...t, ids };
      });
      return changed ? { ...p, tabs } : p;
    });
  }, [status, stateLoaded, itemsById]);

  /* ------------------------------------------------------------- persist */
  const persistRef = useRef(persist);
  persistRef.current = persist;
  const saveTimer = useRef<number>(0);
  const saveSoon = useCallback(() => {
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      const body = JSON.stringify({ ...persistRef.current, cameras: camerasRef.current });
      try {
        localStorage.setItem(LS_KEY, body);
      } catch {
        /* quota */
      }
      if (isDesktop()) {
        saveBoardStateDesktop(body).catch(() => {});
      } else {
        fetch('/api/state', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body }).catch(() => {});
      }
    }, 600);
  }, []);
  useEffect(() => {
    if (stateLoaded) saveSoon();
  }, [persist, stateLoaded, saveSoon]);

  const update = useCallback((fn: (p: Persisted) => Persisted) => setPersist(fn), []);

  /* --------------------------------------------------------------- board */
  const activeTab = persist.tabs.some((t) => t.id === persist.activeTab) ? persist.activeTab : 'all';
  const tab = persist.tabs.find((t) => t.id === activeTab) ?? null;
  const boardKey = tab ? tab.id : `all:${persist.layout}`;

  const boardItems = useMemo(
    () => (tab ? tab.ids.map((id) => itemsById.get(id)).filter((x): x is MediaItem => !!x) : items),
    [tab, items, itemsById],
  );

  const base = useMemo(() => {
    if (tab) return layoutTab(boardItems);
    return persist.layout === 'folders' ? layoutFolders(items) : layoutFlow(items);
  }, [tab, boardItems, items, persist.layout]);

  const overrides = persist.overrides[boardKey];
  const hidden = persist.hidden;

  const tiles: TileData[] = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out: TileData[] = [];
    for (const it of boardItems) {
      if (hidden.some((h) => it.folder === h || it.folder.startsWith(`${h}/`))) continue;
      const b = base.pos[it.id];
      if (!b) continue;
      const o = overrides?.[it.id];
      const rect: Rect = o ? { ...b, x: o.x, y: o.y } : b;
      const active = (kind === 'all' || it.kind === kind) && (!q || it.id.toLowerCase().includes(q));
      out.push({ item: it, rect, active, hue: hueOf(it.folder) });
    }
    return out;
  }, [boardItems, base, overrides, hidden, query, kind]);

  const tilesRef = useRef(tiles);
  tilesRef.current = tiles;
  const activeItems = useMemo(() => tiles.filter((t) => t.active).map((t) => t.item), [tiles]);

  const boundsOf = (ts: TileData[]): Rect | null => unionRects(ts.map((t) => t.rect));

  /* ------------------------------------------------- camera per board */
  const lastKey = useRef<string | null>(null);
  const boardReady = status === 'ready' && stateLoaded;
  useEffect(() => {
    if (!boardReady || mode !== '2d') return;
    if (lastKey.current && lastKey.current !== boardKey) {
      // (previous board's camera was saved in switchBoard)
    }
    lastKey.current = boardKey;
    const saved = camerasRef.current[boardKey];
    if (saved) cam.set(saved);
    else {
      const b = boundsOf(tilesRef.current);
      if (b) cam.fitRect(b, false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [boardReady, boardKey, mode, cam]);

  useEffect(() => {
    if (!boardReady) return;
    let t = 0;
    const un = cam.subscribe(() => {
      window.clearTimeout(t);
      t = window.setTimeout(() => {
        camerasRef.current[lastKey.current ?? boardKey] = cam.get();
        saveSoon();
      }, 700);
    });
    return () => {
      un();
      window.clearTimeout(t);
    };
  }, [cam, boardReady, boardKey, saveSoon]);

  cam.setInsetLeft(mode !== '2d' ? 0 : sidebar ? SIDEBAR_W : RAIL_W);

  const fitAll = useCallback(() => {
    const b = boundsOf(tilesRef.current);
    if (b) cam.fitRect(b, true);
  }, [cam]);

  /* ------------------------------------------------------------- actions */
  const switchBoard = useCallback(
    (id: string) => {
      camerasRef.current[boardKey] = cam.get();
      setSelected(new Set());
      update((p) => ({ ...p, activeTab: id }));
    },
    [boardKey, cam, update],
  );

  const newTab = useCallback(
    (ids: string[] = []) => {
      const id = `t${Date.now().toString(36)}`;
      update((p) => ({ ...p, tabs: [...p.tabs, { id, name: `Tab ${p.tabs.length + 1}`, ids }] }));
      return id;
    },
    [update],
  );

  /** Drag tiles onto a sidebar folder row ("folder:<path>") to move those files into it on disk. */
  const moveSelectedToFolder = useCallback(
    async (ids: string[], destPath: string) => {
      sayBusy(ids.length === 1 ? 'Moving…' : `Moving ${ids.length} files…`);
      const remap = new Map<string, string>();
      let ok = 0;
      let failed: string | null = null;
      for (const id of ids) {
        try {
          const newId = await moveItem(id, destPath);
          if (newId !== id) remap.set(id, newId);
          ok++;
        } catch (e) {
          failed = e instanceof Error ? e.message : String(e);
        }
      }
      if (remap.size) {
        const mapId = (id: string) => remap.get(id) ?? id;
        update((p) => ({
          ...p,
          tabs: p.tabs.map((t) => ({ ...t, ids: t.ids.map(mapId) })),
          overrides: Object.fromEntries(
            Object.entries(p.overrides).map(([k, v]) => [k, Object.fromEntries(Object.entries(v).map(([id, pos]) => [mapId(id), pos]))]),
          ),
        }));
      }
      setSelected(new Set());
      sayBusy('Refreshing…');
      await loadMedia(true);
      const destName = destPath.split('/').pop() || 'root';
      say(failed ? `${ok} moved · failed: ${failed}` : `${ok} moved to ${destName}`);
    },
    [update, loadMedia, say, sayBusy],
  );

  const onDrop = useCallback(
    (ids: string[], dropId: string) => {
      if (dropId === 'all') return;
      if (dropId === '__new__') {
        newTab(ids);
        say(`New tab · ${ids.length} item${ids.length > 1 ? 's' : ''}`);
        return;
      }
      if (dropId.startsWith('folder:')) {
        void moveSelectedToFolder(ids, dropId.slice('folder:'.length));
        return;
      }
      const t = persistRef.current.tabs.find((x) => x.id === dropId);
      if (!t) return;
      const fresh = ids.filter((id) => !t.ids.includes(id));
      if (fresh.length) update((p) => ({ ...p, tabs: p.tabs.map((x) => (x.id === dropId ? { ...x, ids: [...x.ids, ...fresh] } : x)) }));
      say(fresh.length ? `+${fresh.length} → ${t.name}` : `Already in ${t.name}`);
    },
    [newTab, say, update, moveSelectedToFolder],
  );

  const commitMove = useCallback(
    (moves: Record<string, { x: number; y: number }>) => {
      update((p) => ({ ...p, overrides: { ...p.overrides, [boardKey]: { ...p.overrides[boardKey], ...moves } } }));
    },
    [boardKey, update],
  );

  const removeFromTab = useCallback(() => {
    if (!tab || !selected.size) return;
    // freeze remaining positions so the masonry doesn't reflow under the user
    const frozen: Record<string, { x: number; y: number }> = {};
    for (const t of tilesRef.current) if (!selected.has(t.item.id)) frozen[t.item.id] = { x: t.rect.x, y: t.rect.y };
    update((p) => ({
      ...p,
      tabs: p.tabs.map((x) => (x.id === tab.id ? { ...x, ids: x.ids.filter((id) => !selected.has(id)) } : x)),
      overrides: { ...p.overrides, [tab.id]: frozen },
    }));
    say(`Removed ${selected.size} from ${tab.name}`);
    setSelected(new Set());
  }, [tab, selected, update, say]);

  const flyToFolder = useCallback(
    (path: string) => {
      const sub = settings.includeSubfolders;
      const ts = tilesRef.current.filter((t) => t.item.folder === path || (sub && t.item.folder.startsWith(`${path}/`)));
      const b = boundsOf(ts);
      if (b) {
        if (mode === '3d') setMode('2d');
        cam.fitRect(b, true, 70);
      } else say(sub ? 'No images in this folder' : 'No files directly in this folder — turn on subfolders in Settings');
    },
    [cam, say, mode, settings.includeSubfolders],
  );

  /* ---------------------------------------------- delete / rename on disk */
  /** Re-points everything the board remembers (tabs, manual positions, hidden folders) from `from` to `to`. */
  const remapIds = useCallback(
    (from: string, to: string) => {
      const mapId = (id: string) => (id === from ? to : id.startsWith(`${from}/`) ? to + id.slice(from.length) : id);
      update((p) => ({
        ...p,
        tabs: p.tabs.map((t) => ({ ...t, ids: t.ids.map(mapId) })),
        overrides: Object.fromEntries(
          Object.entries(p.overrides).map(([k, v]) => [k, Object.fromEntries(Object.entries(v).map(([id, pos]) => [mapId(id), pos]))]),
        ),
        hidden: p.hidden.map(mapId),
      }));
    },
    [update],
  );

  const doDelete = useCallback(
    async (ids: string[]) => {
      setModal(null);
      sayBusy(ids.length === 1 ? 'Moving to trash…' : `Moving ${ids.length} files to trash…`);
      let ok = 0;
      let failed: string | null = null;
      for (const id of ids) {
        try {
          await trashItem(id);
          ok++;
        } catch (e) {
          failed = e instanceof Error ? e.message : String(e);
        }
      }
      const gone = new Set(ids);
      update((p) => ({
        ...p,
        tabs: p.tabs.map((t) => ({ ...t, ids: t.ids.filter((i) => !gone.has(i)) })),
        overrides: Object.fromEntries(
          Object.entries(p.overrides).map(([k, v]) => [k, Object.fromEntries(Object.entries(v).filter(([id]) => !gone.has(id)))]),
        ),
      }));
      setSelected(new Set());
      sayBusy('Refreshing…');
      await loadMedia(true);
      say(failed ? `${ok} moved to trash · failed: ${failed}` : `${ok} moved to trash`);
    },
    [update, loadMedia, say, sayBusy],
  );

  const doDeleteFolder = useCallback(
    async (path: string) => {
      setModal(null);
      const name = path.split('/').pop() || path;
      sayBusy(`Moving "${name}" to trash…`);
      try {
        await trashItem(path);
        const under = (id: string) => id === path || id.startsWith(`${path}/`);
        update((p) => ({
          ...p,
          tabs: p.tabs.map((t) => ({ ...t, ids: t.ids.filter((id) => !under(id)) })),
          overrides: Object.fromEntries(
            Object.entries(p.overrides).map(([k, v]) => [k, Object.fromEntries(Object.entries(v).filter(([id]) => !under(id)))]),
          ),
          hidden: p.hidden.filter((h) => !under(h)),
        }));
        setSelected((s) => new Set([...s].filter((id) => !under(id))));
        sayBusy('Refreshing…');
        await loadMedia(true);
        say(`Folder moved to trash: ${name}`);
      } catch (e) {
        say(`Couldn’t delete folder: ${e instanceof Error ? e.message : String(e)}`);
      }
    },
    [update, loadMedia, say, sayBusy],
  );

  const doRename = useCallback(
    async (target: { id: string; isFolder: boolean; name: string }, value: string) => {
      setModal(null);
      // a file keeps its extension when the new name leaves it out
      let name = value;
      const dot = target.name.lastIndexOf('.');
      if (!target.isFolder && dot > 0 && !value.includes('.')) name = value + target.name.slice(dot);
      sayBusy(target.isFolder ? 'Renaming folder…' : 'Renaming file…');
      try {
        const newId = await renameItem(target.id, name);
        if (newId !== target.id) remapIds(target.id, newId);
        sayBusy('Refreshing…');
        await loadMedia(true);
        say(`Renamed to: ${name}`);
      } catch (e) {
        say(`Couldn’t rename: ${e instanceof Error ? e.message : String(e)}`);
      }
    },
    [remapIds, loadMedia, say, sayBusy],
  );

  const askDelete = useCallback((ids: string[]) => {
    if (ids.length) setModal({ kind: 'delete', ids });
  }, []);
  const askDeleteFolder = useCallback((path: string) => {
    if (path) setModal({ kind: 'delete-folder', path });
  }, []);
  const askRenameFolder = useCallback((path: string) => {
    setModal({ kind: 'rename', id: path, isFolder: true, name: path.split('/').pop() || path });
  }, []);
  const askRenameFile = useCallback((id: string) => {
    setModal({ kind: 'rename', id, isFolder: false, name: id.split('/').pop() || id });
  }, []);

  const toggleHidden = useCallback(
    (path: string) =>
      update((p) => ({ ...p, hidden: p.hidden.includes(path) ? p.hidden.filter((h) => h !== path) : [...p.hidden, path] })),
    [update],
  );

  /* ------------------------------------------------------------ lightbox */
  // no background poster rendering while the viewer is open
  useEffect(() => setPostersPaused(!!lbId), [lbId]);

  const lbList = activeItems;
  const lbIndex = lbId ? lbList.findIndex((i) => i.id === lbId) : -1;

  /* ------------------------------------------------------------ keyboard */
  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if (modal || showSettings) return; // the open dialog handles its own keys
      const a = document.activeElement as HTMLElement | null;
      const typing = !!a && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.isContentEditable);
      if (e.key === 'Escape') {
        if (typing) a?.blur();
        else if (lbId) setLbId(null);
        else if (help) setHelp(false);
        else setSelected(new Set());
        return;
      }
      // the lightbox owns the keyboard while it's open (arrows, zoom, info, fullscreen…)
      if (lbId) return;
      if (typing || e.metaKey || e.altKey) {
        if (e.altKey && /^[1-9]$/.test(e.key)) {
          const n = Number(e.key) - 1;
          switchBoard(n === 0 ? 'all' : (persistRef.current.tabs[n - 1]?.id ?? 'all'));
        }
        return;
      }
      if ((e.ctrlKey) && e.key.toLowerCase() === 'a') {
        e.preventDefault();
        setSelected(new Set(tilesRef.current.filter((t) => t.active).map((t) => t.item.id)));
        return;
      }
      if (e.ctrlKey) return;
      switch (e.key) {
        case 'f': fitAll(); break;
        case '0': cam.flyTo({ ...cam.get(), z: 1 }, 300); break;
        case '+': case '=': cam.zoomBy(1.35); break;
        case '-': cam.zoomBy(1 / 1.35); break;
        case 'b': update((p) => ({ ...p, blur: !p.blur })); break;
        case 'g': update((p) => ({ ...p, layout: p.layout === 'folders' ? 'flow' : 'folders' })); break;
        case '3': setMode((m) => (m === '2d' ? '3d' : '2d')); break;
        case '/': e.preventDefault(); searchRef.current?.focus(); break;
        case '\\': setSidebar((s) => !s); break;
        case '?': setHelp((h) => !h); break;
        // arrows pan the canvas (2D only — in 3D they belong to the fly controls)
        case 'ArrowLeft': if (mode === '2d') { e.preventDefault(); cam.panBy(PAN_STEP, 0); } break;
        case 'ArrowRight': if (mode === '2d') { e.preventDefault(); cam.panBy(-PAN_STEP, 0); } break;
        case 'ArrowUp': if (mode === '2d') { e.preventDefault(); cam.panBy(0, PAN_STEP); } break;
        case 'ArrowDown': if (mode === '2d') { e.preventDefault(); cam.panBy(0, -PAN_STEP); } break;
        case 'Enter': if (selected.size === 1) setLbId([...selected][0]); break;
        case 'Delete': case 'Backspace': askDelete([...selected]); break;
      }
    };
    window.addEventListener('keydown', kd);
    return () => window.removeEventListener('keydown', kd);
  }, [lbId, help, selected, cam, fitAll, askDelete, switchBoard, update, modal, showSettings, mode]);

  /* --------------------------------------------------------------- render */
  const clusters = !tab && persist.layout === 'folders' ? base.clusters : [];
  const selArr = useMemo(() => [...selected], [selected]);

  if (status === 'error') {
    return (
      <div className="center">
        <p>Could not read the media folder.</p>
        <button onClick={() => void loadMedia()}>Retry</button>
      </div>
    );
  }

  return (
    <div className={`app${persist.blur ? ' blur' : ''}${sidebar && mode === '2d' ? ' side-open' : ''}`}>
      <header className="bar">
        <div className="logo">▣ {rootName || 'board'}<span>/canvas</span></div>
        {demo && <span className="demopill" title="No media found under MEDIA_ROOT — showing generated templates. Add images and press ↻.">demo</span>}
        <Tabs
          tabs={persist.tabs}
          active={activeTab}
          dropHover={dropHover}
          allCount={items.length}
          onSelect={switchBoard}
          onNew={() => switchBoard(newTab())}
          onRename={(id, name) => update((p) => ({ ...p, tabs: p.tabs.map((t) => (t.id === id ? { ...t, name } : t)) }))}
          onDelete={(id) => {
            if (activeTab === id) switchBoard('all');
            update((p) => ({ ...p, tabs: p.tabs.filter((t) => t.id !== id) }));
          }}
        />
        <div className="tools">
          <input ref={searchRef} className="search" placeholder="search  ( / )" value={query} onChange={(e) => setQuery(e.target.value)} />
          <div className="seg">
            {(['all', 'image', 'video', 'model'] as Kind[]).map((k) => (
              <button key={k} className={kind === k ? 'on' : ''} onClick={() => setKind(k)}>
                {k === 'all' ? 'All' : k === 'image' ? 'Img' : k === 'video' ? 'Vid' : 'GLB'}
              </button>
            ))}
          </div>
          {!tab && (
            <div className="seg" title="Layout (G)">
              <button className={persist.layout === 'folders' ? 'on' : ''} onClick={() => update((p) => ({ ...p, layout: 'folders' }))}>Folders</button>
              <button className={persist.layout === 'flow' ? 'on' : ''} onClick={() => update((p) => ({ ...p, layout: 'flow' }))}>Flow</button>
            </div>
          )}
          <div className="seg">
            <button className={mode === '2d' ? 'on' : ''} onClick={() => setMode('2d')}>2D</button>
            <button className={mode === '3d' ? 'on' : ''} onClick={() => setMode('3d')}>3D</button>
          </div>
          <button className={`ico${persist.blur ? ' on' : ''}`} title="Blur thumbnails (B)" onClick={() => update((p) => ({ ...p, blur: !p.blur }))}>◐</button>
          {desk && (
            <button className="ico foldbtn" title="Open folder" onClick={() => setFolderOpen(true)}>
              ▤ <span>folder</span>
            </button>
          )}
          <button className="ico" title="Rescan folders" onClick={() => void loadMedia(true).then(() => say('Rescanned'))}>↻</button>
          <button className="ico" title="Settings" onClick={() => setShowSettings(true)}>⚙</button>
          <button className="ico" title="Shortcuts (?)" onClick={() => setHelp(true)}>?</button>
        </div>
      </header>

      {(status === 'loading' || (scanning && !items.length)) && (
        <div className="center">Scanning folder…{scanCount > 0 ? ` ${scanCount.toLocaleString()} files found` : ''}</div>
      )}
      {status === 'ready' && !scanning && !items.length && !desk && (
        <div className="center">
          <p>No images found under the media root.</p>
          <p className="dim">Set MEDIA_ROOT or edit board.config.ts</p>
        </div>
      )}
      {status === 'ready' && !scanning && !items.length && desk && !folderOpen && (
        <div className="center">
          <p>This folder is empty.</p>
          <button onClick={() => setFolderOpen(true)}>Open another folder</button>
        </div>
      )}

      {mode === '2d' ? (
        <>
          <Viewport
            cam={cam}
            tiles={tiles}
            clusters={clusters}
            selected={selected}
            onSelect={(ids) => setSelected(new Set(ids))}
            onCommitMove={commitMove}
            onDrop={onDrop}
            onDropHover={setDropHover}
            onOpen={setLbId}
            onRenameFolder={askRenameFolder}
          />
          <Sidebar
            items={items}
            hidden={hidden}
            collapsed={!sidebar}
            dropHover={dropHover}
            onFly={flyToFolder}
            onToggleHidden={toggleHidden}
            onToggleCollapsed={() => setSidebar((s) => !s)}
            onRename={askRenameFolder}
            onDelete={askDeleteFolder}
          />
          <div className="zoombar">
            <button onClick={() => cam.zoomBy(1 / 1.35)}>−</button>
            <button onClick={() => cam.zoomBy(1.35)}>+</button>
            <button onClick={fitAll}>fit</button>
            <button onClick={() => update((p) => ({ ...p, overrides: { ...p.overrides, [boardKey]: {} } }))} title="Forget manual positions on this board">reset</button>
          </div>
          <Minimap cam={cam} tiles={tiles} />
        </>
      ) : (
        <Gallery3D items={activeItems} blur={persist.blur} onOpen={setLbId} />
      )}

      {selArr.length > 0 && mode === '2d' && (
        <div className="selbar">
          <b>{selArr.length} selected</b>
          {selArr.length === 1 && <button onClick={() => setLbId(selArr[0])}>Open</button>}
          {selArr.length === 1 && <button onClick={() => askRenameFile(selArr[0])}>Rename</button>}
          {selArr.length === 1 && isDesktop() && (
            <button onClick={() => void revealItem(selArr[0]).catch((e) => say(`Couldn’t open: ${e instanceof Error ? e.message : String(e)}`))}>
              Show in folder
            </button>
          )}
          <button className="danger" onClick={() => askDelete(selArr)}>Delete</button>
          {tab && <button onClick={removeFromTab}>Remove from tab</button>}
          <button onClick={() => setSelected(new Set())}>Clear</button>
          <span className="dim">drag onto a tab ↑</span>
        </div>
      )}

      {lbId && lbIndex >= 0 && <Lightbox list={lbList} index={lbIndex} onIndex={(i) => setLbId(lbList[i].id)} onClose={() => setLbId(null)} />}
      {desk && (
        <FolderGate
          open={folderOpen}
          onClose={() => setFolderOpen(false)}
          onChanged={() => {
            setFolderOpen(false);
            void loadMedia(true);
          }}
        />
      )}
      <UpdateToast />
      {toast && <div className="toast">{toast}</div>}
      {modal?.kind === 'delete' && (
        <ConfirmDialog
          title={modal.ids.length === 1 ? 'Delete this file?' : `Delete ${modal.ids.length} files?`}
          body="The files go to the trash — you can restore them later."
          yes="Yes, delete"
          no="No"
          danger
          onYes={() => void doDelete(modal.ids)}
          onNo={() => setModal(null)}
        />
      )}
      {modal?.kind === 'delete-folder' && (
        <ConfirmDialog
          title={`Delete folder "${modal.path.split('/').pop() || modal.path}"?`}
          body="The folder and everything inside it goes to the trash — you can restore it later."
          yes="Yes, delete"
          no="No"
          danger
          onYes={() => void doDeleteFolder(modal.path)}
          onNo={() => setModal(null)}
        />
      )}
      {modal?.kind === 'rename' && (
        <PromptDialog
          title={modal.isFolder ? 'Rename folder' : 'Rename file'}
          initial={modal.name}
          hint={modal.isFolder ? 'The folder will be renamed on your computer too.' : 'The file will be renamed on your computer too.'}
          onSubmit={(v) => void doRename(modal, v)}
          onCancel={() => setModal(null)}
        />
      )}
      {showSettings && <SettingsDialog settings={settings} onChange={setSettings} onClose={() => setShowSettings(false)} />}
      {help && (
        <div className="help" onClick={() => setHelp(false)}>
          <div onClick={(e) => e.stopPropagation()}>
            <h3>Shortcuts</h3>
            <dl>
              <dt>right-drag</dt><dd>pan anywhere (with inertia)</dd>
              <dt>left-drag a tile</dt><dd>move it (edges auto-scroll)</dd>
              <dt>left-click background</dt><dd>clear selection</dd>
              <dt>wheel / pinch</dt><dd>zoom to cursor</dd>
              <dt>drop tile on a tab</dt><dd>add to tab · drop on “+” = new tab</dd>
              <dt>shift + click / drag</dt><dd>multi-select / marquee</dd>
              <dt>double-click · Enter</dt><dd>open viewer (← → to browse)</dd>
              <dt>Space + drag · middle btn</dt><dd>pan even over tiles</dd>
              <dt>F</dt><dd>fit everything</dd>
              <dt>0 · + · −</dt><dd>100% · zoom in · zoom out</dd>
              <dt>G</dt><dd>layout: folders / flow</dd>
              <dt>3</dt><dd>2D ⇄ 3D</dd>
              <dt>B</dt><dd>blur thumbnails (hover to peek)</dd>
              <dt>/</dt><dd>search</dd>
              <dt>← ↑ ↓ →</dt><dd>pan the canvas (2D)</dd>
              <dt>Ctrl+A · Esc</dt><dd>select all · clear selection</dd>
              <dt>Del</dt><dd>move selected to trash (asks first)</dd>
              <dt>Alt+1…9</dt><dd>switch tab</dd>
              <dt>double-click tab</dt><dd>rename</dd>
            </dl>
          </div>
        </div>
      )}
    </div>
  );
}
