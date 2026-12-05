'use client';

import { useState } from 'react';
import type { TabDef } from '@/lib/types';

type Props = {
  tabs: TabDef[];
  active: string;
  dropHover: string | null;
  allCount: number;
  onSelect: (id: string) => void;
  onNew: () => void;
  onRename: (id: string, name: string) => void;
  onDelete: (id: string) => void;
};

export default function Tabs({ tabs, active, dropHover, allCount, onSelect, onNew, onRename, onDelete }: Props) {
  const [editing, setEditing] = useState<string | null>(null);
  return (
    <div className="tabs">
      <button data-drop="all" className={`tab${active === 'all' ? ' on' : ''}`} onClick={() => onSelect('all')}>
        All <em>{allCount}</em>
      </button>
      {tabs.map((t) => (
        <div
          key={t.id}
          data-drop={t.id}
          className={`tab${active === t.id ? ' on' : ''}${dropHover === t.id ? ' hot' : ''}`}
          onClick={() => onSelect(t.id)}
          onDoubleClick={() => setEditing(t.id)}
        >
          {editing === t.id ? (
            <input
              autoFocus
              defaultValue={t.name}
              onFocus={(e) => e.currentTarget.select()}
              onClick={(e) => e.stopPropagation()}
              onBlur={(e) => {
                onRename(t.id, e.currentTarget.value.trim() || t.name);
                setEditing(null);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
              }}
            />
          ) : (
            <span>{t.name}</span>
          )}
          <em>{t.ids.length}</em>
          <button
            className="x"
            title="Delete tab"
            onClick={(e) => {
              e.stopPropagation();
              if (confirm(`Delete tab "${t.name}"? (files stay untouched)`)) onDelete(t.id);
            }}
          >
            ×
          </button>
        </div>
      ))}
      <button data-drop="__new__" className={`tab plus${dropHover === '__new__' ? ' hot' : ''}`} onClick={onNew} title="New tab — or drop items here">
        +
      </button>
    </div>
  );
}
