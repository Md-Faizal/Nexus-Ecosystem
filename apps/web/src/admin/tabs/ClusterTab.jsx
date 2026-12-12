import React, { useState, useEffect, useCallback } from 'react';
import { motion } from 'framer-motion';
import { Server, Cpu, HardDrive, Database, Activity, ExternalLink, ShieldCheck, Zap, Settings2, Check, Vote, RefreshCw } from 'lucide-react';
import MetricCard from '../components/MetricCard';
import VmTelemetryChart from '../components/VmTelemetryChart';
import OciProvisionerCard from '../components/OciProvisionerCard';
import FleetMeshSection from '../components/FleetMeshSection';

export default function ClusterTab({ cluster, onOpenReportPreview }) {
  const primary = cluster?.primary || cluster?.master || {};
  const backup = cluster?.backup || cluster?.slave || {};
  const gcp = cluster?.gcp || {};

  const formatBytes = (bytes) => {
    if (!bytes || bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  };

  const formatUptime = (seconds) => {
    if (!seconds) return '0h 0m';
    const d = Math.floor(seconds / (3600 * 24));
    const h = Math.floor((seconds % (3600 * 24)) / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    if (d > 0) return `${d}d ${h}h ${m}m`;
    return `${h}h ${m}m`;
  };

  const primaryCpu = primary.cpu?.loadPercent ?? 0;
  const primaryMemUsed = primary.memory?.usedPercent ?? 0;
  const primaryDiskUsed = primary.disk?.usedPercent ?? 0;

  const backupCpu = backup.cpu?.loadPercent ?? 0;
  const backupMemUsed = backup.memory?.usedPercent ?? 0;
  const backupDiskUsed = backup.disk?.usedPercent ?? 0;

  const gcpCpu = gcp.cpu?.loadPercent ?? 0;
  const gcpMemUsed = gcp.memory?.usedPercent ?? 0;
  const gcpDiskUsed = gcp.disk?.usedPercent ?? 0;
  const gcpOnline = (gcp.status || 'offline').toLowerCase() === 'online';

  const DEFAULT_MONITORS = [
    { key: 'core', name: 'Nexus Core & Portfolio', url: 'https://faizal.uk/health', defaultId: '36vor', defaultStyle: 'v1' },
    { key: 'macos', name: 'macOS Business Suite', url: 'https://mac.faizal.uk/health', defaultId: '36vor', defaultStyle: 'v2' },
    { key: 'mail', name: 'Stalwart Mail (Web/JMAP)', url: 'https://mail.faizal.uk/health', defaultId: '36vor', defaultStyle: 'v3' },
  ];

  const [monitorIds, setMonitorIds] = useState(() => {
    try {
      const saved = JSON.parse(localStorage.getItem('nexus_betterstack_monitors') || '{}');
      return {
        core: saved.core || '36vor',
        macos: saved.macos || '36vor',
        mail: saved.mail || '36vor',
      };
    } catch {
      return { core: '36vor', macos: '36vor', mail: '36vor' };
    }
  });
  const [badgeStyles, setBadgeStyles] = useState(() => {
    try {
      const saved = JSON.parse(localStorage.getItem('nexus_betterstack_styles') || '{}');
      return {
        core: saved.core || 'v1',
        macos: saved.macos || 'v2',
        mail: saved.mail || 'v3',
      };
    } catch {
      return { core: 'v1', macos: 'v2', mail: 'v3' };
    }
  });
  const [editingMonitors, setEditingMonitors] = useState(false);
  const [quorumData, setQuorumData] = useState(null);
  const [quorumBusy, setQuorumBusy] = useState(false);
  const [quorumNotice, setQuorumNotice] = useState('');
  const quorumLeases = Array.isArray(quorumData?.leases)
    ? quorumData.leases
    : quorumData?.leases && typeof quorumData.leases === 'object'
    ? Object.values(quorumData.leases)
    : [];

  const getAuthHeaders = () => {
    const token = localStorage.getItem('nexus_auth_token') || localStorage.getItem('admin_token') || '';
    const authHeader = (token.startsWith('eyJ') || token.startsWith('nex_live_')) ? `Bearer ${token}` : token;
    return { Authorization: authHeader, 'Content-Type': 'application/json' };
  };

  const fetchQuorumStatus = useCallback(async () => {
    try {
      const res = await fetch('/api/quorum/status', { headers: getAuthHeaders() });
      if (res.ok) {
        const data = await res.json();
        setQuorumData(data);
      }
    } catch {
      // Ignore transient poll errors
    }
  }, []);

  useEffect(() => {
    fetchQuorumStatus();
    const t = setInterval(fetchQuorumStatus, 5000);
    return () => clearInterval(t);
  }, [fetchQuorumStatus]);

  const handleQuorumAction = async (endpoint, label) => {
    setQuorumBusy(true);
    setQuorumNotice('');
    try {
      const res = await fetch(endpoint, {
        method: 'POST',
        headers: getAuthHeaders(),
        body: JSON.stringify({ scope: 'cluster_leader' }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        setQuorumNotice(`${label}: Leader ${data.leader_id || data.election?.winner_id || 'updated'}`);
        await fetchQuorumStatus();
      } else {
        setQuorumNotice(data.error || `${label} failed`);
      }
    } catch (e) {
      setQuorumNotice(`${label} error: ${e.message}`);
    } finally {
      setQuorumBusy(false);
    }
  };

  const saveMonitorConfig = (nextIds, nextStyles) => {
    setMonitorIds(nextIds);
    setBadgeStyles(nextStyles);
    localStorage.setItem('nexus_betterstack_monitors', JSON.stringify(nextIds));
    localStorage.setItem('nexus_betterstack_styles', JSON.stringify(nextStyles));
  };

  return (
    <div className="space-y-8" style={{ display: 'flex', flexDirection: 'column', gap: '32px' }}>
      {/* Top Banner & Cockpit Access */}
      <div
        className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 rounded-3xl backdrop-blur-xl"
        style={{
          padding: '28px',
          backgroundColor: 'rgba(18, 19, 22, 0.85)',
          border: '1px solid rgba(255, 255, 255, 0.09)',
          boxShadow: '0 8px 32px 0 rgba(0, 0, 0, 0.45)',
          boxSizing: 'border-box'
        }}
      >
        <div>
          <div className="flex items-center gap-2 mb-1.5">
            <span className="w-2 h-2 rounded-full bg-[#55ff00] animate-pulse" />
            <span className="text-xs font-mono font-semibold text-[#55ff00] tracking-widest uppercase">
              High-Availability Cluster Telemetry
            </span>
          </div>
          <h2 className="text-xl sm:text-2xl font-bold text-white tracking-tight">
            Multi-Node Autonomous Infrastructure
          </h2>
          <p className="text-xs sm:text-sm text-neutral-400 mt-1 max-w-2xl leading-relaxed">
            Cloud-agnostic private cluster running compiled Rust microservices, memory-capped Docker containers, and live telemetry across primary and backup nodes.
          </p>
        </div>

        <div className="flex items-center gap-3 shrink-0">
          <button
            onClick={onOpenReportPreview}
            className="flex items-center gap-2 px-4 py-2.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-mono font-semibold text-white transition-all cursor-pointer"
          >
            <Zap className="w-4 h-4 text-[#55ff00]" />
            <span>24h Report</span>
          </button>
          <a
            href="https://cockpit.faizal.uk"
            target="_blank"
            rel="noopener noreferrer"
            className="flex items-center gap-2 px-4 py-2.5 rounded-xl bg-[#55ff00]/10 hover:bg-[#55ff00]/20 border border-[#55ff00]/30 text-xs font-mono font-semibold text-[#55ff00] transition-all"
          >
            <span>Cockpit Console</span>
            <ExternalLink className="w-3.5 h-3.5" />
          </a>
        </div>
      </div>

      {/* Real-Time Quorum & Failover Control Plane */}
      <div
        className="rounded-3xl backdrop-blur-xl"
        style={{
          padding: '22px 26px',
          backgroundColor: 'rgba(18, 19, 22, 0.85)',
          border: '1px solid rgba(85, 255, 0, 0.18)',
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
          <div className="flex items-center gap-2">
            <Vote className="w-4 h-4 text-[#55ff00]" />
            <span className="text-xs font-mono font-semibold text-white uppercase tracking-wider">
              Live Quorum &amp; Failover Control Plane
            </span>
            {quorumData?.all_clouds_dark && (
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-amber-500/20 text-amber-300 border border-amber-500/30">
                ALL CLOUDS DARK â€” EDGE SURVIVOR
              </span>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={fetchQuorumStatus}
              disabled={quorumBusy}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-white/5 hover:bg-white/10 border border-white/10 text-[11px] font-mono text-neutral-300 cursor-pointer"
            >
              <RefreshCw className="w-3.5 h-3.5" />
              <span>Sync</span>
            </button>
            <button
              onClick={() => handleQuorumAction('/api/quorum/elect', 'Quorum Election')}
              disabled={quorumBusy}
              className="px-3 py-1.5 rounded-lg bg-[#55ff00]/15 hover:bg-[#55ff00]/25 border border-[#55ff00]/30 text-[11px] font-mono font-semibold text-[#55ff00] cursor-pointer"
            >
              Run Quorum Election
            </button>
            <button
              onClick={() => handleQuorumAction('/api/quorum/litefs-promote', 'LiteFS + Leader Promote')}
              disabled={quorumBusy}
              className="px-3 py-1.5 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-[11px] font-mono font-semibold text-cyan-300 cursor-pointer"
            >
              Promote LiteFS + Leader
            </button>
          </div>
        </div>

        {quorumNotice && (
          <div className="mb-3 px-3 py-2 rounded-xl bg-white/5 border border-white/10 text-xs font-mono text-[#55ff00]">
            {quorumNotice}
          </div>
        )}

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          {(quorumData?.candidates || []).map((c) => {
            const isLeader = quorumLeases.some((l) => l.scope === 'cluster_leader' && l.leader_id === c.node_id);
            return (
              <div
                key={c.node_id}
                className={`p-3.5 rounded-2xl border ${
                  isLeader
                    ? 'bg-[#55ff00]/[0.06] border-[#55ff00]/35'
                    : 'bg-white/[0.03] border-white/10'
                }`}
              >
                <div className="flex items-center justify-between gap-2 mb-1.5">
                  <span className="text-xs font-bold text-white truncate">{c.node_id}</span>
                  <span
                    className={`px-2 py-0.5 rounded-full text-[10px] font-mono font-bold ${
                      isLeader
                        ? 'bg-[#55ff00]/20 text-[#55ff00]'
                        : c.online
                        ? 'bg-emerald-500/15 text-emerald-300'
                        : 'bg-red-500/15 text-red-400'
                    }`}
                  >
                    {isLeader ? 'LEADER' : c.online ? 'ONLINE' : 'OFFLINE'}
                  </span>
                </div>
                <div className="text-[11px] font-mono text-neutral-400">
                  Fitness: <strong className="text-white">{Number(c.fitness_pct || 0).toFixed(1)}%</strong> &bull; CPU: {Number(c.cpu_usage_pct || 0).toFixed(0)}% &bull; RAM: {Number(c.ram_used_pct || 0).toFixed(0)}%
                </div>
              </div>
            );
          })}
          {(!quorumData?.candidates || quorumData.candidates.length === 0) && (
            <div className="text-xs font-mono text-neutral-400 col-span-full">
              Waiting for live Quorum candidates from /api/quorum/status...
            </div>
          )}
        </div>
      </div>

      {/* Better Stack Live Uptime Monitors */}
      <div
        className="rounded-3xl backdrop-blur-xl"
        style={{
          padding: '22px 26px',
          backgroundColor: 'rgba(18, 19, 22, 0.85)',
          border: '1px solid rgba(255, 255, 255, 0.09)',
        }}
      >
        <div className="flex items-center justify-between gap-3 mb-4">
          <div className="flex items-center gap-2">
            <ShieldCheck className="w-4 h-4 text-[#55ff00]" />
            <span className="text-xs font-mono font-semibold text-white uppercase tracking-wider">
              Better Stack Uptime Monitors
            </span>
          </div>
          <button
            onClick={() => setEditingMonitors((v) => !v)}
            className="flex items-center gap-1.5 px-3 py-1 rounded-lg bg-white/5 hover:bg-white/10 border border-white/10 text-[11px] font-mono text-neutral-300 cursor-pointer transition-colors"
          >
            {editingMonitors ? <Check className="w-3.5 h-3.5 text-[#55ff00]" /> : <Settings2 className="w-3.5 h-3.5" />}
            <span>{editingMonitors ? 'Done' : 'Configure IDs'}</span>
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {DEFAULT_MONITORS.map((m) => {
            const id = monitorIds[m.key] || m.defaultId;
            const style = badgeStyles[m.key] || m.defaultStyle;
            const badgeSrc = `https://incidents.betterstack.com/status-badges/${style}/monitor/${encodeURIComponent(id)}.svg`;
            return (
              <div
                key={m.key}
                className="p-3.5 rounded-2xl bg-white/[0.03] border border-white/10 flex flex-col justify-between gap-3"
              >
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="text-xs font-semibold text-white">{m.name}</div>
                    <a
                      href={m.url}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="text-[11px] font-mono text-neutral-400 hover:text-[#55ff00] transition-colors break-all"
                    >
                      {m.url}
                    </a>
                  </div>
                </div>

                <div className="flex items-center justify-between gap-2">
                  <a
                    href="https://incidents.betterstack.com/?utm_source=status_badge"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-block"
                  >
                    <img src={badgeSrc} alt={`${m.name} Better Stack Badge`} className="h-6 w-auto" />
                  </a>
                  <span className="text-[10px] font-mono text-neutral-500 uppercase">{style} Â· {id}</span>
                </div>

                {editingMonitors && (
                  <div className="pt-2 border-t border-white/10 flex items-center gap-2">
                    <input
                      type="text"
                      value={id}
                      onChange={(e) => saveMonitorConfig({ ...monitorIds, [m.key]: e.target.value.trim() }, badgeStyles)}
                      placeholder="Monitor ID (e.g. 36vor)"
                      className="flex-1 min-w-0 px-2 py-1 rounded-lg bg-black/50 border border-white/15 text-[11px] font-mono text-white focus:border-[#55ff00]/60 focus:outline-none"
                    />
                    <select
                      value={style}
                      onChange={(e) => saveMonitorConfig(monitorIds, { ...badgeStyles, [m.key]: e.target.value })}
                      className="px-2 py-1 rounded-lg bg-black/50 border border-white/15 text-[11px] font-mono text-white focus:outline-none"
                    >
                      <option value="v1">v1</option>
                      <option value="v2">v2</option>
                      <option value="v3">v3</option>
                    </select>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* Temporary OCI Stack Capacity Hunter Telemetry */}
      <OciProvisionerCard />

      {/* Dynamic Edge & Workstation Fleet Mesh */}
      <FleetMeshSection />

      {/* NODE 1: PRIMARY */}
      <section className="space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-[#55ff00]/10 border border-[#55ff00]/20 text-[#55ff00]">
              <Server className="w-5 h-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h3 className="text-base sm:text-lg font-bold text-white leading-tight">
                  Node 01 // Primary Node // {primary.node || 'Primary Core'}
                </h3>
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-bold bg-[#55ff00]/15 text-[#55ff00] border border-[#55ff00]/30">
                  ONLINE
                </span>
              </div>
              <p className="text-xs font-mono text-neutral-400 mt-0.5">
                IP: <strong className="text-white">{primary.ip || '10.0.0.86'}</strong> &bull; OS: {primary.os || 'Ubuntu 24.04 LTS'} &bull; Uptime: {formatUptime(primary.uptime)}
              </p>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          <MetricCard
            title="CPU Utilization"
            value={`${primaryCpu}%`}
            subvalue={`${primary.cpu?.cores || 1} Cores Active`}
            percent={primaryCpu}
            icon={Cpu}
            badge="PRIMARY"
          />
          <MetricCard
            title="Memory Allocation"
            value={formatBytes(primary.memory?.usedBytes)}
            subvalue={`Total: ${formatBytes(primary.memory?.totalBytes)}`}
            percent={primaryMemUsed}
            icon={Activity}
            badge={`${primaryMemUsed}%`}
          />
          <MetricCard
            title="Root Storage"
            value={formatBytes(primary.disk?.usedBytes)}
            subvalue={`Free: ${formatBytes(primary.disk?.availBytes)}`}
            percent={primaryDiskUsed}
            icon={HardDrive}
            badge={`${primaryDiskUsed}%`}
          />
          <MetricCard
            title="Load Average"
            value={primary.cpu?.loadAvg ? primary.cpu.loadAvg.slice(0, 2).join(', ') : '0.12, 0.15'}
            subvalue="1m, 5m system load"
            icon={Database}
            badge="15m: 0.18"
            badgeColor="sky"
          />
        </div>

        {/* Detailed 24h Telemetry Chart for Node 01 */}
        <VmTelemetryChart
          nodeName="my-mac"
          roleLabel="Primary Stateful Core & Web Ingress"
          theme="neon"
          currentCpu={primaryCpu}
          currentRam={primaryMemUsed}
          currentDisk={primaryDiskUsed}
          ramUsedFormatted={formatBytes(primary.memory?.usedBytes)}
          ramTotalFormatted={formatBytes(primary.memory?.totalBytes)}
          diskUsedFormatted={formatBytes(primary.disk?.usedBytes)}
          diskTotalFormatted={formatBytes(primary.disk?.totalBytes)}
          history={primary.history}
          summary={primary.summary24h}
        />
      </section>

      {/* NODE 2: BACKUP */}
      <section className="space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-sky-500/10 border border-sky-500/20 text-sky-400">
              <Server className="w-5 h-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h3 className="text-base sm:text-lg font-bold text-white leading-tight">
                  Node 02 // Backup Node // {backup.node || 'Backup Worker'}
                </h3>
                <span className={`px-2 py-0.5 rounded-full text-[10px] font-mono font-bold ${
                  (backup.status || 'online').toLowerCase() === 'online'
                    ? 'bg-sky-500/15 text-sky-400 border border-sky-500/30'
                    : 'bg-red-500/15 text-red-400 border border-red-500/30'
                }`}>
                  {backup.status?.toUpperCase() || 'ONLINE'}
                </span>
              </div>
              <p className="text-xs font-mono text-neutral-400 mt-0.5">
                IP: <strong className="text-white">{backup.ip || '10.0.0.195'}</strong> &bull; OS: {backup.os || 'Ubuntu 26.04 LTS'} &bull; Role: Standby & On-Demand Services &bull; Uptime: {formatUptime(backup.uptime)}
              </p>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          <MetricCard
            title="CPU Utilization"
            value={`${backupCpu}%`}
            subvalue={`${backup.cpu?.cores || 2} Cores Active`}
            percent={backupCpu}
            icon={Cpu}
            badge="BACKUP"
            badgeColor="sky"
          />
          <MetricCard
            title="Memory Allocation"
            value={formatBytes(backup.memory?.usedBytes)}
            subvalue={`Total: ${formatBytes(backup.memory?.totalBytes)}`}
            percent={backupMemUsed}
            icon={Activity}
            badge={`${backupMemUsed}%`}
            badgeColor="sky"
          />
          <MetricCard
            title="Root Storage"
            value={formatBytes(backup.disk?.usedBytes)}
            subvalue={`Free: ${formatBytes(backup.disk?.availBytes)}`}
            percent={backupDiskUsed}
            icon={HardDrive}
            badge={`${backupDiskUsed}%`}
            badgeColor="sky"
          />
          <MetricCard
            title="Load Average"
            value={backup.cpu?.loadAvg ? backup.cpu.loadAvg.slice(0, 2).join(', ') : '0.05, 0.08'}
            subvalue="1m, 5m system load"
            icon={Database}
            badge="15m: 0.10"
            badgeColor="sky"
          />
        </div>

        {/* Detailed 24h Telemetry Chart for Node 02 */}
        <VmTelemetryChart
          nodeName="container-of-souls"
          roleLabel="Dedicated Compute Worker, Bloomberg & Game Engines"
          theme="sky"
          currentCpu={backupCpu}
          currentRam={backupMemUsed}
          currentDisk={backupDiskUsed}
          ramUsedFormatted={formatBytes(backup.memory?.usedBytes)}
          ramTotalFormatted={formatBytes(backup.memory?.totalBytes)}
          diskUsedFormatted={formatBytes(backup.disk?.usedBytes)}
          diskTotalFormatted={formatBytes(backup.disk?.totalBytes)}
          history={backup.history}
          summary={backup.summary24h}
        />
      </section>

      {/* NODE 3: GCP PROMETHEUS */}
      <section className="space-y-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-amber-500/10 border border-amber-500/20 text-amber-400">
              <Server className="w-5 h-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h3 className="text-base sm:text-lg font-bold text-white leading-tight">
                  Node 03 // GCP pro // {gcp.node || 'prometheus'}
                </h3>
                <span className={`px-2 py-0.5 rounded-full text-[10px] font-mono font-bold ${
                  gcpOnline
                    ? 'bg-amber-500/15 text-amber-400 border border-amber-500/30'
                    : 'bg-red-500/15 text-red-400 border border-red-500/30'
                }`}>
                  {gcp.status?.toUpperCase() || 'OFFLINE'}
                </span>
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-white/5 text-neutral-400 border border-white/10">
                  {gcp.cloud || 'GCP'} &bull; {gcp.region || 'us-central1-a'}
                </span>
              </div>
              <p className="text-xs font-mono text-neutral-400 mt-0.5">
                IP: <strong className="text-white">{gcp.ip || 'Dynamic / Tailscale'}</strong> &bull; OS: {gcp.os || 'Linux'} &bull; Role: {gcp.role || 'Quorum / Compute Node'} &bull; Uptime: {formatUptime(gcp.uptime)}
              </p>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4">
          <MetricCard
            title="CPU Utilization"
            value={`${gcpCpu}%`}
            subvalue={`${gcp.cpu?.cores || 2} vCPUs Active`}
            percent={gcpCpu}
            icon={Cpu}
            badge="GCP NODE"
            badgeColor="amber"
          />
          <MetricCard
            title="Memory Allocation"
            value={formatBytes(gcp.memory?.usedBytes)}
            subvalue={`Total: ${formatBytes(gcp.memory?.totalBytes)}`}
            percent={gcpMemUsed}
            icon={Activity}
            badge={`${gcpMemUsed}%`}
            badgeColor="amber"
          />
          <MetricCard
            title="Root Storage"
            value={formatBytes(gcp.disk?.usedBytes)}
            subvalue={`Free: ${formatBytes(gcp.disk?.availBytes)}`}
            percent={gcpDiskUsed}
            icon={HardDrive}
            badge={`${gcpDiskUsed}%`}
            badgeColor="amber"
          />
          <MetricCard
            title="Load Average"
            value={gcp.cpu?.loadAvg ? gcp.cpu.loadAvg.slice(0, 2).join(', ') : '0.00, 0.02'}
            subvalue="1m, 5m system load"
            icon={Database}
            badge="Always Free"
            badgeColor="amber"
          />
        </div>

        {/* Detailed 24h Telemetry Chart for Node 03 */}
        <VmTelemetryChart
          nodeName="prometheus"
          roleLabel="GCP pro &bull; Always-Free e2-micro"
          theme="amber"
          currentCpu={gcpCpu}
          currentRam={gcpMemUsed}
          currentDisk={gcpDiskUsed}
          ramUsedFormatted={formatBytes(gcp.memory?.usedBytes)}
          ramTotalFormatted={formatBytes(gcp.memory?.totalBytes)}
          diskUsedFormatted={formatBytes(gcp.disk?.usedBytes)}
          diskTotalFormatted={formatBytes(gcp.disk?.totalBytes)}
          history={gcp.history}
          summary={gcp.summary24h}
        />
      </section>
    </div>
  );
}
