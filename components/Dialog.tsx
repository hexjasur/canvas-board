'use client';

import { useEffect, useRef, useState } from 'react';

/** Yes / No question. Enter = yes, Esc = no. */
export function ConfirmDialog({
  title,
  body,
  yes,
  no,
  danger,
  onYes,
  onNo,
}: {
  title: string;
  body?: string;
  yes: string;
  no: string;
  danger?: boolean;
  onYes: () => void;
  onNo: () => void;
}) {
  useEffect(() => {
    const kd = (e: KeyboardEvent) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        onYes();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        onNo();
      }
    };
    window.addEventListener('keydown', kd, true);
    return () => window.removeEventListener('keydown', kd, true);
  }, [onYes, onNo]);

  return (
    <div className="modal" onMouseDown={onNo}>
      <div className="mbox" role="dialog" aria-modal="true" onMouseDown={(e) => e.stopPropagation()}>
        <h3>{title}</h3>
        {body && <p>{body}</p>}
        <div className="mact">
          <button onClick={onNo}>{no}</button>
          <button className={danger ? 'danger' : 'primary'} onClick={onYes} autoFocus>
            {yes}
          </button>
        </div>
      </div>
    </div>
  );
}

/** Single-line text prompt (rename). Enter = save, Esc = cancel. */
export function PromptDialog({
  title,
  initial,
  hint,
  onSubmit,
  onCancel,
}: {
  title: string;
  initial: string;
  hint?: string;
  onSubmit: (value: string) => void;
  onCancel: () => void;
}) {
  const [val, setVal] = useState(initial);
  const [err, setErr] = useState<string | null>(null);
  const ref = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    // select the name without its extension so typing replaces just the name
    const dot = initial.lastIndexOf('.');
    el.setSelectionRange(0, dot > 0 ? dot : initial.length);
  }, [initial]);

  const submit = () => {
    const v = val.trim();
    if (!v) return setErr('Nom bo‘sh bo‘lmasligi kerak.');
    if (v === initial) return onCancel();
    onSubmit(v);
  };

  return (
    <div className="modal" onMouseDown={onCancel}>
      <div className="mbox" role="dialog" aria-modal="true" onMouseDown={(e) => e.stopPropagation()}>
        <h3>{title}</h3>
        <input
          ref={ref}
          className="minput"
          value={val}
          onChange={(e) => {
            setVal(e.target.value);
            setErr(null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') submit();
            else if (e.key === 'Escape') onCancel();
            e.stopPropagation();
          }}
        />
        {(err || hint) && <p className={err ? 'merr' : 'dim'}>{err ?? hint}</p>}
        <div className="mact">
          <button onClick={onCancel}>Bekor</button>
          <button className="primary" onClick={submit}>
            Saqlash
          </button>
        </div>
      </div>
    </div>
  );
}
