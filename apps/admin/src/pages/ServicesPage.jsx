import React, { useState } from 'react';
import { HardDrive, Mail, Play, RefreshCw, RotateCcw, Square } from 'lucide-react';
import { EmptyState, SubNavPills } from '../components/ui';

const SUB_TABS = [
  { id: 'services', label: 'Services' },
  { id: 'mail', label: 'Mail Relay' },
];

export function ServicesPage({
  services,
  mailStatus,
  advanced,
  query,
  busyAction,
  refreshing,
  onRefresh,
  onServiceAction,
  onDrainMail,
}) {
  const [sub, setSub] = useState('services');
  const q = (query || '').trim().toLowerCase();
  const spoolQueue = mailStatus?.spool_queue;

  const filtered = services.filter(
    (s) =>
      !q ||
      `${s.name || ''} ${s.id || ''} ${s.node || ''} ${s.node_target || ''} ${s.status || ''}`
        .toLowerCase()
        .includes(q)
  );

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SubNavPills options={SUB_TABS} value={sub} onChange={setSub} />
        <button
          type="button"
          onClick={onRefresh}
          className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
        >
          <RefreshCw className={`w-3.5 h-3.5 text-[#89ff00] ${refreshing ? 'animate-spin' : ''}`} />
          Refresh
        </button>
      </div>

      {sub === 'services' && (
        <section className="squircle-surface p-3 sm:p-4 space-y-2">
          <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Active &amp; Managed Services ({filtered.length})
          </div>
          {filtered.length === 0 ? (
            <EmptyState
              icon={HardDrive}
              title="No services reported"
              description="Services discovered by /api/services appear here with live controls."
            />
          ) : (
            <div className="divide-y divide-white/[0.06]">
              {filtered.map((svc) => {
                const running = (svc.status || '').toLowerCase() === 'running';
                return (
                  <div
                    key={`${svc.id}-${svc.node || svc.node_target || ''}`}
                    className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
                  >
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-sm font-semibold text-white truncate">
                          {svc.name || svc.id}
                        </span>
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border ${
                            running
                              ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                              : 'bg-white/[0.04] border-white/[0.09] text-slate-400'
                          }`}
                        >
                          {(svc.status || 'UNKNOWN').toUpperCase()}
                        </span>
                      </div>
                      <div className="text-xs text-slate-400 truncate">
                        {[svc.node || svc.node_target, svc.control_type || svc.type].filter(Boolean).join(' · ')}
                        {advanced && svc.port ? <span className="font-mono-code text-slate-500"> · :{svc.port}</span> : null}
                      </div>
                      {advanced && svc.traffic_route && (
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">
                          {svc.traffic_route}
                        </div>
                      )}
                    </div>

                    <div className="flex items-center gap-1.5 shrink-0">
                      {!running ? (
                        <button
                          type="button"
                          disabled={Boolean(busyAction)}
                          onClick={() => onServiceAction(svc.id, 'start')}
                          className="liquid-glass-pill inline-flex items-center gap-1 px-3 py-1.5 rounded-full text-xs text-slate-200 cursor-pointer disabled:opacity-50"
                        >
                          <Play className="w-3 h-3 text-[#89ff00]" />
                          Start
                        </button>
                      ) : (
                        <>
                          <button
                            type="button"
                            disabled={Boolean(busyAction)}
                            onClick={() => onServiceAction(svc.id, 'restart')}
                            className="liquid-glass-pill inline-flex items-center gap-1 px-3 py-1.5 rounded-full text-xs text-slate-200 cursor-pointer disabled:opacity-50"
                          >
                            <RotateCcw className="w-3 h-3 text-[#89ff00]" />
                            Restart
                          </button>
                          <button
                            type="button"
                            disabled={Boolean(busyAction)}
                            onClick={() => onServiceAction(svc.id, 'stop')}
                            className="px-3 py-1.5 rounded-full text-xs font-medium border border-rose-500/25 text-rose-300 hover:bg-rose-500/10 transition cursor-pointer disabled:opacity-50 inline-flex items-center gap-1"
                          >
                            <Square className="w-3 h-3" />
                            Stop
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}

      {sub === 'mail' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Mail className="w-4 h-4 text-[#89ff00]" />
              <h2 className="text-sm font-semibold text-white">Mail Relay &amp; Spool</h2>
            </div>
            <button
              type="button"
              disabled={Boolean(busyAction)}
              onClick={onDrainMail}
              className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
            >
              Drain spool now
            </button>
          </div>
          <div className="divide-y divide-white/[0.06] text-xs">
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Pending spool</span>
              <span className="font-mono-code text-white">
                {spoolQueue?.pending ?? (refreshing ? 'Loading…' : 'Unavailable')}
              </span>
            </div>
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Sent</span>
              <span className="font-mono-code text-white">
                {spoolQueue?.sent ?? (refreshing ? 'Loading…' : 'Unavailable')}
              </span>
            </div>
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Failed</span>
              <span className="font-mono-code text-white">
                {spoolQueue?.failed ?? (refreshing ? 'Loading…' : 'Unavailable')}
              </span>
            </div>
          </div>
          {spoolQueue?.last_error && (
            <p className="text-xs text-rose-300 break-words" role="status">
              Latest relay error: {spoolQueue.last_error}
            </p>
          )}
        </section>
      )}
    </div>
  );
}
