import React from 'react';
import {
  Activity,
  ChevronRight,
  Copy,
  Fingerprint,
  KeyRound,
  Laptop,
  Layers3,
  Lock,
  ShieldCheck,
  Terminal,
  UserRound,
} from 'lucide-react';
import { StatusPill, formatRelativeTime, readableEvent } from '../components/ui';

export function OverviewTab({ user, data, advanced, accountUrl, onCopy, onNavigate }) {
  const securityChecks = [
    {
      id: 'password',
      label: 'Password',
      detail: user.has_password ? 'Password sign-in enabled' : 'No password configured',
      enabled: Boolean(user.has_password),
      icon: Lock,
    },
    {
      id: 'pin',
      label: 'Security PIN',
      detail: user.has_pin ? '4-digit quick verification active' : 'Add a 4-digit PIN',
      enabled: Boolean(user.has_pin),
      icon: Fingerprint,
    },
    {
      id: 'question',
      label: 'Recovery question',
      detail: user.has_security_question ? 'Backup recovery ready' : 'Set a recovery backup',
      enabled: Boolean(user.has_security_question),
      icon: ShieldCheck,
    },
  ];

  const configuredCount = securityChecks.filter((c) => c.enabled).length;
  const securityPct = Math.round((configuredCount / securityChecks.length) * 100);
  const recentEvents = data.activity.slice(0, 3);
  const otherSessions = data.sessions.filter((s) => !s.is_current).length;
  const alertCount = data.activity.filter((a) => a.status !== 'success').length;

  return (
    <div className="space-y-5">
      {/* Identity Card */}
      <section className="squircle-surface p-5 sm:p-6 space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-center gap-4">
          <div className="h-16 w-16 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-2xl font-bold text-[#89ff00] overflow-hidden shrink-0">
            {user.avatar_url ? (
              <img src={user.avatar_url} alt="" className="w-full h-full object-cover" />
            ) : (
              user.full_name?.trim()?.[0]?.toUpperCase() || <UserRound className="w-7 h-7" />
            )}
          </div>

          <div className="min-w-0 flex-1 space-y-1">
            <div className="flex items-center gap-2.5 flex-wrap">
              <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-white truncate">
                {user.full_name || 'Nexus Account'}
              </h1>
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code font-semibold border bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00] uppercase">
                {user.status || 'ACTIVE'}
              </span>
            </div>
            <p className="text-sm text-slate-400 truncate">{user.email}</p>
            <div className="flex flex-wrap items-center gap-2 pt-1 text-[11px] font-mono-code text-slate-400">
              {user.username && <span>@{user.username}</span>}
              {user.role && (
                <span className="px-2 py-0.5 rounded-full bg-white/[0.05] border border-white/[0.08] uppercase text-slate-300">
                  {user.role}
                </span>
              )}
              {advanced && <span className="text-slate-500">id: {user.id}</span>}
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => onCopy(user.id, 'Account ID copied')}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5 text-[#89ff00]" />
              Copy ID
            </button>
          </div>
        </div>
      </section>

      {/* Summary Counters */}
      <section className="grid grid-cols-1 sm:grid-cols-3 gap-3">
        {[
          {
            id: 'apps',
            icon: Layers3,
            label: 'Connected apps',
            value: data.errors.grants ? '—' : data.grants.length,
            sub: data.apps.length > 0 ? `${data.apps.length} in ecosystem` : 'Authorized services',
          },
          {
            id: 'devices',
            icon: Laptop,
            label: 'Signed-in devices',
            value: data.errors.sessions ? '—' : data.sessions.length,
            sub: otherSessions > 0 ? `${otherSessions} other active` : 'Only this device',
          },
          {
            id: 'activity',
            icon: Activity,
            label: 'Recent events',
            value: data.errors.activity ? '—' : data.activity.length,
            sub: alertCount > 0 ? `${alertCount} alert${alertCount === 1 ? '' : 's'}` : 'No alerts',
          },
        ].map(({ id, icon: Icon, label, value, sub }) => (
          <button
            key={id}
            type="button"
            onClick={() => onNavigate(id)}
            className="squircle-surface p-4 text-left hover:border-[#89ff00]/35 transition group cursor-pointer"
          >
            <div className="flex items-center justify-between">
              <span className="h-8 w-8 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center text-[#89ff00]">
                <Icon className="w-4 h-4" />
              </span>
              <ChevronRight className="w-4 h-4 text-slate-600 group-hover:text-[#89ff00] transition" />
            </div>
            <div className="text-2xl font-bold tracking-tight text-white mt-3">{value}</div>
            <div className="text-xs font-medium text-slate-300 mt-0.5">{label}</div>
            <div className="text-[11px] font-mono-code text-slate-500 mt-0.5">{sub}</div>
          </button>
        ))}
      </section>

      {/* Google-style Security Checkup */}
      <section className="squircle-surface p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <ShieldCheck className="w-4 h-4 text-[#89ff00]" />
            <h2 className="text-sm font-semibold text-white">Security checkup</h2>
          </div>
          <span className="text-[11px] font-mono-code text-slate-400">
            {configuredCount}/{securityChecks.length} configured ({securityPct}%)
          </span>
        </div>

        <div className="h-1.5 rounded-full bg-white/[0.06] overflow-hidden">
          <div
            className="h-full rounded-full bg-[#89ff00] transition-all duration-500"
            style={{ width: `${securityPct}%` }}
          />
        </div>

        <div className="divide-y divide-white/[0.06]">
          {securityChecks.map(({ id, label, detail, enabled, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => onNavigate('security')}
              className="w-full text-left py-3 px-2 -mx-2 rounded-xl flex items-center justify-between gap-3 hover:bg-white/[0.03] transition cursor-pointer group"
            >
              <div className="flex items-center gap-3 min-w-0">
                <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                  <Icon className="w-4 h-4" />
                </span>
                <div className="min-w-0">
                  <div className="text-sm font-medium text-white group-hover:text-[#89ff00] transition truncate">
                    {label}
                  </div>
                  <div className="text-xs text-slate-400 truncate">{detail}</div>
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <StatusPill enabled={enabled} onLabel="SET" offLabel="ACTION" />
                <ChevronRight className="w-4 h-4 text-slate-600 group-hover:text-[#89ff00] transition" />
              </div>
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 pt-1">
          <button
            type="button"
            onClick={() => onNavigate('security')}
            className="rounded-xl border border-white/[0.07] bg-black/35 hover:border-[#89ff00]/35 px-3.5 py-2.5 flex items-center justify-between gap-2 text-left transition cursor-pointer"
          >
            <span className="inline-flex items-center gap-2 text-xs text-slate-200">
              <KeyRound className="w-3.5 h-3.5 text-[#89ff00]" />
              Access tokens ({data.tokens.length})
            </span>
            <ChevronRight className="w-3.5 h-3.5 text-slate-500" />
          </button>
          <button
            type="button"
            onClick={() => onNavigate('devices')}
            className="rounded-xl border border-white/[0.07] bg-black/35 hover:border-[#89ff00]/35 px-3.5 py-2.5 flex items-center justify-between gap-2 text-left transition cursor-pointer"
          >
            <span className="inline-flex items-center gap-2 text-xs text-slate-200">
              <Terminal className="w-3.5 h-3.5 text-[#89ff00]" />
              Authorize CLI device
            </span>
            <ChevronRight className="w-3.5 h-3.5 text-slate-500" />
          </button>
        </div>
      </section>

      {/* Recent Activity Preview */}
      {recentEvents.length > 0 && (
        <section className="squircle-surface p-3 sm:p-4">
          <div className="flex items-center justify-between px-2 pb-2.5 border-b border-white/[0.06]">
            <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
              Recent activity
            </h2>
            <button
              type="button"
              onClick={() => onNavigate('activity')}
              className="text-xs text-[#89ff00] hover:underline cursor-pointer"
            >
              View all →
            </button>
          </div>
          <div className="divide-y divide-white/[0.05]">
            {recentEvents.map((ev) => {
              const ok = ev.status === 'success';
              return (
                <div key={ev.id} className="px-2 py-3 flex items-center justify-between gap-3">
                  <div className="flex items-center gap-3 min-w-0">
                    <span
                      className={`h-2 w-2 rounded-full shrink-0 ${
                        ok ? 'bg-[#89ff00]' : 'bg-amber-400'
                      }`}
                    />
                    <div className="min-w-0">
                      <div className="text-xs font-medium text-white truncate">
                        {readableEvent(ev.event)}
                      </div>
                      <div className="text-[11px] text-slate-500 truncate">
                        {ev.details || 'Account event'}
                      </div>
                    </div>
                  </div>
                  <span className="text-[11px] font-mono-code text-slate-500 shrink-0">
                    {formatRelativeTime(ev.timestamp)}
                  </span>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Account URL */}
      <section className="squircle-surface px-5 py-3.5 flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[11px] font-mono-code uppercase tracking-wider text-slate-500">
            Account URL
          </div>
          <div className="text-xs font-mono-code text-slate-200 truncate mt-0.5">{accountUrl}</div>
        </div>
        <button
          type="button"
          onClick={() => onCopy(accountUrl, 'Account URL copied')}
          className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer shrink-0"
        >
          <Copy className="w-3.5 h-3.5 text-[#89ff00]" />
          Copy
        </button>
      </section>
    </div>
  );
}
