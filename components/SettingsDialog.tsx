'use client';

import type { Settings } from '@/lib/settings';

export default function SettingsDialog({
  settings,
  onChange,
  onClose,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
  onClose: () => void;
}) {
  return (
    <div className="modal" onMouseDown={onClose}>
      <div className="mbox wide" role="dialog" aria-modal="true" onMouseDown={(e) => e.stopPropagation()}>
        <h3>Sozlamalar</h3>

        <div className="sgroup">3D rejim · boshqaruv</div>
        <label className="srow">
          <span>
            Sichqoncha teskari (yuqoriga tortsa pastga qaraydi)
            <small>O‘yinlardagi “invert Y” kabi</small>
          </span>
          <input type="checkbox" checked={settings.invertY} onChange={(e) => onChange({ invertY: e.target.checked })} />
        </label>
        <label className="srow">
          <span>Sichqoncha chapga-o‘ngga teskari</span>
          <input type="checkbox" checked={settings.invertX} onChange={(e) => onChange({ invertX: e.target.checked })} />
        </label>
        <label className="srow">
          <span>
            Sichqoncha tezligi <b>{settings.mouseSens.toFixed(1)}×</b>
          </span>
          <input type="range" min={0.3} max={3} step={0.1} value={settings.mouseSens} onChange={(e) => onChange({ mouseSens: Number(e.target.value) })} />
        </label>
        <label className="srow">
          <span>
            Klaviatura yurish tezligi <b>{settings.moveSpeed.toFixed(1)}×</b>
            <small>Shift bosilganda yana tezlashadi</small>
          </span>
          <input type="range" min={0.3} max={3} step={0.1} value={settings.moveSpeed} onChange={(e) => onChange({ moveSpeed: Number(e.target.value) })} />
        </label>

        <div className="sgroup">Papkalar</div>
        <label className="srow">
          <span>
            Papka tanlanganda ichki papkalarni ham ko‘rsatish
            <small>O‘chiq bo‘lsa — faqat shu papkaning o‘z fayllari</small>
          </span>
          <input type="checkbox" checked={settings.includeSubfolders} onChange={(e) => onChange({ includeSubfolders: e.target.checked })} />
        </label>

        <div className="mact">
          <button className="primary" onClick={onClose}>
            Yopish
          </button>
        </div>
      </div>
    </div>
  );
}
