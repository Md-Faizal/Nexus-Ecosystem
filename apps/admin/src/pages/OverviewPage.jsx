import React from 'react';
import {
  Activity,
  AlertTriangle,
  BookOpen,
  ChevronRight,
  HardDrive,
  Mail,
  RefreshCw,
  Server,
  ShieldAlert,
  UserRound,
} from 'lucide-react';
import { UsageBar, formatBytes, formatUptime } from '../components/ui';

export function OverviewPage({
  quorum,
  fleetNodes,
  services,
  messages,
  reportErrors,
  advanced,
  onNavigate,
  onRefresh,
  onOpenReportPreview,
  refreshing,
}) {
  const nodes = quorum?.candidates || quorum?.nodes || fleetNodes || [];
  const onlineNodes = nodes.filter((n) => (n.status || '').toLowerCase() === 'online').length;
  const runningServices = services.filter((s) => (s.status || '').toLowerCase() === 'running').length;
  const errorCount = reportErrors?.total_error_count || 0;
  const leaderName = quorum?.leader || nodes.find((n) => n.is_leader)?.name || nodes.find((n) => n.is_leader)?.node_id || '—';

  return (
    <div className="space-y-5">
      {/* KPI Summary Cards */}
      <section className="grid grid-cols-2 lg:grid-cols-4 gap-3">
        {[
          {
            id: 'cluster',
            icon: Server,
            label: 'Cluster nodes',
            value: nodes.length ? `${onlineNodes}/${nodes.length}` : '—',
            sub: quorum?.quorum_healthy ? `Leader: ${leaderName}` : 'Quorum syncing',
          },
          {
            id: 'services',
            icon: HardDrive,
            label: 'Services running',
            value: services.length ? `${runningServices}/${services.length}` : '—',
            sub: 'Docker & systemd',
          },
          {
            id: 'security',
            icon: ShieldAlert,
            label: 'System errors',
            value: errorCount,
            sub: errorCount > 0 ? 'Review reports' : 'Clean',
          },
          {
            id: 'settings',
            icon: Mail,
            label: 'Inbox messages',
            value: messages.length,
            sub: 'Portfolio contact',
          },
        ].map(({ id, icon: Icon, label, value, sub }) => (
          <button
            key={label}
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
            <div className="text-[11px] font-mono-code text-slate-500 mt-0.5 truncate">{sub}</div>
          </button>
        ))}
      </section>

      {/* Live Nodes */}
      <section className="squircle-surface p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Activity className="w-4 h-4 text-[#89ff00]" />
            <h2 className="text-sm font-semibold text-white">Live nodes</h2>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onRefresh}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 text-[#89ff00] ${refreshing ? 'animate-spin' : ''}`} />
              Refresh
            </button>
            <button
              type="button"
              onClick={() => onNavigate('cluster')}
              className="text-xs text-[#89ff00] hover:underline cursor-pointer"
            >
              Manage →
            </button>
          </div>
        </div>

        {nodes.length === 0 ? (
          <div className="rounded-xl bg-black/35 border border-white/[0.07] p-4 text-xs text-slate-400">
            No cluster nodes reported yet by <span className="font-mono-code">/api/quorum/status</span>.
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {nodes.map((n, i) => {
              const name = n.name || n.node_id || `node-${i + 1}`;
              const online = (n.status || '').toLowerCase() === 'online';
              const cpuPct = n.cpu?.usagePercent ?? n.cpu?.loadPercent ?? 0;
              const memPct = n.memory?.usedPercent ?? 0;
              const diskPct = n.disk?.usedPercent ?? 0;
              return (
                <div key={name} className="rounded-2xl border border-white/[0.07] bg-black/35 p-4 space-y-3">
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0">
                      <div className="text-sm font-mono-code font-semibold text-white truncate">{name}</div>
                      {advanced && (
                        <div className="text-[10px] font-mono-code text-slate-500 truncate">
                          {[n.role, n.ip, n.uptime ? `up ${formatUptime(n.uptime)}` : null].filter(Boolean).join(' · ')}
                        </div>
                      )}
                    </div>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border shrink-0 ${
                        online
                          ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                          : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                      }`}
                    >
                      {n.is_leader ? 'LEADER' : (n.status || 'UNKNOWN').toUpperCase()}
                    </span>
                  </div>
                  <div className="space-y-2">
                    <UsageBar label="CPU" percent={cpuPct} />
                    <UsageBar
                      label="RAM"
                      percent={memPct}
                      meta={n.memory?.totalBytes ? `${formatBytes(n.memory.usedBytes)} / ${formatBytes(n.memory.totalBytes)}` : undefined}
                    />
                    <UsageBar
                      label="DISK"
                      percent={diskPct}
                      meta={n.disk?.totalBytes ? `${formatBytes(n.disk.usedBytes)} / ${formatBytes(n.disk.totalBytes)}` : undefined}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Alerts & Quick Actions */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <section className="squircle-surface p-5 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <AlertTriangle className="w-4 h-4 text-[#89ff00]" />
              <h2 className="text-sm font-semibold text-white">Health &amp; errors</h2>
            </div>
            <button
              type="button"
              onClick={onOpenReportPreview}
              className="text-xs text-[#89ff00] hover:underline cursor-pointer"
            >
              Preview report →
            </button>
          </div>
          <div className="divide-y divide-white/[0.06] text-xs">
            <div className="py-2 flex items-center justify-between">
              <span className="text-slate-400">Total errors</span>
              <span className="font-mono-code font-semibold text-white">{errorCount}</span>
            </div>
            <div className="py-2 flex items-center justify-between">
              <span className="text-slate-400">SSH auth failures</span>
              <span className="font-mono-code font-semibold text-white">{reportErrors?.ssh_auth_failures || 0}</span>
            </div>
            <div className="py-2 flex items-center justify-between">
              <span className="text-slate-400">Systemd issues</span>
              <span className="font-mono-code font-semibold text-white">{reportErrors?.systemd?.length || 0}</span>
            </div>
            <div className="py-2 flex items-center justify-between">
              <span className="text-slate-400">Nginx issues</span>
              <span className="font-mono-code font-semibold text-white">{reportErrors?.nginx?.length || 0}</span>
            </div>
          </div>
        </section>

        <section className="squircle-surface p-5 space-y-3">
          <h2 className="text-sm font-semibold text-white">Ecosystem</h2>
          <div className="grid grid-cols-1 gap-2">
            <a
              href="https://docs.faizal.uk/"
              target="_blank"
              rel="noreferrer"
              className="rounded-xl border border-white/[0.07] bg-black/35 hover:border-[#89ff00]/35 px-3.5 py-2.5 flex items-center justify-between text-xs text-slate-200 transition"
            >
              <span className="inline-flex items-center gap-2">
                <BookOpen className="w-3.5 h-3.5 text-[#89ff00]" />
                Docs Hub
              </span>
              <ChevronRight className="w-4 h-4 text-slate-500" />
            </a>
            <a
              href="https://auth.faizal.uk/account"
              target="_blank"
              rel="noreferrer"
              className="rounded-xl border border-white/[0.07] bg-black/35 hover:border-[#89ff00]/35 px-3.5 py-2.5 flex items-center justify-between text-xs text-slate-200 transition"
            >
              <span className="inline-flex items-center gap-2">
                <UserRound className="w-3.5 h-3.5 text-[#89ff00]" />
                Account Center
              </span>
              <ChevronRight className="w-4 h-4 text-slate-500" />
            </a>
          </div>
        </section>
      </div>
    </div>
  );
}
