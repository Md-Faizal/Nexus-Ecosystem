import React, { useState } from 'react';
import { AlertCircle, Check, Layers3 } from 'lucide-react';

export function formatDate(value) {
  if (!value) return 'Not recorded';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(date);
}

export function formatRelativeTime(value) {
  if (!value) return 'Unknown';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  const diffSec = Math.round((Date.now() - date.getTime()) / 1000);
  if (diffSec < 60) return 'Just now';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  if (diffSec < 604800) return `${Math.floor(diffSec / 86400)}d ago`;
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(date);
}

export function getDayBucket(value) {
  if (!value) return 'Earlier';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return 'Earlier';
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const diffDays = Math.round((startOfToday - startOfDate) / 86400000);
  if (diffDays <= 0) return 'Today';
  if (diffDays === 1) return 'Yesterday';
  if (diffDays <= 7) return 'Last 7 days';
  return 'Earlier';
}

export function readableEvent(value) {
  return String(value || 'Account event')
    .replaceAll('_', ' ')
    .replace(/\b\w/g, (letter) => letter.toUpperCase());
}

export function parseScopes(value) {
  if (Array.isArray(value)) return value.filter(Boolean);
  if (typeof value !== 'string') return ['standard'];
  try {
    const parsed = JSON.parse(value);
    if (Array.isArray(parsed)) return parsed.filter(Boolean);
  } catch {
    // ignore
  }
  return value.split(/[,\s]+/).filter(Boolean);
}

export function safeOriginFromUri(uri) {
  if (!uri || typeof uri !== 'string') return null;
  try {
    const u = new URL(uri);
    if (u.protocol === 'https:' || u.protocol === 'http:') return u.origin;
  } catch {
    // ignore
  }
  return null;
}

export function StatusPill({ enabled, onLabel = 'ON', offLabel = 'OFF' }) {
  return (
    <span
      className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono-code font-medium shrink-0 border ${
        enabled
          ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
          : 'bg-white/[0.04] border-white/[0.08] text-slate-400'
      }`}
    >
      {enabled && <Check className="w-2.5 h-2.5" />}
      {enabled ? onLabel : offLabel}
    </span>
  );
}

export function SectionError({ message, onRetry }) {
  if (!message) return null;
  return (
    <div
      role="alert"
      className="rounded-2xl border border-rose-500/25 bg-rose-500/10 px-4 py-3 flex items-center justify-between gap-3 text-xs text-rose-300"
    >
      <span className="flex items-center gap-2 min-w-0">
        <AlertCircle className="w-4 h-4 shrink-0" />
        <span className="truncate">{message}</span>
      </span>
      <button
        type="button"
        onClick={onRetry}
        className="font-medium underline hover:opacity-80 shrink-0 cursor-pointer"
      >
        Retry
      </button>
    </div>
  );
}

export function EmptyState({ icon: Icon = Layers3, title, description, action }) {
  return (
    <div className="rounded-2xl bg-black/35 border border-white/[0.07] p-6 flex flex-wrap items-center justify-between gap-4">
      <div className="flex items-center gap-3.5 min-w-0">
        <span className="h-10 w-10 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-slate-400">
          <Icon className="w-4 h-4" />
        </span>
        <div className="min-w-0">
          <h3 className="text-sm font-semibold text-white">{title}</h3>
          <p className="text-xs text-slate-400 mt-0.5">{description}</p>
        </div>
      </div>
      {action}
    </div>
  );
}

export function ConfirmButton({
  label,
  confirmLabel = 'Confirm',
  icon: Icon,
  disabled,
  onConfirm,
  tone = 'danger',
}) {
  const [armed, setArmed] = useState(false);

  if (armed) {
    return (
      <div className="flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          disabled={disabled}
          onClick={() => {
            setArmed(false);
            onConfirm();
          }}
          className={`px-3 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer disabled:opacity-50 ${
            tone === 'danger'
              ? 'bg-rose-500 text-white hover:bg-rose-600'
              : 'bg-[#89ff00] text-[#06080b] hover:bg-[#9eff2c]'
          }`}
        >
          {confirmLabel}
        </button>
        <button
          type="button"
          disabled={disabled}
          onClick={() => setArmed(false)}
          className="px-2.5 py-1.5 rounded-full text-xs text-slate-400 hover:text-white transition cursor-pointer"
        >
          Cancel
        </button>
      </div>
    );
  }

  return (
    <button
      type="button"
      disabled={disabled}
      onClick={() => setArmed(true)}
      className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium border transition cursor-pointer shrink-0 disabled:opacity-50 ${
        tone === 'danger'
          ? 'border-rose-500/25 text-rose-300 hover:bg-rose-500/10'
          : 'border-white/[0.1] text-slate-200 hover:border-[#89ff00]/40'
      }`}
    >
      {Icon && <Icon className="w-3.5 h-3.5" />}
      <span>{label}</span>
    </button>
  );
}
