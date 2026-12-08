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
        <h3>Settings</h3>

        <div className="sgroup">3D mode · controls</div>
        <label className="srow">
          <span>
            Invert mouse Y (drag up to look down)
            <small>Like “invert Y” in games</small>
          </span>
          <input type="checkbox" checked={settings.invertY} onChange={(e) => onChange({ invertY: e.target.checked })} />
        </label>
        <label className="srow">
          <span>Invert mouse X (left/right)</span>
          <input type="checkbox" checked={settings.invertX} onChange={(e) => onChange({ invertX: e.target.checked })} />
        </label>
        <label className="srow">
          <span>
            Mouse sensitivity <b>{settings.mouseSens.toFixed(1)}×</b>
          </span>
          <input type="range" min={0.3} max={3} step={0.1} value={settings.mouseSens} onChange={(e) => onChange({ mouseSens: Number(e.target.value) })} />
        </label>
        <label className="srow">
          <span>
            Keyboard move speed <b>{settings.moveSpeed.toFixed(1)}×</b>
            <small>Shift makes it faster</small>
          </span>
          <input type="range" min={0.3} max={3} step={0.1} value={settings.moveSpeed} onChange={(e) => onChange({ moveSpeed: Number(e.target.value) })} />
        </label>

        <div className="sgroup">Folders</div>
        <label className="srow">
          <span>
            Show subfolders when a folder is selected
            <small>When off — only that folder’s own files</small>
          </span>
          <input type="checkbox" checked={settings.includeSubfolders} onChange={(e) => onChange({ includeSubfolders: e.target.checked })} />
        </label>

        <div className="mact">
          <button className="primary" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </div>
  );
}
