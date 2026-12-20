import React, { useState } from 'react';
import { AlertCircle, Layers3 } from 'lucide-react';

export function formatDate(value) {
  if (!value) return 'Not recorded';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(date);
}

export function readableEvent(value) {
  return String(value || 'Account event')
    .replaceAll('_', ' ')
    .replace(/\b\w/g, (letter) => letter.toUpperCase());
}

export function parseScopes(value) {
  if (Array.isArray(value)) return value.join(', ');
  if (typeof value !== 'string') return 'Standard';
  try {
    const parsed = JSON.parse(value);
    return Array.isArray(parsed) ? parsed.join(', ') : value;
  } catch {
    return value;
  }
}

export function SectionError({ message, onRetry }) {
  if (!message) return null;
  return (
    <div
      role="alert"
      className="flex items-center justify-between gap-3 px-4 py-3 rounded-2xl border border-rose-500/25 bg-rose-500/10 text-rose-600 dark:text-rose-300 text-xs"
    >
      <span className="flex items-center gap-2 min-w-0">
        <AlertCircle className="w-4 h-4 shrink-0" />
        <span className="truncate">{message}</span>
      </span>
      <button
        type="button"
        onClick={onRetry}
        className="underline font-medium shrink-0 cursor-pointer hover:opacity-80"
      >
        Retry
      </button>
    </div>
  );
}

export function EmptyState({ icon: Icon = Layers3, title, description }) {
  return (
    <div className="squircle-surface p-6 flex items-center gap-4">
      <div className="w-10 h-10 rounded-full liquid-glass-circle text-slate-500 dark:text-slate-400 shrink-0 pointer-events-none">
        <Icon className="w-4 h-4" />
      </div>
      <div className="min-w-0">
        <h3 className="text-sm font-semibold text-slate-900 dark:text-white">{title}</h3>
        <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">{description}</p>
      </div>
    </div>
  );
}

/**
 * Inline two-step confirm button (replaces window.confirm dialogs).
 */
export function ConfirmActionButton({
  label,
  confirmLabel = 'Confirm',
  icon: Icon,
  disabled,
  onConfirm,
  className = '',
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
          className="px-3 py-1.5 rounded-full text-xs font-semibold bg-rose-500 text-white hover:bg-rose-600 transition-colors cursor-pointer disabled:opacity-50"
        >
          {confirmLabel}
        </button>
        <button
          type="button"
          disabled={disabled}
          onClick={() => setArmed(false)}
          className="px-2.5 py-1.5 rounded-full text-xs font-medium text-slate-500 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white transition-colors cursor-pointer"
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
      className={`inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium border border-rose-500/25 text-rose-600 dark:text-rose-300 hover:bg-rose-500/10 transition-colors cursor-pointer shrink-0 disabled:opacity-50 ${className}`}
    >
      {Icon && <Icon className="w-3.5 h-3.5" />}
      <span>{label}</span>
    </button>
  );
}
