'use client';

import { useMemo, useRef, useState } from 'react';
import type { MediaItem } from '@/lib/types';

type Node = { name: string; path: string; count: number; children: Map<string, Node> };

function buildTree(items: MediaItem[]): Node {
  const root: Node = { name: '', path: '', count: 0, children: new Map() };
  for (const it of items) {
    let n = root;
    n.count++;
    if (!it.folder) continue;
    let acc = '';
    for (const seg of it.folder.split('/')) {
      acc = acc ? `${acc}/${seg}` : seg;
      let ch = n.children.get(seg);
      if (!ch) {
        ch = { name: seg, path: acc, count: 0, children: new Map() };
        n.children.set(seg, ch);
      }
      ch.count++;
      n = ch;
    }
  }
  return root;
}

type Props = {
  items: MediaItem[];
  hidden: string[];
  /** collapsed = a thin strip docked to the left edge, like a minimised window */
  collapsed: boolean;
  /** drop-target id currently under a dragged tile ("folder:<path>"), for the hover highlight */
  dropHover: string | null;
  onFly: (path: string) => void;
  onToggleHidden: (path: string) => void;
  onToggleCollapsed: () => void;
  onRename: (path: string) => void;
  onDelete: (path: string) => void;
};

export default function Sidebar({ items, hidden, collapsed, dropHover, onFly, onToggleHidden, onToggleCollapsed, onRename, onDelete }: Props) {
  const tree = useMemo(() => buildTree(items), [items]);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (p: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (!n.delete(p)) n.add(p);
      return n;
    });
  const clickTimer = useRef<number>(0);

  const row = (n: Node, depth: number): React.ReactNode => {
    const kids = [...n.children.values()];
    const isOpen = open.has(n.path);
    const isHidden = hidden.some((h) => n.path === h || n.path.startsWith(`${h}/`));
    const dropId = `folder:${n.path}`;
    return (
      <div key={n.path} className="tnode">
        <div
          className={`frow${isHidden ? ' off' : ''}${dropHover === dropId ? ' hot' : ''}`}
          data-drop={dropId}
          style={{ paddingLeft: 6 + depth * 12 }}
        >
          <button className="chev" onClick={() => toggle(n.path)} style={{ visibility: kids.length ? 'visible' : 'hidden' }}>
            {isOpen ? '▾' : '▸'}
          </button>
          <button
            className="fname"
            title={`${n.path} — double-click to rename`}
            onClick={() => {
              // a single click waits briefly, so a double-click can rename without flying the camera
              window.clearTimeout(clickTimer.current);
              clickTimer.current = window.setTimeout(() => onFly(n.path), 220);
            }}
            onDoubleClick={() => {
              window.clearTimeout(clickTimer.current);
              onRename(n.path);
            }}
          >
            {n.name}
          </button>
          <em>{n.count}</em>
          <button className="eye" onClick={() => onToggleHidden(n.path)} title={isHidden ? 'Show' : 'Hide'}>
            {isHidden ? '○' : '●'}
          </button>
          <button
            className="ftrash"
            onClick={(e) => {
              e.stopPropagation();
              onDelete(n.path);
            }}
            title="Delete this folder"
          >
            ✕
          </button>
        </div>
        {isOpen && kids.length > 0 && <div className="tkids">{kids.map((k) => row(k, depth + 1))}</div>}
      </div>
    );
  };

  if (collapsed) {
    return (
      <button className="sidebar-rail" onClick={onToggleCollapsed} title="Show folders ( \ )">
        <span className="railicon">›</span>
        <span className="railtext">Folders</span>
      </button>
    );
  }

  return (
    <aside className="sidebar">
      <div className="shead">
        <span>Folders</span>
        <button className="scollapse" onClick={onToggleCollapsed} title="Collapse ( \ )">
          ‹
        </button>
      </div>
      <div className="stree">{[...tree.children.values()].map((n) => row(n, 0))}</div>
    </aside>
  );
}
