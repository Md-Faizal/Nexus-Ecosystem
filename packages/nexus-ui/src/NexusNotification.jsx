import React, { useEffect } from 'react';
import { AlertCircle, CheckCircle2, Info, X } from 'lucide-react';

const TONE_STYLES = {
  success: {
    wrap: 'bg-[#0e140c]/92 border-[#89ff00]/35 text-[#dcffb0]',
    dot: 'bg-[#89ff00] shadow-[0_0_8px_#89ff00]',
    Icon: CheckCircle2,
  },
  error: {
    wrap: 'bg-[#1a0d10]/92 border-rose-500/40 text-rose-200',
    dot: 'bg-rose-400 shadow-[0_0_8px_rgba(251,113,133,0.8)]',
    Icon: AlertCircle,
  },
  warning: {
    wrap: 'bg-[#1a150b]/92 border-amber-400/40 text-amber-200',
    dot: 'bg-amber-400 shadow-[0_0_8px_rgba(251,191,36,0.75)]',
    Icon: AlertCircle,
  },
  info: {
    wrap: 'bg-[#0c1118]/92 border-sky-400/35 text-sky-200',
    dot: 'bg-sky-400 shadow-[0_0_8px_rgba(56,189,248,0.75)]',
    Icon: Info,
  },
};

/**
 * Reusable floating toast / notification pill shared across Nexus apps.
 *
 * @param {{
 *   type?: 'success' | 'error' | 'warning' | 'info',
 *   message?: string,
 *   title?: string,
 *   duration?: number,
 *   onClose?: () => void,
 *   position?: 'top-right' | 'top-center' | 'bottom-right',
 *   className?: string,
 * }} props
 */
export function NexusNotification({
  type = 'info',
  message,
  title,
  duration = 4000,
  onClose,
  position = 'top-right',
  className = '',
}) {
  useEffect(() => {
    if (!message || !duration || duration <= 0 || !onClose) return undefined;
    const timer = window.setTimeout(() => onClose(), duration);
    return () => window.clearTimeout(timer);
  }, [message, title, type, duration, onClose]);

  if (!message && !title) return null;

  const tone = TONE_STYLES[type] || TONE_STYLES.info;
  const Icon = tone.Icon;
  const posClass =
    position === 'top-center'
      ? 'top-5 left-1/2 -translate-x-1/2'
      : position === 'bottom-right'
        ? 'bottom-5 right-5'
        : 'top-5 right-5';

  return (
    <div
      role={type === 'error' ? 'alert' : 'status'}
      aria-live={type === 'error' ? 'assertive' : 'polite'}
      className={`fixed ${posClass} z-[100] max-w-sm w-[calc(100vw-2rem)] sm:w-auto flex items-start gap-2.5 px-4 py-3 rounded-2xl border backdrop-blur-xl shadow-2xl text-xs transition-all ${tone.wrap} ${className}`}
    >
      <Icon className="w-4 h-4 shrink-0 mt-0.5 opacity-90" />
      <div className="min-w-0 flex-1 leading-relaxed">
        {title && <div className="font-semibold text-white">{title}</div>}
        {message && <div className="break-words">{message}</div>}
      </div>
      {onClose && (
        <button
          type="button"
          onClick={onClose}
          aria-label="Dismiss notification"
          className="p-0.5 rounded-md opacity-70 hover:opacity-100 hover:bg-white/10 transition cursor-pointer shrink-0"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      )}
    </div>
  );
}
