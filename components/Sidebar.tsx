'use client';

import { useMemo, useState } from 'react';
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
  /** collapsed = shown as a slim rail (like a minimized window), not unmounted */
  collapsed: boolean;
  onFly: (path: string) => void;
  onToggleHidden: (path: string) => void;
  onToggleCollapsed: () => void;
};

export default function Sidebar({ items, hidden, collapsed, onFly, onToggleHidden, onToggleCollapsed }: Props) {
  const tree = useMemo(() => buildTree(items), [items]);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (p: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (!n.delete(p)) n.add(p);
      return n;
    });

  const row = (n: Node): React.ReactNode => {
    const kids = [...n.children.values()];
    const isOpen = open.has(n.path);
    const isHidden = hidden.some((h) => n.path === h || n.path.startsWith(`${h}/`));
    return (
      <div key={n.path} className="tnode">
        <div className={`frow${isHidden ? ' off' : ''}`}>
          <button className="chev" onClick={() => toggle(n.path)} style={{ visibility: kids.length ? 'visible' : 'hidden' }}>
            {isOpen ? '▾' : '▸'}
          </button>
          <button className="fname" onClick={() => onFly(n.path)} title={n.path}>
            {n.name}
          </button>
          <em>{n.count}</em>
          <button className="eye" onClick={() => onToggleHidden(n.path)} title={isHidden ? 'Show' : 'Hide'}>
            {isHidden ? '○' : '●'}
          </button>
        </div>
        {isOpen && kids.length > 0 && <div className="tkids">{kids.map((k) => row(k))}</div>}
      </div>
    );
  };

  if (collapsed) {
    return (
      <button className="sidebar-rail" onClick={onToggleCollapsed} title="Show folders ( \\ )">
        <span className="railicon">▤</span>
        <span>Folders</span>
      </button>
    );
  }

  return (
    <aside className="sidebar">
      <div className="shead">
        <span>Folders</span>
        <button className="scollapse" onClick={onToggleCollapsed} title="Collapse ( \\ )">
          −
        </button>
      </div>
      <div className="stree">{[...tree.children.values()].map((n) => row(n))}</div>
    </aside>
  );
}
