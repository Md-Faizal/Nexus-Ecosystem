import React, { useState } from 'react';
import {
  Bot,
  Boxes,
  Cpu,
  Network,
  Package,
  Play,
  Power,
  RefreshCw,
  Server,
  Terminal,
  Thermometer,
  Trash2,
} from 'lucide-react';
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
  query,
  busyAction,
  onRefresh,
  refreshing,
  onNodeCommand,
  onNodeFeatures,
  onStoreAction,
  onOciTrigger,
  onPurgeDummy,
}) {
  const [sub, setSub] = useState('nodes');
  const [containerNames, setContainerNames] = useState({});
  const [modelNames, setModelNames] = useState({});
  const [pollIntervals, setPollIntervals] = useState({});
  const q = (query || '').trim().toLowerCase();

  const nodes = (fleetNodes || []).filter(
    (n) =>
      !q ||
      `${n.hostname || ''} ${n.node_id || ''} ${n.os || ''} ${n.status || ''}`.toLowerCase().includes(q)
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
                <h2 className="text-sm font-semibold text-white">Live Nodes ({nodes.length})</h2>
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
                description="Live telemetry appears when a Nexus CLI agent connects to the fleet mesh."
              />
            ) : (
              <div className="space-y-3">
                {nodes.map((n, i) => {
                  const id = n.node_id || n.hostname || `node-${i + 1}`;
                  const online = (n.status || '').toLowerCase() === 'online';
                  const canControl = online && n.authenticated === true;
                  const telemetry = online ? n.telemetry : null;
                  const cpu = telemetry?.cpu;
                  const memory = telemetry?.memory;
                  const network = telemetry?.network;
                  const gpu = telemetry?.gpu;
                  const ai = telemetry?.ai_engine;
                  const services = telemetry?.services || [];
                  const disks = telemetry?.disks || [];
                  const features = n.features || {};
                  const models = n.models || ai?.models || [];
                  const osSupported = ['linux', 'windows', 'macos'].some((os) =>
                    (n.os || '').toLowerCase().includes(os)
                  );
                  const commandBusy = Boolean(busyAction);
                  const dispatch = (action, args = []) => onNodeCommand(id, action, args);
                  const modelInput = modelNames[id] || '';
                  const containerInput = containerNames[id] || '';
                  const pollInterval = pollIntervals[id] || '';
                  const parsedPollInterval = Number(pollInterval);

                  return (
                    <article key={id} className="rounded-2xl border border-white/[0.07] bg-black/35 p-4 sm:p-5 space-y-4">
                      <header className="flex flex-wrap items-start justify-between gap-3">
                        <div className="min-w-0">
                          <div className="text-sm font-mono-code font-semibold text-white truncate">
                            {n.hostname || id}
                          </div>
                          <div className="text-[11px] font-mono-code text-slate-500 break-all">{id}</div>
                          <div className="mt-1 text-[11px] text-slate-400">
                            {[n.os, n.os_version, n.arch, n.agent_version ? `agent ${n.agent_version}` : null]
                              .filter(Boolean)
                              .join(' · ')}
                          </div>
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span
                            className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border ${
                              online
                                ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                                : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                            }`}
                          >
                            {(n.status || 'UNKNOWN').toUpperCase()}
                          </span>
                          {n.authenticated && (
                            <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code border border-sky-400/25 text-sky-300">
                              AUTHENTICATED
                            </span>
                          )}
                        </div>
                      </header>

                      {telemetry ? (
                        <>
                          <div className="flex flex-wrap gap-x-4 gap-y-1 text-[11px] font-mono-code text-slate-400">
                            {typeof telemetry.uptime_secs === 'number' && (
                              <span>Uptime {formatUptime(telemetry.uptime_secs)}</span>
                            )}
                            {typeof n.last_seen_secs === 'number' && <span>Heartbeat {n.last_seen_secs}s ago</span>}
                            {cpu?.model && <span>{cpu.model}</span>}
                            {typeof cpu?.logical_cores === 'number' && <span>{cpu.logical_cores} threads</span>}
                          </div>

                          <div className="grid grid-cols-1 md:grid-cols-2 gap-x-5 gap-y-3">
                            {typeof cpu?.usage_pct === 'number' && (
                              <UsageBar label="CPU" percent={cpu.usage_pct} />
                            )}
                            {typeof memory?.used_pct === 'number' && (
                              <UsageBar
                                label="Memory"
                                percent={memory.used_pct}
                                meta={`${formatBytes(memory.used_bytes)} / ${formatBytes(memory.total_bytes)}`}
                              />
                            )}
                            {disks.filter((disk) => typeof disk.used_pct === 'number').map((disk) => (
                              <UsageBar
                                key={`${disk.name}-${disk.mount_point}`}
                                label={`Disk ${disk.mount_point || disk.name}`}
                                percent={disk.used_pct}
                                meta={`${formatBytes(disk.used_bytes)} / ${formatBytes(disk.total_bytes)}`}
                              />
                            ))}
                          </div>

                          {(network || gpu || telemetry.thermals?.cpu_temp_c != null) && (
                            <div className="flex flex-wrap gap-x-4 gap-y-2 border-t border-white/[0.06] pt-3 text-[11px] font-mono-code text-slate-400">
                              {network && (
                                <span className="inline-flex items-center gap-1.5">
                                  <Network className="w-3.5 h-3.5 text-slate-500" />
                                  ↓ {formatBytes(network.rx_bytes_sec)}/s · ↑ {formatBytes(network.tx_bytes_sec)}/s
                                  {network.primary_ip ? ` · ${network.primary_ip}` : ''}
                                </span>
                              )}
                              {gpu && (
                                <span className="inline-flex items-center gap-1.5">
                                  <Cpu className="w-3.5 h-3.5 text-slate-500" />
                                  {gpu.name || gpu.vendor || 'GPU'}
                                  {typeof gpu.utilization_pct === 'number' ? ` · ${Math.round(gpu.utilization_pct)}%` : ''}
                                  {gpu.vram_total_mb ? ` · ${gpu.vram_used_mb || 0}/${gpu.vram_total_mb} MB VRAM` : ''}
                                </span>
                              )}
                              {telemetry.thermals?.cpu_temp_c != null && (
                                <span className="inline-flex items-center gap-1.5">
                                  <Thermometer className="w-3.5 h-3.5 text-slate-500" />
                                  CPU {telemetry.thermals.cpu_temp_c} °C
                                </span>
                              )}
                            </div>
                          )}

                          {services.length > 0 && (
                            <div className="space-y-2 border-t border-white/[0.06] pt-3">
                              <div className="text-[10px] font-mono-code uppercase tracking-wider text-slate-500">
                                Detected processes / service controls
                              </div>
                              <div className="flex flex-wrap gap-2">
                                {services.map((service) => (
                                  <div
                                    key={`${service.name}-${service.pid || ''}`}
                                    className="inline-flex items-center gap-2 rounded-xl border border-white/[0.07] bg-white/[0.025] px-2.5 py-1.5 text-[11px] font-mono-code text-slate-300"
                                  >
                                    <span>{service.name}{service.pid ? ` · PID ${service.pid}` : ''}</span>
                                    {canControl && osSupported && (
                                      <button
                                        type="button"
                                        disabled={commandBusy}
                                        onClick={() => dispatch('restart_service', [service.name])}
                                        className="text-[#89ff00] hover:text-white disabled:opacity-40"
                                      >
                                        Restart
                                      </button>
                                    )}
                                  </div>
                                ))}
                              </div>
                            </div>
                          )}

                          {ai && (
                            <div className="space-y-2 border-t border-white/[0.06] pt-3">
                              <div className="flex items-center gap-1.5 text-[11px] text-slate-300">
                                <Bot className="w-3.5 h-3.5 text-[#89ff00]" />
                                AI engine: {ai.engine || 'local'} · {ai.status || 'status unavailable'}
                                {ai.active_model ? ` · ${ai.active_model}` : ''}
                              </div>
                              {models.length > 0 && (
                                <div className="flex flex-wrap gap-2">
                                  {models.map((model) => (
                                    <div key={model} className="inline-flex items-center gap-2 rounded-xl border border-white/[0.07] px-2.5 py-1.5 text-[11px] font-mono-code text-slate-300">
                                      <span>{model}</span>
                                      {canControl && features.ai_bridge === true && (
                                        <>
                                          <button
                                            type="button"
                                            disabled={commandBusy}
                                            onClick={() => dispatch('ollama_load', [model])}
                                            className="text-[#89ff00] hover:text-white disabled:opacity-40"
                                          >
                                            Load
                                          </button>
                                          <button
                                            type="button"
                                            disabled={commandBusy}
                                            onClick={() => dispatch('ollama_unload', [model])}
                                            className="text-slate-400 hover:text-white disabled:opacity-40"
                                          >
                                            Unload
                                          </button>
                                        </>
                                      )}
                                    </div>
                                  ))}
                                </div>
                              )}
                            </div>
                          )}
                        </>
                      ) : (
                        <div className="rounded-xl border border-amber-400/15 bg-amber-400/[0.04] px-3 py-2 text-[11px] text-amber-200/80">
                          {online
                            ? 'Connected, waiting for the first telemetry report.'
                            : 'Offline — cached telemetry is hidden so stale readings are not presented as live.'}
                        </div>
                      )}

                      {Object.keys(features).length > 0 && (
                        <div className="space-y-2 border-t border-white/[0.06] pt-3">
                          <div className="text-[10px] font-mono-code uppercase tracking-wider text-slate-500">
                            Agent features · toggle sends remote configuration
                          </div>
                          <div className="flex flex-wrap gap-2">
                            {Object.entries(features).sort(([a], [b]) => a.localeCompare(b)).map(([feature, enabled]) => (
                              <button
                                key={feature}
                                type="button"
                                disabled={!canControl || commandBusy}
                                onClick={() => onNodeFeatures(id, { ...features, [feature]: !enabled })}
                                className={`rounded-full border px-2.5 py-1 text-[10px] font-mono-code disabled:opacity-40 ${
                                  enabled
                                    ? 'border-[#89ff00]/25 bg-[#89ff00]/[0.06] text-[#89ff00]'
                                    : 'border-white/[0.08] text-slate-500'
                                }`}
                                title={!canControl ? 'Feature controls require an online authenticated agent' : `Toggle ${feature}`}
                              >
                                {feature}: {enabled ? 'ON' : 'OFF'}
                              </button>
                            ))}
                          </div>
                          <div className="flex flex-wrap items-center gap-2">
                            <label htmlFor={`poll-interval-${id}`} className="text-[11px] text-slate-400">
                              Normal-mode poll interval (seconds)
                            </label>
                            <input
                              id={`poll-interval-${id}`}
                              type="number"
                              min="1"
                              max="3600"
                              step="1"
                              value={pollInterval}
                              onChange={(event) => setPollIntervals((current) => ({ ...current, [id]: event.target.value }))}
                              disabled={!canControl || commandBusy}
                              placeholder="Set interval"
                              className="w-36 rounded-full border border-white/[0.08] bg-black/30 px-3 py-1.5 text-xs text-white placeholder:text-slate-600 disabled:opacity-40"
                            />
                            <button
                              type="button"
                              disabled={
                                !canControl ||
                                commandBusy ||
                                !Number.isInteger(parsedPollInterval) ||
                                parsedPollInterval < 1 ||
                                parsedPollInterval > 3600
                              }
                              onClick={() => onNodeFeatures(id, features, parsedPollInterval)}
                              className="liquid-glass-pill rounded-full px-3 py-1.5 text-xs text-slate-200 disabled:opacity-40"
                            >
                              Apply interval
                            </button>
                          </div>
                          <div className="text-[10px] text-slate-500">
                            Live-watch polling uses a separate CLI setting and is not changed here.
                          </div>
                        </div>
                      )}

                      <div className="space-y-3 border-t border-white/[0.06] pt-3">
                        <div className="text-[10px] font-mono-code uppercase tracking-wider text-slate-500">
                          Remote controls · {canControl ? 'available' : 'requires online authenticated agent'}
                        </div>
                        {canControl && osSupported && (
                          <div className="flex flex-wrap gap-2">
                            <ConfirmButton
                              label="Reboot"
                              confirmLabel="Confirm reboot"
                              icon={Power}
                              disabled={commandBusy}
                              onConfirm={() => dispatch('reboot')}
                            />
                            <ConfirmButton
                              label="Shut down"
                              confirmLabel="Confirm shutdown"
                              icon={Power}
                              disabled={commandBusy}
                              onConfirm={() => dispatch('shutdown')}
                            />
                            <ConfirmButton
                              label="Sleep"
                              confirmLabel="Confirm sleep"
                              icon={Power}
                              disabled={commandBusy}
                              onConfirm={() => dispatch('sleep')}
                            />
                          </div>
                        )}

                        {canControl && features.docker === true && (
                          <div className="flex flex-wrap items-center gap-2">
                            <Boxes className="w-3.5 h-3.5 text-slate-500" />
                            <input
                              value={containerInput}
                              onChange={(event) => setContainerNames((current) => ({ ...current, [id]: event.target.value }))}
                              placeholder="Docker container name"
                              aria-label={`Docker container name for ${id}`}
                              className="min-w-0 flex-1 rounded-full border border-white/[0.08] bg-black/30 px-3 py-1.5 text-xs text-white placeholder:text-slate-600"
                            />
                            <button
                              type="button"
                              disabled={commandBusy || !containerInput.trim()}
                              onClick={() => dispatch('docker_restart', [containerInput.trim()])}
                              className="liquid-glass-pill rounded-full px-3 py-1.5 text-xs text-slate-200 disabled:opacity-40"
                            >
                              Restart container
                            </button>
                            <ConfirmButton
                              label="Docker prune"
                              confirmLabel="Confirm prune"
                              icon={Trash2}
                              disabled={commandBusy}
                              onConfirm={() => dispatch('docker_prune')}
                            />
                          </div>
                        )}

                        {canControl && features.ai_bridge === true && (
                          <div className="flex flex-wrap items-center gap-2">
                            <Bot className="w-3.5 h-3.5 text-slate-500" />
                            <input
                              value={modelInput}
                              onChange={(event) => setModelNames((current) => ({ ...current, [id]: event.target.value }))}
                              placeholder="Ollama model name"
                              aria-label={`Ollama model name for ${id}`}
                              className="min-w-0 flex-1 rounded-full border border-white/[0.08] bg-black/30 px-3 py-1.5 text-xs text-white placeholder:text-slate-600"
                            />
                            <button
                              type="button"
                              disabled={commandBusy || !modelInput.trim()}
                              onClick={() => dispatch('ollama_pull', [modelInput.trim()])}
                              className="liquid-glass-pill rounded-full px-3 py-1.5 text-xs text-slate-200 disabled:opacity-40"
                            >
                              Pull model
                            </button>
                          </div>
                        )}
                        {canControl && osSupported && (
                          <div className="text-[10px] text-slate-500">
                            Power and service actions run with the agent’s OS permissions. Sensor, GPU, and service data may be unavailable on some hosts.
                          </div>
                        )}
                      </div>
                    </article>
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
