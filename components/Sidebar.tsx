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
  onFly: (path: string) => void;
  onToggleHidden: (path: string) => void;
};

export default function Sidebar({ items, hidden, onFly, onToggleHidden }: Props) {
  const tree = useMemo(() => buildTree(items), [items]);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (p: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (!n.delete(p)) n.add(p);
      return n;
    });

  const row = (n: Node, depth: number): React.ReactNode => {
    const kids = [...n.children.values()];
    const isOpen = open.has(n.path);
    const isHidden = hidden.some((h) => n.path === h || n.path.startsWith(`${h}/`));
    return (
      <div key={n.path}>
        <div className={`frow${isHidden ? ' off' : ''}`} style={{ paddingLeft: 8 + depth * 14 }}>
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
        {isOpen && kids.map((k) => row(k, depth + 1))}
      </div>
    );
  };

  return (
    <aside className="sidebar">
      <div className="shead">folders</div>
      {[...tree.children.values()].map((n) => row(n, 0))}
    </aside>
  );
}
