import React, { useEffect, useState } from 'react';
import { Monitor, Moon, Sun } from 'lucide-react';

const MODES = ['system', 'light', 'dark'];
const STORAGE_KEY = 'nexus-theme-mode';

function applyThemeMode(mode) {
  const prefersDark =
    typeof window !== 'undefined' &&
    window.matchMedia &&
    window.matchMedia('(prefers-color-scheme: dark)').matches;
  const shouldBeDark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', shouldBeDark);
}

/**
 * Shared system/light/dark liquid-glass theme toggle matching docs.faizal.uk.
 */
export function ThemeModeToggle({ className = '' }) {
  const [mode, setMode] = useState(() => {
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY);
      if (saved === 'light' || saved === 'dark' || saved === 'system') return saved;
    } catch {
      // ignore storage errors
    }
    return 'dark';
  });

  useEffect(() => {
    applyThemeMode(mode);
    try {
      window.localStorage.setItem(STORAGE_KEY, mode);
    } catch {
      // ignore storage errors
    }
    if (mode !== 'system') return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => applyThemeMode('system');
    mq.addEventListener?.('change', handler);
    return () => mq.removeEventListener?.('change', handler);
  }, [mode]);

  const cycleMode = () => {
    const next = MODES[(MODES.indexOf(mode) + 1) % MODES.length];
    setMode(next);
  };

  const Icon = mode === 'light' ? Sun : mode === 'dark' ? Moon : Monitor;
  const label = `Theme: ${mode} (click to switch)`;

  return (
    <button
      type="button"
      onClick={cycleMode}
      title={label}
      aria-label={label}
      className={`liquid-glass-circle w-9 h-9 text-slate-500 dark:text-slate-300 hover:text-slate-900 dark:hover:text-white cursor-pointer shrink-0 ${className}`}
    >
      <Icon className="w-4 h-4" />
    </button>
  );
}

export default ThemeModeToggle;
