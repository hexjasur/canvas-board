export type MediaKind = 'image' | 'video' | 'model';

export type MediaItem = {
  /** posix path relative to the media root — unique id, also used in /api URLs */
  id: string;
  name: string;
  /** posix dir relative to root ('' = root) */
  folder: string;
  /** absolute path on disk (desktop only) */
  path?: string;
  kind: MediaKind;
  /** natural size in px (0 = unknown) */
  w: number;
  h: number;
  mtime: number;
  size: number;
};

export type Rect = { x: number; y: number; w: number; h: number };
export type Camera = { x: number; y: number; z: number };

export type TabDef = { id: string; name: string; ids: string[] };

export type LayoutMode = 'folders' | 'flow';

/** Everything that survives a reload (stored in .canvas-board/state.json + localStorage). */
export type Persisted = {
  v: 1;
  tabs: TabDef[];
  /** per-board manual positions: boardKey -> itemId -> {x,y} */
  overrides: Record<string, Record<string, { x: number; y: number }>>;
  /** hidden folder paths (prefix match) */
  hidden: string[];
  layout: LayoutMode;
  blur: boolean;
  cameras: Record<string, Camera>;
  activeTab: string;
};

export const DEFAULT_STATE: Persisted = {
  v: 1,
  tabs: [],
  overrides: {},
  hidden: [],
  layout: 'folders',
  blur: false,
  cameras: {},
  activeTab: 'all',
};
