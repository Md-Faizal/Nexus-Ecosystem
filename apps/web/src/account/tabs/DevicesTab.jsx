import React, { useState } from 'react';
import { Check, Laptop, LogOut, Smartphone, Terminal } from 'lucide-react';
import {
  ConfirmButton,
  EmptyState,
  SectionError,
  formatDate,
  formatRelativeTime,
} from '../components/ui';

export function DevicesTab({
  sessions,
  error,
  advanced,
  busyAction,
  requestJson,
  onNotify,
  onRetry,
  onRevokeSession,
  onRevokeAll,
}) {
  const [userCode, setUserCode] = useState('');
  const [approving, setApproving] = useState(false);

  const currentSession = sessions.find((s) => s.is_current);
  const otherSessions = sessions.filter((s) => !s.is_current);

  const approveCliDevice = async (e) => {
    e.preventDefault();
    const code = userCode.trim();
    if (!code) {
      onNotify('error', 'Enter the code shown by your CLI.');
      return;
    }
    setApproving(true);
    try {
      await requestJson('/api/auth/device/approve', {
        method: 'POST',
        body: JSON.stringify({ user_code: code }),
      });
      setUserCode('');
      onNotify('success', 'CLI device authorized.');
    } catch (err) {
      onNotify('error', err.message || 'Invalid or expired device code.');
    } finally {
      setApproving(false);
    }
  };

  const renderSessionRow = (session) => {
    const isMobile = /mobile|android|iphone|ipad/i.test(
      `${session.device_type || ''} ${session.device_name || ''}`
    );
    const DeviceIcon = isMobile ? Smartphone : Laptop;

    return (
      <article
        key={session.id}
        className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
      >
        <div className="flex items-start gap-3 min-w-0">
          <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
            <DeviceIcon className="w-4 h-4" />
          </span>
          <div className="min-w-0 space-y-0.5">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="text-sm font-semibold text-white truncate">
                {session.device_name || session.client_app || 'Device'}
              </span>
              {session.is_current && (
                <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono-code font-semibold border bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]">
                  <Check className="w-2.5 h-2.5" />
                  THIS DEVICE
                </span>
              )}
            </div>
            <p className="text-xs text-slate-400 truncate">
              {[session.device_type, session.client_app].filter(Boolean).join(' · ') ||
                'Browser session'}
            </p>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] font-mono-code text-slate-500">
              <span>
                {session.is_current
                  ? 'Active now'
                  : `Last active ${formatRelativeTime(session.last_seen)}`}
              </span>
              {advanced && <span>Created {formatDate(session.created_at)}</span>}
              {session.ip_address && <span>{session.ip_address}</span>}
              {advanced && <span className="text-slate-600">{session.id}</span>}
            </div>
          </div>
        </div>

        {!session.is_current && (
          <ConfirmButton
            label="Sign out"
            confirmLabel="Confirm"
            icon={LogOut}
            disabled={Boolean(busyAction)}
            onConfirm={() => onRevokeSession(session)}
          />
        )}
      </article>
    );
  };

  return (
    <div className="space-y-5">
      <SectionError message={error} onRetry={onRetry} />

      {/* Current Session */}
      {currentSession && (
        <section className="squircle-surface p-3 sm:p-4">
          <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Current session
          </div>
          {renderSessionRow(currentSession)}
        </section>
      )}

      {/* Other Sessions */}
      <section className="squircle-surface p-3 sm:p-4 space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2 px-2 pb-2 border-b border-white/[0.06]">
          <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Other devices ({otherSessions.length})
          </h2>
          {otherSessions.length > 0 && (
            <ConfirmButton
              label={`Sign out all (${otherSessions.length})`}
              confirmLabel="Sign out all"
              icon={LogOut}
              disabled={Boolean(busyAction)}
              onConfirm={onRevokeAll}
            />
          )}
        </div>

        {!error && sessions.length === 0 ? (
          <EmptyState
            icon={Laptop}
            title="No active sessions recorded"
            description="Signed-in browsers and devices appear here as sessions are tracked."
          />
        ) : otherSessions.length === 0 ? (
          <div className="px-2 py-4 text-xs text-slate-500">
            You are only signed in on this device.
          </div>
        ) : (
          <div className="divide-y divide-white/[0.06]">{otherSessions.map(renderSessionRow)}</div>
        )}
      </section>

      {/* RFC 8628 CLI Device Authorization */}
      <section className="squircle-surface p-5 space-y-3">
        <div className="flex items-center gap-2">
          <Terminal className="w-4 h-4 text-[#89ff00]" />
          <h2 className="text-sm font-semibold text-white">Authorize a CLI device</h2>
        </div>
        <p className="text-xs text-slate-400">
          Enter the one-time user code displayed by a terminal or headless client to approve sign-in.
        </p>
        <form onSubmit={approveCliDevice} className="flex flex-col sm:flex-row gap-2">
          <input
            value={userCode}
            onChange={(e) => setUserCode(e.target.value.toUpperCase())}
            placeholder="ABCD-1234"
            maxLength={16}
            className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs font-mono-code tracking-widest text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50 uppercase"
          />
          <button
            type="submit"
            disabled={approving || !userCode.trim()}
            className="inline-flex items-center justify-center gap-1.5 px-5 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50 shrink-0"
          >
            {approving ? 'Authorizing…' : 'Approve device'}
          </button>
        </form>
      </section>
    </div>
  );
}
