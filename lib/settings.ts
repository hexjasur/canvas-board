'use client';

import { useSyncExternalStore } from 'react';

export type Settings = {
  /** 3D: moving the mouse up turns the view down (game-style "inverted" look) */
  invertY: boolean;
  /** 3D: mouse left/right inverted */
  invertX: boolean;
  /** 3D mouse look speed multiplier */
  mouseSens: number;
  /** 3D keyboard fly speed multiplier (Shift adds on top of this) */
  moveSpeed: number;
  /** 2D: selecting a folder also shows its subfolders */
  includeSubfolders: boolean;
};

export const DEFAULT_SETTINGS: Settings = {
  invertY: false,
  invertX: false,
  mouseSens: 1,
  moveSpeed: 1,
  includeSubfolders: false,
};

const KEY = 'canvas-board:settings:v1';
let current: Settings = DEFAULT_SETTINGS;
let loaded = false;
const subs = new Set<() => void>();

function load(): Settings {
  if (loaded) return current;
  loaded = true;
  try {
    const raw = window.localStorage.getItem(KEY);
    if (raw) current = { ...DEFAULT_SETTINGS, ...JSON.parse(raw) };
  } catch {
    /* storage unavailable (private window) — defaults */
  }
  return current;
}

export function setSettings(patch: Partial<Settings>) {
  current = { ...load(), ...patch };
  try {
    window.localStorage.setItem(KEY, JSON.stringify(current));
  } catch {
    /* best-effort */
  }
  subs.forEach((f) => f());
}

const subscribe = (cb: () => void) => {
  subs.add(cb);
  return () => {
    subs.delete(cb);
  };
};
const getServer = () => DEFAULT_SETTINGS;

export function useSettings(): Settings {
  return useSyncExternalStore(subscribe, () => load(), getServer);
}
