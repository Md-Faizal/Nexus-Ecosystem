import React, { useState } from 'react';
import { Package, Play, RefreshCw, Server, Terminal, Trash2 } from 'lucide-react';
import {
  ConfirmButton,
  EmptyState,
  SubNavPills,
  UsageBar,
  formatBytes,
  formatUptime,
} from '../components/ui';

const SUB_TABS = [
  { id: 'nodes', label: 'Nodes' },
  { id: 'store', label: 'Store & Quorum' },
  { id: 'mesh', label: 'Mesh' },
];

export function ClusterPage({
  quorum,
  fleetNodes,
  storeApps,
  ociStatus,
  advanced,
  query,
  busyAction,
  onRefresh,
  refreshing,
  onStoreAction,
  onOciTrigger,
  onPurgeDummy,
}) {
  const [sub, setSub] = useState('nodes');
  const q = (query || '').trim().toLowerCase();

  const nodes = (quorum?.candidates || quorum?.nodes || fleetNodes || []).filter(
    (n) => !q || `${n.name || ''} ${n.node_id || ''} ${n.role || ''} ${n.status || ''}`.toLowerCase().includes(q)
  );
  const apps = (storeApps || []).filter(
    (a) => !q || `${a.name || ''} ${a.id || ''} ${a.description || ''}`.toLowerCase().includes(q)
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

      {sub === 'nodes' && (
        <div className="space-y-4">
          <section className="squircle-surface p-5 space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Server className="w-4 h-4 text-[#89ff00]" />
                <h2 className="text-sm font-semibold text-white">Quorum &amp; Nodes ({nodes.length})</h2>
              </div>
              {quorum?.term != null && (
                <span className="text-[11px] font-mono-code text-slate-400">
                  term {quorum.term} · {quorum.quorum_healthy ? 'healthy' : 'degraded'}
                </span>
              )}
            </div>

            {nodes.length === 0 ? (
              <EmptyState
                icon={Server}
                title="No nodes discovered"
                description="Nodes appear dynamically as they join the Quorum mesh."
              />
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                {nodes.map((n, i) => {
                  const id = n.name || n.node_id || `node-${i + 1}`;
                  const online = (n.status || '').toLowerCase() === 'online';
                  return (
                    <div key={id} className="rounded-2xl border border-white/[0.07] bg-black/35 p-4 space-y-3">
                      <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <div className="text-sm font-mono-code font-semibold text-white truncate">{id}</div>
                          <div className="text-[11px] font-mono-code text-slate-500 truncate">
                            {[n.role, n.provider, n.uptime ? `up ${formatUptime(n.uptime)}` : null].filter(Boolean).join(' · ') || 'Peer node'}
                          </div>
                        </div>
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border ${
                            online
                              ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                              : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                          }`}
                        >
                          {n.is_leader ? 'LEADER' : (n.status || 'UNKNOWN').toUpperCase()}
                        </span>
                      </div>
                      <div className="space-y-2">
                        <UsageBar label="CPU" percent={n.cpu?.usagePercent ?? n.cpu?.loadPercent ?? 0} />
                        <UsageBar
                          label="RAM"
                          percent={n.memory?.usedPercent ?? 0}
                          meta={n.memory?.totalBytes ? `${formatBytes(n.memory.usedBytes)} / ${formatBytes(n.memory.totalBytes)}` : undefined}
                        />
                        <UsageBar
                          label="DISK"
                          percent={n.disk?.usedPercent ?? 0}
                          meta={n.disk?.totalBytes ? `${formatBytes(n.disk.usedBytes)} / ${formatBytes(n.disk.totalBytes)}` : undefined}
                        />
                      </div>
                      {advanced && n.ip && (
                        <div className="text-[10px] font-mono-code text-slate-600 pt-1 border-t border-white/[0.06]">
                          addr: {n.ip}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          {ociStatus && (
            <section className="squircle-surface p-5 flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-0.5">
                <div className="text-sm font-semibold text-white">OCI Capacity Allocator</div>
                <div className="text-xs font-mono-code text-slate-400">
                  {ociStatus.status || ociStatus.message || 'Active'}
                </div>
              </div>
              <button
                type="button"
                disabled={Boolean(busyAction)}
                onClick={onOciTrigger}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer disabled:opacity-50"
              >
                <Play className="w-3.5 h-3.5 text-[#89ff00]" />
                Run check
              </button>
            </section>
          )}
        </div>
      )}

      {sub === 'store' && (
        <section className="squircle-surface p-3 sm:p-4 space-y-2">
          <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Store Catalog ({apps.length})
          </div>
          {apps.length === 0 ? (
            <EmptyState
              icon={Package}
              title="No store apps reported"
              description="Deployable apps from /api/store/apps appear here."
            />
          ) : (
            <div className="divide-y divide-white/[0.06]">
              {apps.map((app) => (
                <div
                  key={app.id}
                  className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="text-sm font-semibold text-white truncate">{app.name || app.id}</span>
                      {app.installed_version && (
                        <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code bg-[#89ff00]/10 border border-[#89ff00]/25 text-[#89ff00]">
                          v{app.installed_version}
                        </span>
                      )}
                    </div>
                    <div className="text-xs text-slate-400 truncate mt-0.5">{app.description || app.id}</div>
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      type="button"
                      disabled={Boolean(busyAction)}
                      onClick={() => onStoreAction(app.id, 'deploy')}
                      className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
                    >
                      Deploy
                    </button>
                    <button
                      type="button"
                      disabled={Boolean(busyAction)}
                      onClick={() => onStoreAction(app.id, 'restart')}
                      className="liquid-glass-pill px-3 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer disabled:opacity-50"
                    >
                      Restart
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {sub === 'mesh' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Terminal className="w-4 h-4 text-[#89ff00]" />
              <h2 className="text-sm font-semibold text-white">Fleet Mesh ({fleetNodes.length})</h2>
            </div>
            <ConfirmButton
              label="Purge dummy data"
              confirmLabel="Purge now"
              icon={Trash2}
              disabled={Boolean(busyAction)}
              onConfirm={onPurgeDummy}
            />
          </div>
          {fleetNodes.length === 0 ? (
            <EmptyState
              icon={Terminal}
              title="No mesh agents connected"
              description="Agents registered via /api/mesh/ws appear here."
            />
          ) : (
            <div className="divide-y divide-white/[0.06]">
              {fleetNodes.map((node, i) => {
                const name = node.name || node.node_id || node.id || `agent-${i + 1}`;
                return (
                  <div key={name} className="py-3 flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-sm font-mono-code font-medium text-white truncate">{name}</div>
                      <div className="text-[11px] font-mono-code text-slate-500 truncate">
                        {[node.os, node.arch, node.version].filter(Boolean).join(' · ') || 'Connected agent'}
                      </div>
                    </div>
                    <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code bg-[#89ff00]/10 border border-[#89ff00]/25 text-[#89ff00]">
                      {(node.status || 'ONLINE').toUpperCase()}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}
    </div>
  );
}
