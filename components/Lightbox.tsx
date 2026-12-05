'use client';

import { useEffect } from 'react';
import type { MediaItem } from '@/lib/types';
import { fileUrl } from '@/lib/urls';

const fmt = (b: number) => (b > 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.round(b / 1e3)} KB`);

export default function Lightbox({ list, index, onIndex, onClose }: { list: MediaItem[]; index: number; onIndex: (i: number) => void; onClose: () => void }) {
  const it = list[index];
  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if (e.key === 'ArrowRight') onIndex((index + 1) % list.length);
      else if (e.key === 'ArrowLeft') onIndex((index - 1 + list.length) % list.length);
    };
    window.addEventListener('keydown', kd);
    return () => window.removeEventListener('keydown', kd);
  }, [index, list.length, onIndex]);
  if (!it) return null;
  return (
    <div className="lightbox" onClick={onClose}>
      <div className="lbmedia" onClick={(e) => e.stopPropagation()}>
        {it.kind === 'image' ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img key={it.id} src={fileUrl(it)} alt={it.name} />
        ) : (
          <video key={it.id} src={fileUrl(it)} controls autoPlay loop />
        )}
      </div>
      <button className="lbnav l" onClick={(e) => { e.stopPropagation(); onIndex((index - 1 + list.length) % list.length); }}>‹</button>
      <button className="lbnav r" onClick={(e) => { e.stopPropagation(); onIndex((index + 1) % list.length); }}>›</button>
      <div className="lbinfo" onClick={(e) => e.stopPropagation()}>
        <b>{it.name}</b>
        <span>{it.folder || '/'}</span>
        <span>{it.w ? `${it.w}×${it.h}` : ''} · {fmt(it.size)} · {index + 1}/{list.length}</span>
      </div>
    </div>
  );
}
