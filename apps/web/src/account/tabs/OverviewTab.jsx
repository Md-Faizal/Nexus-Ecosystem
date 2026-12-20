import React from 'react';
import {
  Activity,
  Check,
  ChevronRight,
  Copy,
  Fingerprint,
  KeyRound,
  Laptop,
  Layers3,
  ShieldCheck,
  UserRound,
} from 'lucide-react';

export function OverviewTab({ user, data, accountUrl, onCopy, onNavigate }) {
  const securityItems = [
    { label: 'Password', enabled: Boolean(user.has_password) },
    { label: 'Security PIN', enabled: Boolean(user.has_pin) },
    { label: 'Recovery question', enabled: Boolean(user.has_security_question) },
  ];
  const enabledCount = securityItems.filter((item) => item.enabled).length;

  return (
    <div className="space-y-4 content-in">
      {/* Identity Card */}
      <section className="squircle-surface p-5 sm:p-6">
        <div className="flex items-start sm:items-center gap-4">
          <div className="w-16 h-16 rounded-full overflow-hidden liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] text-2xl font-bold shrink-0 pointer-events-none">
            {user.avatar_url ? (
              <img src={user.avatar_url} alt="" className="w-full h-full object-cover" />
            ) : (
              user.full_name?.trim()?.[0]?.toUpperCase() || <UserRound className="w-7 h-7" />
            )}
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-lg sm:text-xl font-semibold text-slate-900 dark:text-white truncate">
                {user.full_name || 'Nexus User'}
              </h1>
              {user.status && (
                <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-medium border border-emerald-500/25 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300 capitalize">
                  <span className="w-1.5 h-1.5 rounded-full bg-emerald-500" />
                  {user.status}
                </span>
              )}
            </div>
            <p className="text-sm text-slate-500 dark:text-slate-400 truncate mt-0.5">
              {user.email}
            </p>
            <div className="flex flex-wrap items-center gap-2 mt-2.5">
              {user.username && (
                <span className="px-2.5 py-0.5 rounded-full text-[11px] font-mono bg-slate-900/[0.05] dark:bg-white/[0.06] text-slate-600 dark:text-slate-300">
                  @{user.username}
                </span>
              )}
              {user.role && (
                <span className="px-2.5 py-0.5 rounded-full text-[11px] font-mono uppercase bg-[#89ff00]/15 text-[#3f7d00] dark:text-[#89ff00]">
                  {user.role}
                </span>
              )}
              <span className="px-2.5 py-0.5 rounded-full text-[11px] font-mono bg-slate-900/[0.05] dark:bg-white/[0.06] text-slate-500 dark:text-slate-400">
                ID · {user.id}
              </span>
            </div>
          </div>

          <button
            type="button"
            onClick={() => onCopy(user.id, 'Account ID copied.')}
            title="Copy account ID"
            aria-label="Copy account ID"
            className="liquid-glass-circle w-9 h-9 text-slate-500 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white cursor-pointer shrink-0"
          >
            <Copy className="w-4 h-4" />
          </button>
        </div>
      </section>

      {/* Summary Counters */}
      <section className="grid grid-cols-3 gap-3">
        {[
          { id: 'apps', icon: Layers3, label: 'Apps', value: data.grants.length, err: data.errors.grants },
          { id: 'devices', icon: Laptop, label: 'Devices', value: data.sessions.length, err: data.errors.sessions },
          { id: 'activity', icon: Activity, label: 'Activity', value: data.activity.length, err: data.errors.activity },
        ].map(({ id, icon: Icon, label, value, err }) => (
          <button
            key={id}
            type="button"
            onClick={() => onNavigate(id)}
            className="squircle-surface p-4 text-left hover:border-slate-900/20 dark:hover:border-white/20 transition-all cursor-pointer group"
          >
            <div className="flex items-center justify-between">
              <Icon className="w-4 h-4 text-[#3f7d00] dark:text-[#89ff00]" />
              <ChevronRight className="w-4 h-4 text-slate-400 group-hover:translate-x-0.5 transition-transform" />
            </div>
            <div className="text-2xl font-semibold text-slate-900 dark:text-white mt-2.5 leading-none">
              {err ? '—' : value}
            </div>
            <div className="text-xs text-slate-500 dark:text-slate-400 mt-1.5">{label}</div>
          </button>
        ))}
      </section>

      {/* Security Checkup */}
      <section className="squircle-surface p-5">
        <div className="flex items-center justify-between gap-3 mb-3.5">
          <div className="flex items-center gap-2.5">
            <ShieldCheck className="w-4 h-4 text-[#3f7d00] dark:text-[#89ff00]" />
            <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
              Security checkup
            </h2>
          </div>
          <span className="text-xs font-mono text-slate-500 dark:text-slate-400">
            {enabledCount}/{securityItems.length} configured
          </span>
        </div>

        <div className="grid sm:grid-cols-3 gap-2">
          {securityItems.map((item) => (
            <button
              key={item.label}
              type="button"
              onClick={() => onNavigate('security')}
              className="flex items-center justify-between px-3.5 py-2.5 rounded-2xl border border-slate-900/[0.08] dark:border-white/[0.08] bg-slate-900/[0.025] dark:bg-white/[0.025] hover:bg-slate-900/[0.05] dark:hover:bg-white/[0.05] transition-colors cursor-pointer"
            >
              <span className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-200">
                <Fingerprint
                  className={`w-3.5 h-3.5 ${
                    item.enabled ? 'text-[#3f7d00] dark:text-[#89ff00]' : 'text-slate-400'
                  }`}
                />
                {item.label}
              </span>
              {item.enabled ? (
                <Check className="w-3.5 h-3.5 text-emerald-500" />
              ) : (
                <span className="text-[11px] text-slate-400">Set up</span>
              )}
            </button>
          ))}
        </div>

        {data.tokens.length > 0 && (
          <button
            type="button"
            onClick={() => onNavigate('security')}
            className="mt-3 w-full flex items-center justify-between px-3.5 py-2.5 rounded-2xl border border-slate-900/[0.07] dark:border-white/[0.07] text-xs text-slate-600 dark:text-slate-300 hover:bg-slate-900/[0.04] dark:hover:bg-white/[0.04] transition-colors cursor-pointer"
          >
            <span className="flex items-center gap-2">
              <KeyRound className="w-3.5 h-3.5 text-[#3f7d00] dark:text-[#89ff00]" />
              {data.tokens.length} personal access {data.tokens.length === 1 ? 'token' : 'tokens'}
            </span>
            <ChevronRight className="w-4 h-4 text-slate-400" />
          </button>
        )}
      </section>

      {/* Account URL */}
      <section className="squircle-surface px-5 py-4 flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[11px] font-mono uppercase tracking-wider text-slate-500 dark:text-slate-400">
            Account URL
          </div>
          <div className="text-xs sm:text-sm font-mono text-slate-900 dark:text-white truncate mt-0.5">
            {accountUrl}
          </div>
        </div>
        <button
          type="button"
          onClick={() => onCopy(accountUrl, 'Account link copied.')}
          className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-2 rounded-full text-xs font-medium text-slate-700 dark:text-slate-200 cursor-pointer shrink-0"
        >
          <Copy className="w-3.5 h-3.5" />
          Copy
        </button>
      </section>
    </div>
  );
}
