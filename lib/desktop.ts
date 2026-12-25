'use client';

/**
 * Thin wrapper around the desktop (Tauri) APIs. Every export is a no-op /
 * resolves to a harmless default when running as an ordinary web page, so
 * Board.tsx and friends can call these unconditionally.
 */

export type AppStateDto = {
  root: string | null;
  rootName: string | null;
  recents: { path: string; name: string; lastOpened: number }[];
};

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function core() {
  return import('@tauri-apps/api/core');
}

export async function getAppState(): Promise<AppStateDto | null> {
  if (!isDesktop()) return null;
  const { invoke } = await core();
  return invoke<AppStateDto>('get_app_state');
}

export async function pickFolder(): Promise<AppStateDto | null> {
  if (!isDesktop()) return null;
  const { invoke } = await core();
  return invoke<AppStateDto | null>('pick_folder');
}

export async function openRecent(path: string): Promise<AppStateDto | null> {
  if (!isDesktop()) return null;
  const { invoke } = await core();
  return invoke<AppStateDto>('open_recent', { path });
}

export async function removeRecent(path: string): Promise<AppStateDto | null> {
  if (!isDesktop()) return null;
  const { invoke } = await core();
  return invoke<AppStateDto>('remove_recent', { path });
}

/** Fires when the Rust side switches MEDIA_ROOT (picked, recent, or a folder dropped on the window). */
export async function onRootChanged(cb: (state: AppStateDto) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<AppStateDto>('canvas-board://root-changed', (e) => cb(e.payload));
}

export async function onCheckUpdatesRequested(cb: () => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen('canvas-board://check-updates', () => cb());
}

export type UpdateStatus =
  | { state: 'idle' }
  | { state: 'checking' }
  | { state: 'available'; version: string }
  | { state: 'downloading'; percent: number }
  | { state: 'ready' }
  | { state: 'uptodate' }
  | { state: 'error'; message: string };

/**
 * Checks for an update and, if one exists, downloads + installs it, reporting progress via `onStatus`.
 * `manual` = the user asked (tray menu): then every outcome is reported, including "up to date".
 * An automatic check at launch stays silent unless there is something to install.
 */
export async function checkForUpdate(onStatus: (s: UpdateStatus) => void, opts: { manual?: boolean } = {}): Promise<void> {
  if (!isDesktop()) return;
  const quiet = (s: UpdateStatus) => (opts.manual ? onStatus(s) : onStatus({ state: 'idle' }));
  // Linux ships as .deb, and Tauri's updater only supports AppImage there, so no in-app update.
  if (/Linux/i.test(navigator.userAgent) && !/Android/i.test(navigator.userAgent)) {
    quiet({ state: 'error', message: 'Automatic updates aren’t available on Linux — install the new .deb file.' });
    return;
  }
  if (opts.manual) onStatus({ state: 'checking' });
  try {
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check();
    if (!update) {
      quiet({ state: 'uptodate' });
      return;
    }
    onStatus({ state: 'available', version: update.version });
    let total = 0;
    let got = 0;
    await update.downloadAndInstall((ev) => {
      if (ev.event === 'Started') total = ev.data.contentLength ?? 0;
      else if (ev.event === 'Progress') {
        got += ev.data.chunkLength;
        onStatus({ state: 'downloading', percent: total ? Math.round((got / total) * 100) : 0 });
      } else if (ev.event === 'Finished') {
        onStatus({ state: 'ready' });
      }
    });
  } catch (e) {
    onStatus({ state: 'error', message: e instanceof Error ? e.message : String(e) });
  }
}

export async function relaunchApp(): Promise<void> {
  if (!isDesktop()) return;
  const { relaunch } = await import('@tauri-apps/plugin-process');
  await relaunch();
}

/** Everything the open folder contains, scanned natively by the Rust side. */
export type ScanResult = {
  root: string;
  rootPath: string;
  count: number;
  items: import('./types').MediaItem[];
  unreadable: number;
  truncated: boolean;
};

export async function scanMediaDesktop(): Promise<ScanResult> {
  const { invoke } = await core();
  return invoke<ScanResult>('scan_media');
}

export async function loadBoardStateDesktop<T = unknown>(): Promise<T | null> {
  const { invoke } = await core();
  return invoke<T | null>('load_board_state');
}

export async function saveBoardStateDesktop(json: string): Promise<void> {
  const { invoke } = await core();
  await invoke('save_board_state', { json });
}

/** Starts native thumbnail generation for these image ids; results arrive via onThumbsDesktop. */
export async function startThumbsDesktop(ids: string[]): Promise<void> {
  const { invoke } = await core();
  await invoke('start_thumbs', { ids });
}

export async function onThumbsDesktop(cb: (batch: [string, string, string][]) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<[string, string, string][]>('canvas-board://thumbs', (e) => cb(e.payload));
}

/** Running "files found so far" count while scan_media walks a large folder. */
export async function onScanProgress(cb: (count: number) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<number>('canvas-board://scan-progress', (e) => cb(e.payload));
}
