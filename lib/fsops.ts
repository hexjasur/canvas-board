'use client';

import { isDesktop } from './desktop';

/**
 * File operations that change the user's real folder. The desktop app runs them
 * natively (Rust: recycle bin / rename); the web build goes through /api/fs.
 */

async function failFrom(res: Response): Promise<never> {
  throw new Error((await res.text()).trim() || `HTTP ${res.status}`);
}

/** Moves the file to the recycle bin / trash (recoverable). */
export async function trashItem(id: string): Promise<void> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('trash_item', { id });
    return;
  }
  const res = await fetch('/api/fs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ op: 'trash', id }),
  });
  if (!res.ok) await failFrom(res);
}

/** Opens the OS file manager on the item. Desktop only — the web build has no file manager to open. */
export async function revealItem(id: string): Promise<void> {
  if (!isDesktop()) return;
  const { invoke } = await import('@tauri-apps/api/core');
  await invoke('reveal_item', { id });
}

/** Moves a file or folder into another folder on disk ("" = the root itself). Returns the item's new id. */
export async function moveItem(id: string, destFolder: string): Promise<string> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<string>('move_item', { id, destFolder });
  }
  const res = await fetch('/api/fs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ op: 'move', id, destFolder }),
  });
  if (!res.ok) await failFrom(res);
  return ((await res.json()) as { id: string }).id;
}

/** Renames a file or folder on disk. Returns the item's new id (root-relative path). */
export async function renameItem(id: string, newName: string): Promise<string> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<string>('rename_item', { id, newName });
  }
  const res = await fetch('/api/fs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ op: 'rename', id, newName }),
  });
  if (!res.ok) await failFrom(res);
  return ((await res.json()) as { id: string }).id;
}
