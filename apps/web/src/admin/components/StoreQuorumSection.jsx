import React, { useState, useEffect, useCallback } from 'react';
import {
  Boxes,
  Cpu,
  Database,
  Download,
  Gamepad2,
  KeyRound,
  Layers,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sliders,
  Square,
  Vote,
  Zap,
} from 'lucide-react';

export default function StoreQuorumSection({ fetchWithAuth, showToast }) {
  const [apps, setApps] = useState([]);
  const [quorum, setQuorum] = useState(null);
  const [fleetNodes, setFleetNodes] = useState([]);
  const [loading, setLoading] = useState(true);
  const [busyKey, setBusyKey] = useState(null);
  const [catFilter, setCatFilter] = useState('all');
  const [targetNode, setTargetNode] = useState('');
  const [policyDraft, setPolicyDraft] = useState({
    policy: 'outage_only',
    cpu_threshold_pct: 85,
    ram_threshold_pct: 85,
    fitness_floor_pct: 45,
  });
  const [secretsModalApp, setSecretsModalApp] = useState(null);
  const [secretKeyInput, setSecretKeyInput] = useState('');
  const [secretValInput, setSecretValInput] = useState('');
  const [existingSecrets, setExistingSecrets] = useState({});

  const notify = (msg, type = 'success') => {
    if (showToast) showToast(msg, type);
  };

  const loadAll = useCallback(async () => {
    if (!fetchWithAuth) return;
    try {
      const [storeRes, quorumRes, nodesRes] = await Promise.all([
        fetchWithAuth('/api/store/apps'),
        fetchWithAuth('/api/quorum/status'),
        fetchWithAuth('/api/fleet/nodes'),
      ]);
      if (storeRes.ok) {
        const sData = await storeRes.json();
        setApps(sData.apps || []);
      }
      if (quorumRes.ok) {
        const qData = await quorumRes.json();
        setQuorum(qData);
        if (qData.policy) {
          setPolicyDraft({
            policy: qData.policy.policy || 'outage_only',
            cpu_threshold_pct: Number(qData.policy.cpu_threshold_pct ?? 85),
            ram_threshold_pct: Number(qData.policy.ram_threshold_pct ?? 85),
            fitness_floor_pct: Number(qData.policy.fitness_floor_pct ?? 45),
          });
        }
      }
      if (nodesRes.ok) {
        const nData = await nodesRes.json();
        if (Array.isArray(nData)) setFleetNodes(nData);
      }
    } catch (err) {
      console.error('Store/Quorum fetch failed:', err);
    } finally {
      setLoading(false);
    }
  }, [fetchWithAuth]);

  useEffect(() => {
    loadAll();
    const timer = setInterval(loadAll, 8000);
    return () => clearInterval(timer);
  }, [loadAll]);

  const handleDeploy = async (appId, overrideNode = null) => {
    const key = `deploy-${appId}-${overrideNode || 'auto'}`;
    setBusyKey(key);
    try {
      const nodeToUse = overrideNode || (targetNode.trim() ? targetNode.trim() : null);
      const res = await fetchWithAuth(`/api/store/apps/${appId}/deploy`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ node_id: nodeToUse, start_after_install: true }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        notify(data.message || `Deployed ${appId}`);
        loadAll();
      } else {
        notify(data.error || `Failed deploying ${appId}`, 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
    }
  };

  const handleAppAction = async (appId, action, overrideNode = null) => {
    const key = `act-${appId}-${action}-${overrideNode || 'auto'}`;
    setBusyKey(key);
    try {
      const nodeToUse = overrideNode || (targetNode.trim() ? targetNode.trim() : null);
      const res = await fetchWithAuth(`/api/store/apps/${appId}/action`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ node_id: nodeToUse, action }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        notify(`${appId}: '${action}' dispatched to ${data.node_id || 'leader'}`);
        loadAll();
      } else {
        notify(data.error || `Failed '${action}' on ${appId}`, 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
    }
  };

  const handleRunElection = async (scope = 'cluster_leader', preferredNodeId = null) => {
    setBusyKey(`elect-${scope}-${preferredNodeId || 'auto'}`);
    try {
      const res = await fetchWithAuth('/api/quorum/elect', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ scope, preferred_node_id: preferredNodeId }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        notify(`Quorum term ${data.election?.term}: elected ${data.election?.winner_id}`);
        loadAll();
      } else {
        notify(data.error || 'Quorum election failed', 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
    }
  };

  const handleSavePolicy = async () => {
    setBusyKey('save-policy');
    try {
      const res = await fetchWithAuth('/api/quorum/policy', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          policy: policyDraft.policy,
          cpu_threshold_pct: Number(policyDraft.cpu_threshold_pct),
          ram_threshold_pct: Number(policyDraft.ram_threshold_pct),
          fitness_floor_pct: Number(policyDraft.fitness_floor_pct),
        }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        notify(`Saved overflow policy: ${data.policy?.policy}`);
        loadAll();
      } else {
        notify(data.error || 'Failed to save quorum policy', 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
    }
  };

  const openSecrets = async (app) => {
    setSecretsModalApp(app);
    setSecretKeyInput('');
    setSecretValInput('');
    try {
      const res = await fetchWithAuth(`/api/store/apps/${app.id}/secrets`);
      if (res.ok) {
        const d = await res.json();
        setExistingSecrets(d.secrets || {});
      }
    } catch {
      setExistingSecrets({});
    }
  };

  const saveSecret = async (e) => {
    e.preventDefault();
    if (!secretsModalApp || !secretKeyInput.trim()) return;
    try {
      const res = await fetchWithAuth(`/api/store/apps/${secretsModalApp.id}/secrets`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          env_key: secretKeyInput.trim(),
          env_value: secretValInput,
        }),
      });
      const d = await res.json();
      if (res.ok && d.success) {
        notify(`Saved secret ${secretKeyInput.trim()} for ${secretsModalApp.id}`);
        setSecretKeyInput('');
        setSecretValInput('');
        openSecrets(secretsModalApp);
      } else {
        notify(d.error || 'Secret save failed', 'error');
      }
    } catch (err) {
      notify(err.message, 'error');
    }
  };

  const filteredApps = apps.filter((a) => catFilter === 'all' || a.category === catFilter);
  const clusterLeader = quorum?.leases?.cluster_leader;
  const candidates = quorum?.candidates || [];

  return (
    <div className="space-y-6">
      {/* ─── QUORUM VOTING & HOME PC OVERFLOW POLICY ─── */}
      <div
        className="rounded-3xl p-6 backdrop-blur-xl space-y-5"
        style={{
          backgroundColor: 'rgba(14, 15, 19, 0.92)',
          border: '1px solid rgba(255, 255, 255, 0.09)',
          boxShadow: '0 8px 32px rgba(0, 0, 0, 0.45)',
        }}
      >
        <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
          <div>
            <div className="flex items-center gap-2 mb-1">
              <Vote className="w-4 h-4 text-[#89ff00]" />
              <span className="text-xs font-mono font-bold text-[#89ff00] uppercase tracking-wider">
                Score-Weighted Quorum & Failover Policy
              </span>
              {quorum && (
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-white/10 text-neutral-200 border border-white/10">
                  TERM {quorum.term}
                </span>
              )}
              {quorum?.all_clouds_dark ? (
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-bold bg-rose-500/20 text-rose-300 border border-rose-500/30">
                  ALL 3 CLOUDS DARK
                </span>
              ) : (
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                  CLOUD QUORUM HEALTHY
                </span>
              )}
            </div>
            <h3 className="text-lg font-bold text-white">
              Active Leader:{' '}
              <span className="text-cyan-400 font-mono">
                {clusterLeader
                  ? `${clusterLeader.leader_id} (${clusterLeader.leader_tier} • ${Number(clusterLeader.score || 0).toFixed(1)}% • epoch ${clusterLeader.db_epoch})`
                  : 'Evaluating…'}
              </span>
            </h3>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={() => handleRunElection('cluster_leader')}
              disabled={!!busyKey}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-purple-500/20 hover:bg-purple-500/30 text-purple-200 border border-purple-500/40 text-xs font-mono font-semibold cursor-pointer disabled:opacity-50"
            >
              <Zap className="w-3.5 h-3.5" />
              <span>Run Quorum Vote</span>
            </button>
            <button
              onClick={loadAll}
              className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-mono text-neutral-300 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
              <span>Sync</span>
            </button>
          </div>
        </div>

        {/* Home PC Policy Controls */}
        <div className="p-4 rounded-2xl bg-white/[0.03] border border-white/10 flex flex-col xl:flex-row xl:items-center justify-between gap-4">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs font-mono text-neutral-400 flex items-center gap-1.5 mr-1">
              <Sliders className="w-3.5 h-3.5 text-cyan-400" />
              Edge Core-3 Overflow Policy:
            </span>
            <button
              onClick={() => setPolicyDraft((p) => ({ ...p, policy: 'outage_only' }))}
              className={`px-3 py-1.5 rounded-lg text-xs font-mono transition-all cursor-pointer ${
                policyDraft.policy === 'outage_only'
                  ? 'bg-[#89ff00]/20 text-[#89ff00] border border-[#89ff00]/40 font-bold'
                  : 'bg-white/5 text-neutral-400 border border-white/10 hover:text-white'
              }`}
            >
              Outage Only (Default)
            </button>
            <button
              onClick={() => setPolicyDraft((p) => ({ ...p, policy: 'threshold_overflow' }))}
              className={`px-3 py-1.5 rounded-lg text-xs font-mono transition-all cursor-pointer ${
                policyDraft.policy === 'threshold_overflow'
                  ? 'bg-amber-500/20 text-amber-300 border border-amber-500/40 font-bold'
                  : 'bg-white/5 text-neutral-400 border border-white/10 hover:text-white'
              }`}
            >
              Threshold Overflow
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-3 text-xs font-mono">
            {policyDraft.policy === 'threshold_overflow' && (
              <>
                <label className="flex items-center gap-1.5 text-neutral-300">
                  CPU &ge;
                  <input
                    type="number"
                    min="40"
                    max="99"
                    value={policyDraft.cpu_threshold_pct}
                    onChange={(e) =>
                      setPolicyDraft((p) => ({ ...p, cpu_threshold_pct: e.target.value }))
                    }
                    className="w-16 px-2 py-1 rounded bg-black/50 border border-white/15 text-white text-center"
                  />
                  %
                </label>
                <label className="flex items-center gap-1.5 text-neutral-300">
                  RAM &ge;
                  <input
                    type="number"
                    min="40"
                    max="99"
                    value={policyDraft.ram_threshold_pct}
                    onChange={(e) =>
                      setPolicyDraft((p) => ({ ...p, ram_threshold_pct: e.target.value }))
                    }
                    className="w-16 px-2 py-1 rounded bg-black/50 border border-white/15 text-white text-center"
                  />
                  %
                </label>
                <label className="flex items-center gap-1.5 text-neutral-300">
                  Edge Fit &ge;
                  <input
                    type="number"
                    min="10"
                    max="95"
                    value={policyDraft.fitness_floor_pct}
                    onChange={(e) =>
                      setPolicyDraft((p) => ({ ...p, fitness_floor_pct: e.target.value }))
                    }
                    className="w-16 px-2 py-1 rounded bg-black/50 border border-white/15 text-white text-center"
                  />
                  %
                </label>
              </>
            )}
            <button
              onClick={handleSavePolicy}
              disabled={busyKey === 'save-policy'}
              className="px-3.5 py-1.5 rounded-lg bg-[#89ff00] hover:bg-[#9eff33] text-black font-bold cursor-pointer disabled:opacity-50"
            >
              Save Policy
            </button>
          </div>
        </div>

        {/* Candidate Ranking Grid */}
        {candidates.length > 0 && (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-3">
            {candidates.map((c) => (
              <div
                key={c.node_id}
                className="p-3 rounded-xl bg-white/[0.025] border border-white/10 flex flex-col justify-between gap-2"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span
                      className={`w-2 h-2 rounded-full shrink-0 ${
                        c.online ? 'bg-[#89ff00]' : 'bg-neutral-600'
                      }`}
                    />
                    <span className="text-xs font-bold text-white truncate">{c.node_id}</span>
                  </div>
                  <span className="px-1.5 py-0.5 rounded text-[10px] font-mono bg-white/10 text-neutral-300">
                    {c.arch}
                  </span>
                </div>
                <div className="text-[11px] font-mono text-neutral-400">
                  {c.tier} • Fit <span className="text-cyan-300">{Number(c.fitness_pct).toFixed(1)}%</span> • Epoch{' '}
                  <span className="text-white">{c.db_epoch}</span>
                </div>
                <div className="flex items-center justify-between text-[10px] font-mono text-neutral-500">
                  <span>
                    CPU {Number(c.cpu_usage_pct).toFixed(0)}% / RAM {Number(c.ram_used_pct).toFixed(0)}%
                  </span>
                  {c.online && (
                    <button
                      onClick={() => handleRunElection('cluster_leader', c.node_id)}
                      className="text-purple-300 hover:text-purple-200 underline cursor-pointer"
                    >
                      Elect
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* ─── NEXUS STEAM APP STORE CATALOG ─── */}
      <div className="space-y-4">
        <div className="flex flex-col md:flex-row md:items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Boxes className="w-5 h-5 text-cyan-400" />
            <div>
              <h3 className="text-base font-bold text-white tracking-tight">
                Nexus App & Game Store ({filteredApps.length})
              </h3>
              <p className="text-xs text-neutral-400">
                Unified Docker + SQLite distribution with cross-node snapshot sync & CI/CD auto-rollout
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="flex items-center p-1 rounded-xl bg-white/5 border border-white/10 text-xs font-mono">
              {[
                { id: 'all', label: 'All' },
                { id: 'core', label: 'Core-3' },
                { id: 'app', label: 'Apps' },
                { id: 'game', label: 'Games' },
              ].map((t) => (
                <button
                  key={t.id}
                  onClick={() => setCatFilter(t.id)}
                  className={`px-2.5 py-1 rounded-lg cursor-pointer transition-all ${
                    catFilter === t.id
                      ? 'bg-white/15 text-white font-bold'
                      : 'text-neutral-400 hover:text-white'
                  }`}
                >
                  {t.label}
                </button>
              ))}
            </div>

            <select
              value={targetNode}
              onChange={(e) => setTargetNode(e.target.value)}
              className="px-3 py-1.5 rounded-xl bg-black/60 border border-white/15 text-xs font-mono text-white"
            >
              <option value="">Target: Auto (Quorum Winner)</option>
              {fleetNodes.map((n) => (
                <option key={n.node_id} value={n.node_id}>
                  {n.hostname} ({n.arch} • {n.status})
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
          {filteredApps.map((app) => {
            const installs = app.installations || [];
            return (
              <div
                key={app.id}
                className="rounded-2xl p-5 backdrop-blur-xl flex flex-col justify-between gap-4"
                style={{
                  backgroundColor: 'rgba(20, 21, 26, 0.88)',
                  border: '1px solid rgba(255, 255, 255, 0.09)',
                }}
              >
                <div className="space-y-2">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <h4 className="text-sm font-bold text-white">{app.name}</h4>
                      <span className="text-[11px] font-mono text-neutral-500">
                        {app.id} • v{app.version}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1 justify-end">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-mono font-bold uppercase ${
                          app.category === 'core'
                            ? 'bg-cyan-500/20 text-cyan-300 border border-cyan-500/30'
                            : app.category === 'game'
                            ? 'bg-amber-500/20 text-amber-300 border border-amber-500/30'
                            : 'bg-purple-500/20 text-purple-300 border border-purple-500/30'
                        }`}
                      >
                        {app.category}
                      </span>
                      {(app.supported_arches || ['x86_64']).map((arch) => (
                        <span
                          key={arch}
                          className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-white/10 text-neutral-200 border border-white/15"
                        >
                          {arch}
                        </span>
                      ))}
                    </div>
                  </div>

                  <p className="text-xs text-neutral-400 leading-relaxed">{app.description}</p>

                  <div className="flex flex-wrap gap-2 text-[11px] font-mono text-neutral-300 pt-1">
                    <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-white/5 border border-white/10">
                      <Database className="w-3 h-3 text-cyan-400" />
                      Epoch {app.latest_db_epoch ?? 0}
                    </span>
                    <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-white/5 border border-white/10">
                      <Cpu className="w-3 h-3 text-[#89ff00]" />
                      Min {app.min_ram_mb} MB
                    </span>
                    {app.active_leader_node && (
                      <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/25">
                        <ShieldCheck className="w-3 h-3" />
                        Leader: {app.active_leader_node}
                      </span>
                    )}
                  </div>

                  {installs.length > 0 && (
                    <div className="space-y-1.5 pt-2 border-t border-white/10">
                      {installs.map((inst) => (
                        <div
                          key={`${inst.app_id}-${inst.node_id}`}
                          className="flex items-center justify-between px-2.5 py-1.5 rounded-lg bg-black/30 border border-white/5 text-[11px] font-mono"
                        >
                          <div className="flex items-center gap-1.5">
                            <span
                              className={`w-1.5 h-1.5 rounded-full ${
                                inst.container_status === 'running'
                                  ? 'bg-[#89ff00]'
                                  : 'bg-neutral-500'
                              }`}
                            />
                            <span className="text-white">{inst.node_id}</span>
                            <span className="text-neutral-400">
                              v{inst.installed_version} • ep {inst.last_synced_epoch}
                            </span>
                          </div>
                          <div className="flex items-center gap-1">
                            <button
                              onClick={() => handleAppAction(app.id, 'start', inst.node_id)}
                              className="p-1 rounded hover:bg-emerald-500/20 text-emerald-400 cursor-pointer"
                              title="Start on node"
                            >
                              <Play className="w-3 h-3" />
                            </button>
                            <button
                              onClick={() => handleAppAction(app.id, 'stop', inst.node_id)}
                              className="p-1 rounded hover:bg-rose-500/20 text-rose-400 cursor-pointer"
                              title="Stop on node"
                            >
                              <Square className="w-3 h-3" />
                            </button>
                            <button
                              onClick={() => handleAppAction(app.id, 'sync_state', inst.node_id)}
                              className="p-1 rounded hover:bg-cyan-500/20 text-cyan-400 cursor-pointer"
                              title="Sync SQLite Snapshot"
                            >
                              <RotateCcw className="w-3 h-3" />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Primary Card Actions */}
                <div className="pt-2 border-t border-white/10 flex flex-wrap items-center gap-1.5">
                  <button
                    onClick={() => handleDeploy(app.id)}
                    disabled={!!busyKey}
                    className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-[#89ff00] hover:bg-[#a3ff47] text-black text-xs font-bold cursor-pointer disabled:opacity-50"
                  >
                    <Download className="w-3.5 h-3.5" />
                    <span>Install</span>
                  </button>
                  <button
                    onClick={() => handleAppAction(app.id, 'start')}
                    className="px-2.5 py-1.5 rounded-lg bg-emerald-500/20 hover:bg-emerald-500/30 text-emerald-300 border border-emerald-500/30 text-xs font-mono cursor-pointer"
                  >
                    Start
                  </button>
                  <button
                    onClick={() => handleAppAction(app.id, 'stop')}
                    className="px-2.5 py-1.5 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 border border-rose-500/30 text-xs font-mono cursor-pointer"
                  >
                    Stop
                  </button>
                  <button
                    onClick={() => handleAppAction(app.id, 'sync_state')}
                    className="px-2.5 py-1.5 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-300 border border-cyan-500/30 text-xs font-mono cursor-pointer"
                  >
                    Sync DB
                  </button>
                  <button
                    onClick={() => handleAppAction(app.id, 'failover')}
                    className="px-2.5 py-1.5 rounded-lg bg-amber-500/15 hover:bg-amber-500/25 text-amber-300 border border-amber-500/30 text-xs font-mono cursor-pointer"
                  >
                    Failover
                  </button>
                  <button
                    onClick={() => openSecrets(app)}
                    className="ml-auto p-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-neutral-400 hover:text-white cursor-pointer"
                    title="Manage Scoped Secrets"
                  >
                    <KeyRound className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Scoped Secrets Modal */}
      {secretsModalApp && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/80 backdrop-blur-sm">
          <div className="w-full max-w-md rounded-2xl p-6 bg-[#14151a] border border-white/15 space-y-4">
            <div className="flex items-center justify-between">
              <h4 className="text-sm font-bold text-white flex items-center gap-2">
                <KeyRound className="w-4 h-4 text-[#89ff00]" />
                Secrets: {secretsModalApp.name}
              </h4>
              <button
                onClick={() => setSecretsModalApp(null)}
                className="text-xs font-mono text-neutral-400 hover:text-white cursor-pointer"
              >
                Close
              </button>
            </div>
            <div className="space-y-1.5 max-h-40 overflow-y-auto">
              {Object.entries(existingSecrets).length === 0 ? (
                <p className="text-xs text-neutral-500 font-mono">
                  No custom secrets set (PAT-authed Core-3 nodes receive JWT_SECRET + RESEND_API_KEY automatically).
                </p>
              ) : (
                Object.entries(existingSecrets).map(([k, v]) => (
                  <div
                    key={k}
                    className="flex items-center justify-between px-3 py-1.5 rounded bg-black/40 border border-white/10 text-xs font-mono"
                  >
                    <span className="text-cyan-300">{k}</span>
                    <span className="text-neutral-400">{v}</span>
                  </div>
                ))
              )}
            </div>
            <form onSubmit={saveSecret} className="space-y-2.5">
              <input
                type="text"
                placeholder="ENV_KEY (e.g. CF_API_TOKEN)"
                value={secretKeyInput}
                onChange={(e) => setSecretKeyInput(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-black/50 border border-white/15 text-xs font-mono text-white"
              />
              <input
                type="password"
                placeholder="Secret value"
                value={secretValInput}
                onChange={(e) => setSecretValInput(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-black/50 border border-white/15 text-xs font-mono text-white"
              />
              <button
                type="submit"
                className="w-full py-2 rounded-xl bg-[#89ff00] text-black text-xs font-bold cursor-pointer"
              >
                Save Scoped Secret
              </button>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
