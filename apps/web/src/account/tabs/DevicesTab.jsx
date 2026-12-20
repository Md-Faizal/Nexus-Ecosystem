import React from 'react';
import { Check, Laptop, LogOut, Smartphone } from 'lucide-react';
import {
  ConfirmActionButton,
  EmptyState,
  SectionError,
  formatDate,
} from '../accountHelpers';

export function DevicesTab({
  sessions,
  error,
  busyAction,
  onRetry,
  onRevokeSession,
  onRevokeAll,
}) {
  const otherCount = sessions.filter((s) => !s.is_current).length;

  return (
    <div className="space-y-4 content-in">
      <div className="flex items-center justify-between gap-3 px-1">
        <p className="text-[11px] font-mono uppercase tracking-[0.14em] text-slate-500 dark:text-slate-400">
          Devices &amp; sessions ({sessions.length})
        </p>

        {otherCount > 0 && (
          <ConfirmActionButton
            label={`Sign out others (${otherCount})`}
            confirmLabel="Sign out all"
            icon={LogOut}
            disabled={Boolean(busyAction)}
            onConfirm={onRevokeAll}
          />
        )}
      </div>

      <SectionError message={error} onRetry={onRetry} />

      {!error && sessions.length === 0 ? (
        <EmptyState
          icon={Laptop}
          title="No active sessions"
          description="Signed-in browsers and devices appear here when recorded."
        />
      ) : (
        <div className="squircle-surface overflow-hidden divide-y divide-slate-900/[0.06] dark:divide-white/[0.06]">
          {sessions.map((session) => {
            const isMobile = /mobile|android|iphone|ipad/i.test(
              `${session.device_type || ''} ${session.device_name || ''}`
            );
            const DeviceIcon = isMobile ? Smartphone : Laptop;
            return (
              <article
                key={session.id}
                className="p-4 sm:p-5 flex flex-col sm:flex-row sm:items-center gap-3 sm:gap-4"
              >
                <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
                  <DeviceIcon className="w-4 h-4" />
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="text-sm font-semibold text-slate-900 dark:text-white truncate">
                      {session.device_name || session.client_app || 'Device'}
                    </h3>
                    {session.is_current && (
                      <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-[#89ff00]/15 text-[#3f7d00] dark:text-[#89ff00]">
                        <Check className="w-3 h-3" /> Current
                      </span>
                    )}
                  </div>
                  <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                    {[session.device_type, session.client_app].filter(Boolean).join(' · ') || 'Browser session'}
                  </p>
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1 mt-1.5 text-[11px] font-mono text-slate-500 dark:text-slate-400">
                    <span>
                      {session.is_current
                        ? 'This device'
                        : `Last active: ${formatDate(session.last_seen)}`}
                    </span>
                    <span>Added: {formatDate(session.created_at)}</span>
                    {session.ip_address && <span>{session.ip_address}</span>}
                  </div>
                </div>

                {!session.is_current && (
                  <ConfirmActionButton
                    label="Sign out"
                    confirmLabel="Confirm"
                    icon={LogOut}
                    disabled={Boolean(busyAction)}
                    onConfirm={() => onRevokeSession(session)}
                  />
                )}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
