import React, { useState, useEffect, useCallback } from 'react';
import {
  Boxes,
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  Cpu,
  Database,
  Download,
  ExternalLink,
  FolderOpen,
  GitBranch,
  HardDrive,
  Info,
  KeyRound,
  Loader2,
  Play,
  RefreshCw,
  RotateCcw,
  Search,
  Server,
  ShieldCheck,
  Sliders,
  Square,
  Trash2,
  Vote,
  Wrench,
  X,
  Zap,
} from 'lucide-react';

function getFriendlyStatus(app) {
  const installs = app.installations || [];
  if (installs.length === 0) {
    return {
      label: 'Ready to Install',
      cls: 'bg-white/10 text-neutral-300 border-white/15',
      hasUpdate: false,
      isInstalled: false,
      isRunning: false,
    };
  }
  const hasUpdate = installs.some((i) => i.installed_version && i.installed_version !== app.version);
  const isRunning = installs.some((i) => i.container_status === 'running');
  if (hasUpdate) {
    return {
      label: 'Update Available',
      cls: 'bg-amber-500/20 text-amber-300 border-amber-500/35',
      hasUpdate: true,
      isInstalled: true,
      isRunning,
    };
  }
  if (isRunning) {
    return {
      label: 'Running',
      cls: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/35',
      hasUpdate: false,
      isInstalled: true,
      isRunning: true,
    };
  }
  return {
    label: 'Installed',
    cls: 'bg-cyan-500/15 text-cyan-300 border-cyan-500/30',
    hasUpdate: false,
    isInstalled: true,
    isRunning: false,
  };
}

export default function StoreQuorumSection({ fetchWithAuth, showToast }) {
  const [apps, setApps] = useState([]);
  const [quorum, setQuorum] = useState(null);
  const [fleetNodes, setFleetNodes] = useState([]);
  const [loading, setLoading] = useState(true);
  const [busyKey, setBusyKey] = useState(null);
  const [busyAppOps, setBusyAppOps] = useState({});
  const [catFilter, setCatFilter] = useState('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [showQuorumPanel, setShowQuorumPanel] = useState(false);
  const [targetNode, setTargetNode] = useState('');
  const [policyDraft, setPolicyDraft] = useState({
    policy: 'outage_only',
    cpu_threshold_pct: 85,
    ram_threshold_pct: 85,
    fitness_floor_pct: 45,
  });

  const [detailAppId, setDetailAppId] = useState(null);
  const [confirmUninstallId, setConfirmUninstallId] = useState(null);
  const [copiedText, setCopiedText] = useState('');
  const [secretsModalApp, setSecretsModalApp] = useState(null);
  const [secretKeyInput, setSecretKeyInput] = useState('');
  const [secretValInput, setSecretValInput] = useState('');
  const [existingSecrets, setExistingSecrets] = useState({});

  const notify = (msg, type = 'success') => {
    if (showToast) showToast(msg, type);
  };

  const setAppOp = (appId, label, progress = 45) => {
    setBusyAppOps((prev) => ({ ...prev, [appId]: { label, progress } }));
  };

  const clearAppOp = (appId) => {
    setBusyAppOps((prev) => {
      const next = { ...prev };
      delete next[appId];
      return next;
    });
  };

  const handleCopy = (text, label) => {
    if (navigator?.clipboard) {
      navigator.clipboard.writeText(text).catch(() => {});
    }
    setCopiedText(label);
    notify(`Copied ${label}`);
    setTimeout(() => setCopiedText(''), 1800);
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

  const handleDeploy = async (appId, overrideNode = null, label = 'Installing package…') => {
    const key = `deploy-${appId}-${overrideNode || 'auto'}`;
    setBusyKey(key);
    setAppOp(appId, label, 35);
    try {
      const nodeToUse = overrideNode || (targetNode.trim() ? targetNode.trim() : null);
      setAppOp(appId, 'Dispatching container & runtime…', 70);
      const res = await fetchWithAuth(`/api/store/apps/${appId}/deploy`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ node_id: nodeToUse, start_after_install: true }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        setAppOp(appId, 'Installed!', 100);
        notify(data.message || `Deployed ${appId}`);
        await loadAll();
      } else {
        notify(data.error || `Failed deploying ${appId}`, 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
      clearAppOp(appId);
    }
  };

  const handleAppAction = async (appId, action, overrideNode = null) => {
    const key = `act-${appId}-${action}-${overrideNode || 'auto'}`;
    const labelMap = {
      start: 'Starting container…',
      stop: 'Stopping container…',
      sync_state: 'Syncing SQLite snapshot…',
      failover: 'Running failover vote…',
      uninstall: 'Uninstalling container (keeping DB)…',
    };
    setBusyKey(key);
    setAppOp(appId, labelMap[action] || `Running ${action}…`, 55);
    try {
      const nodeToUse = overrideNode || (targetNode.trim() ? targetNode.trim() : null);
      const res = await fetchWithAuth(`/api/store/apps/${appId}/action`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ node_id: nodeToUse, action }),
      });
      const data = await res.json();
      if (res.ok && data.success) {
        setAppOp(appId, 'Done', 100);
        notify(`${appId}: '${action}' dispatched to ${data.node_id || 'leader'}`);
        if (action === 'uninstall') {
          setConfirmUninstallId(null);
        }
        await loadAll();
      } else {
        notify(data.error || `Failed '${action}' on ${appId}`, 'error');
      }
    } catch (e) {
      notify(e.message, 'error');
    } finally {
      setBusyKey(null);
      clearAppOp(appId);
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

  const qLower = searchQuery.trim().toLowerCase();
  const filteredApps = apps.filter((a) => {
    const matchesCat =
      catFilter === 'all'
        ? true
        : catFilter === 'library'
        ? (a.installations || []).length > 0
        : a.category === catFilter;
    if (!matchesCat) return false;
    if (!qLower) return true;
    const hay = `${a.name} ${a.id} ${a.description || ''} ${a.long_description || ''} ${(a.tags || []).join(' ')}`.toLowerCase();
    return hay.includes(qLower);
  });

  const installedCount = apps.filter((a) => (a.installations || []).length > 0).length;
  const clusterLeader = quorum?.leases?.cluster_leader;
  const candidates = quorum?.candidates || [];
  const detailApp = apps.find((a) => a.id === detailAppId) || null;

  return (
    <div className="space-y-6">
      {/* ─── COLLAPSIBLE ADVANCED: QUORUM & FAILOVER BAR ─── */}
      <div
        className="rounded-3xl p-4 sm:p-5 backdrop-blur-xl space-y-4"
        style={{
          backgroundColor: 'rgba(14, 15, 19, 0.92)',
          border: '1px solid rgba(255, 255, 255, 0.09)',
          boxShadow: '0 8px 32px rgba(0, 0, 0, 0.45)',
        }}
      >
        <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-2.5">
            <Vote className="w-4 h-4 text-[#89ff00]" />
            <span className="text-xs font-mono font-bold text-[#89ff00] uppercase tracking-wider">
              Cluster Quorum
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
            <span className="text-xs font-mono text-cyan-300">
              Leader:{' '}
              {clusterLeader
                ? `${clusterLeader.leader_id} (${clusterLeader.leader_tier} • ${Number(clusterLeader.score || 0).toFixed(0)}%)`
                : 'Evaluating…'}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={() => setShowQuorumPanel((v) => !v)}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-mono text-neutral-200 cursor-pointer"
            >
              <Sliders className="w-3.5 h-3.5 text-cyan-400" />
              <span>Advanced: Quorum</span>
              {showQuorumPanel ? <ChevronUp className="w-3.5 h-3.5" /> : <ChevronDown className="w-3.5 h-3.5" />}
            </button>
            <button
              onClick={loadAll}
              disabled={loading}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 border border-white/10 text-xs font-mono text-neutral-300 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
              <span>Refresh</span>
            </button>
          </div>
        </div>

        {showQuorumPanel && (
          <div className="pt-3 border-t border-white/10 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-2">
                <button
                  onClick={() => handleRunElection('cluster_leader')}
                  disabled={!!busyKey}
                  className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-purple-500/20 hover:bg-purple-500/30 text-purple-200 border border-purple-500/40 text-xs font-mono font-semibold cursor-pointer disabled:opacity-50"
                >
                  {busyKey?.startsWith('elect-') ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <Zap className="w-3.5 h-3.5" />
                  )}
                  <span>Run Quorum Vote</span>
                </button>
                <div className="flex items-center gap-1.5 p-1 rounded-xl bg-black/40 border border-white/10 text-xs font-mono">
                  <button
                    onClick={() => setPolicyDraft((p) => ({ ...p, policy: 'outage_only' }))}
                    className={`px-2.5 py-1 rounded-lg cursor-pointer ${
                      policyDraft.policy === 'outage_only'
                        ? 'bg-[#89ff00] text-black font-bold'
                        : 'text-neutral-400 hover:text-white'
                    }`}
                  >
                    Outage-Only (All 3 Dark)
                  </button>
                  <button
                    onClick={() => setPolicyDraft((p) => ({ ...p, policy: 'threshold_overflow' }))}
                    className={`px-2.5 py-1 rounded-lg cursor-pointer ${
                      policyDraft.policy === 'threshold_overflow'
                        ? 'bg-cyan-400 text-black font-bold'
                        : 'text-neutral-400 hover:text-white'
                    }`}
                  >
                    Threshold Overflow
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2 text-xs font-mono">
                <label className="flex items-center gap-1 text-neutral-400">
                  CPU%
                  <input
                    type="number"
                    min="40"
                    max="99"
                    value={policyDraft.cpu_threshold_pct}
                    onChange={(e) => setPolicyDraft((p) => ({ ...p, cpu_threshold_pct: e.target.value }))}
                    className="w-14 px-2 py-1 rounded-lg bg-black/50 border border-white/15 text-white"
                  />
                </label>
                <label className="flex items-center gap-1 text-neutral-400">
                  RAM%
                  <input
                    type="number"
                    min="40"
                    max="99"
                    value={policyDraft.ram_threshold_pct}
                    onChange={(e) => setPolicyDraft((p) => ({ ...p, ram_threshold_pct: e.target.value }))}
                    className="w-14 px-2 py-1 rounded-lg bg-black/50 border border-white/15 text-white"
                  />
                </label>
                <button
                  onClick={handleSavePolicy}
                  disabled={!!busyKey}
                  className="flex items-center gap-1 px-3 py-1.5 rounded-xl bg-white/10 hover:bg-white/20 text-white font-bold cursor-pointer disabled:opacity-50"
                >
                  {busyKey === 'save-policy' && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  <span>Save Policy</span>
                </button>
              </div>
            </div>

            {candidates.length > 0 && (
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5">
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
        )}
      </div>

      {/* ─── NODE SOFTWARE & VERSION INVENTORY MATRIX ─── */}
      {(() => {
        const nodeMap = {};
        for (const n of fleetNodes || []) {
          nodeMap[n.node_id] = {
            node_id: n.node_id,
            hostname: n.hostname || n.node_id,
            os: n.os || 'linux',
            arch: n.arch || 'x86_64',
            online: n.status === 'online',
            items: []
          };
        }
        for (const app of apps || []) {
          for (const inst of app.installations || []) {
            if (!nodeMap[inst.node_id]) {
              nodeMap[inst.node_id] = {
                node_id: inst.node_id,
                hostname: inst.node_id,
                os: 'unknown',
                arch: '—',
                online: false,
                items: []
              };
            }
            nodeMap[inst.node_id].items.push({ app, inst });
          }
        }
        const nodeList = Object.values(nodeMap);
        if (nodeList.length === 0) return null;

        return (
          <div className="rounded-3xl border border-white/10 bg-[#0d1016]/90 p-5 space-y-3">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div className="flex items-center gap-2">
                <Server className="w-4 h-4 text-[#89ff00]" />
                <span className="text-sm font-bold text-white">Node Software &amp; Version Inventory</span>
                <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-mono text-neutral-300">
                  {nodeList.length} NODES
                </span>
              </div>
              <span className="text-[11px] font-mono text-neutral-400">
                Remote per-node app/game versions &amp; lifecycle controls
              </span>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
              {nodeList.map((n) => (
                <div
                  key={n.node_id}
                  className="rounded-2xl border border-white/10 bg-white/[0.02] p-3.5 space-y-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <span
                        className={`w-2 h-2 rounded-full shrink-0 ${
                          n.online ? 'bg-[#89ff00] animate-pulse' : 'bg-neutral-600'
                        }`}
                      />
                      <span className="font-mono text-xs font-bold text-white truncate">{n.node_id}</span>
                      <span className="text-[10px] font-mono text-neutral-400">
                        ({n.os}/{n.arch})
                      </span>
                    </div>
                    <span className="text-[10px] font-mono text-neutral-400">
                      {n.items.length} installed
                    </span>
                  </div>

                  {n.items.length === 0 ? (
                    <div className="text-[11px] font-mono text-neutral-500 py-1">
                      No Storefront apps/games installed on this node yet.
                    </div>
                  ) : (
                    <div className="space-y-1.5">
                      {n.items.map(({ app, inst }) => {
                        const outdated = inst.installed_version && inst.installed_version !== app.version;
                        const isRunning = inst.container_status === 'running';
                        return (
                          <div
                            key={`${n.node_id}-${app.id}`}
                            className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-black/35 border border-white/10 px-2.5 py-2"
                          >
                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5 flex-wrap">
                                <span className="text-xs font-bold text-white">{app.name}</span>
                                <span
                                  className={`px-1.5 py-0.5 rounded text-[10px] font-mono ${
                                    isRunning
                                      ? 'bg-emerald-500/20 text-emerald-300'
                                      : 'bg-white/10 text-neutral-400'
                                  }`}
                                >
                                  {inst.container_status}
                                </span>
                                <span
                                  className={`px-1.5 py-0.5 rounded text-[10px] font-mono ${
                                    outdated
                                      ? 'bg-amber-500/20 text-amber-300'
                                      : 'bg-cyan-500/15 text-cyan-300'
                                  }`}
                                >
                                  v{inst.installed_version || 'latest'}
                                  {outdated ? ` -> v${app.version}` : ''}
                                </span>
                              </div>
                              <div className="text-[10px] font-mono text-neutral-500">
                                {app.id} • DB Epoch {inst.last_synced_epoch ?? 0}
                              </div>
                            </div>

                            <div className="flex items-center gap-1">
                              {!isRunning ? (
                                <button
                                  onClick={() => handleAppAction(app.id, 'start', n.node_id)}
                                  className="px-2 py-1 rounded-lg bg-emerald-500/20 hover:bg-emerald-500/30 text-emerald-300 text-[10px] font-mono cursor-pointer"
                                >
                                  Start
                                </button>
                              ) : (
                                <button
                                  onClick={() => handleAppAction(app.id, 'stop', n.node_id)}
                                  className="px-2 py-1 rounded-lg bg-white/10 hover:bg-white/20 text-neutral-200 text-[10px] font-mono cursor-pointer"
                                >
                                  Stop
                                </button>
                              )}
                              <button
                                onClick={() => handleAppAction(app.id, 'restart', n.node_id)}
                                className="px-2 py-1 rounded-lg bg-white/10 hover:bg-white/20 text-neutral-200 text-[10px] font-mono cursor-pointer"
                              >
                                Restart
                              </button>
                              <button
                                onClick={() => handleAppAction(app.id, 'upgrade', n.node_id)}
                                className={`px-2 py-1 rounded-lg text-[10px] font-mono cursor-pointer ${
                                  outdated
                                    ? 'bg-amber-500/25 hover:bg-amber-500/35 text-amber-200 font-bold'
                                    : 'bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-300'
                                }`}
                              >
                                {outdated ? 'Update' : 'Upgrade'}
                              </button>
                              <button
                                onClick={() => handleAppAction(app.id, 'uninstall', n.node_id)}
                                className="px-2 py-1 rounded-lg bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 text-[10px] font-mono cursor-pointer"
                              >
                                Remove
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              ))}
            </div>
          </div>
        );
      })()}

      {/* ─── NEXUS STEAM APP STOREFRONT & LIBRARY ─── */}
      <div className="space-y-4">
        <div className="flex flex-col xl:flex-row xl:items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Boxes className="w-5 h-5 text-cyan-400" />
            <div>
              <h3 className="text-base font-bold text-white tracking-tight">
                Nexus Store & Library ({filteredApps.length})
              </h3>
              <p className="text-xs text-neutral-400">
                One-click install, safe uninstall, open web apps & inspect source repos
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-neutral-500 absolute left-3 top-1/2 -translate-y-1/2" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Search apps, tags…"
                className="pl-8 pr-3 py-1.5 rounded-xl bg-black/60 border border-white/15 text-xs font-mono text-white placeholder-neutral-500 w-44 sm:w-52"
              />
            </div>

            <div className="flex items-center p-1 rounded-xl bg-white/5 border border-white/10 text-xs font-mono">
              {[
                { id: 'all', label: 'All' },
                { id: 'library', label: `Library (${installedCount})` },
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
            const status = getFriendlyStatus(app);
            const activeOp = busyAppOps[app.id];
            const isBusy = !!activeOp;
            const confirmingUninstall = confirmUninstallId === app.id;

            return (
              <div
                key={app.id}
                className="rounded-2xl p-5 backdrop-blur-xl flex flex-col justify-between gap-4 transition-colors hover:border-white/20"
                style={{
                  backgroundColor: 'rgba(20, 21, 26, 0.88)',
                  border: '1px solid rgba(255, 255, 255, 0.09)',
                }}
              >
                <div className="space-y-2.5">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <button
                        onClick={() => setDetailAppId(app.id)}
                        className="text-left group cursor-pointer"
                      >
                        <h4 className="text-sm font-bold text-white group-hover:text-cyan-300 transition-colors">
                          {app.name}
                        </h4>
                      </button>
                      <span className="text-[11px] font-mono text-neutral-500">
                        v{app.version} • {app.developer || 'Nexus Fleet'} • ~{app.disk_size_mb || 256} MB
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1 justify-end shrink-0">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-mono font-bold border ${status.cls}`}
                      >
                        {status.label}
                      </span>
                      {(app.supported_arches || ['x86_64']).map((arch) => (
                        <span
                          key={arch}
                          className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-white/10 text-neutral-300 border border-white/10"
                        >
                          {arch}
                        </span>
                      ))}
                    </div>
                  </div>

                  <p className="text-xs text-neutral-300 leading-relaxed">{app.description}</p>

                  {app.tags && app.tags.length > 0 && (
                    <div className="flex flex-wrap gap-1">
                      {app.tags.slice(0, 4).map((tag) => (
                        <span
                          key={tag}
                          className="px-2 py-0.5 rounded-md bg-white/5 text-[10px] font-mono text-neutral-400"
                        >
                          #{tag}
                        </span>
                      ))}
                    </div>
                  )}

                  <div className="flex flex-wrap gap-2 text-[11px] font-mono text-neutral-300 pt-0.5">
                    <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-white/5 border border-white/10">
                      <Database className="w-3 h-3 text-cyan-400" />
                      Epoch {app.latest_db_epoch ?? 0}
                    </span>
                    <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-white/5 border border-white/10">
                      <Cpu className="w-3 h-3 text-[#89ff00]" />
                      {app.min_ram_mb} MB RAM
                    </span>
                    {app.active_leader_node && (
                      <span className="flex items-center gap-1 px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-300 border border-emerald-500/25">
                        <ShieldCheck className="w-3 h-3" />
                        {app.active_leader_node}
                      </span>
                    )}
                  </div>

                  {activeOp && (
                    <div className="p-2.5 rounded-xl bg-cyan-500/10 border border-cyan-500/25 space-y-1.5">
                      <div className="flex items-center justify-between text-[11px] font-mono text-cyan-200">
                        <span className="flex items-center gap-1.5">
                          <Loader2 className="w-3 h-3 animate-spin" />
                          {activeOp.label}
                        </span>
                        <span>{activeOp.progress}%</span>
                      </div>
                      <div className="w-full h-1.5 rounded-full bg-black/50 overflow-hidden">
                        <div
                          className="h-full bg-[#89ff00] transition-all duration-300"
                          style={{ width: `${activeOp.progress}%` }}
                        />
                      </div>
                    </div>
                  )}

                  {installs.length > 0 && (
                    <div className="space-y-1.5 pt-2 border-t border-white/10">
                      {installs.map((inst) => (
                        <div
                          key={`${inst.app_id}-${inst.node_id}`}
                          className="flex items-center justify-between px-2.5 py-1.5 rounded-lg bg-black/30 border border-white/5 text-[11px] font-mono"
                        >
                          <div className="flex items-center gap-1.5 min-w-0">
                            <span
                              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                inst.container_status === 'running' ? 'bg-[#89ff00]' : 'bg-neutral-500'
                              }`}
                            />
                            <span className="text-white truncate">{inst.node_id}</span>
                            <span className="text-neutral-400 truncate">
                              v{inst.installed_version} • ep {inst.last_synced_epoch}
                            </span>
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            <button
                              disabled={isBusy}
                              onClick={() => handleAppAction(app.id, 'start', inst.node_id)}
                              className="p-1 rounded hover:bg-emerald-500/20 text-emerald-400 cursor-pointer disabled:opacity-40"
                              title="Start on node"
                            >
                              <Play className="w-3 h-3" />
                            </button>
                            <button
                              disabled={isBusy}
                              onClick={() => handleAppAction(app.id, 'stop', inst.node_id)}
                              className="p-1 rounded hover:bg-rose-500/20 text-rose-400 cursor-pointer disabled:opacity-40"
                              title="Stop on node"
                            >
                              <Square className="w-3 h-3" />
                            </button>
                            <button
                              disabled={isBusy}
                              onClick={() => handleAppAction(app.id, 'sync_state', inst.node_id)}
                              className="p-1 rounded hover:bg-cyan-500/20 text-cyan-400 cursor-pointer disabled:opacity-40"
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

                {/* Primary Storefront Actions */}
                <div className="pt-2.5 border-t border-white/10 space-y-2">
                  {confirmingUninstall ? (
                    <div className="flex items-center justify-between gap-2 p-2 rounded-xl bg-rose-500/10 border border-rose-500/30">
                      <span className="text-[11px] font-mono text-rose-200">
                        Uninstall container? (DB kept)
                      </span>
                      <div className="flex items-center gap-1.5">
                        <button
                          disabled={isBusy}
                          onClick={() => handleAppAction(app.id, 'uninstall')}
                          className="px-2.5 py-1 rounded-lg bg-rose-500 text-white text-[11px] font-bold cursor-pointer disabled:opacity-40"
                        >
                          Confirm
                        </button>
                        <button
                          onClick={() => setConfirmUninstallId(null)}
                          className="px-2 py-1 rounded-lg bg-white/10 text-neutral-300 text-[11px] cursor-pointer"
                        >
                          Cancel
                        </button>
                      </div>
                    </div>
                  ) : (
                    <div className="flex flex-wrap items-center gap-1.5">
                      {!status.isInstalled ? (
                        <button
                          onClick={() => handleDeploy(app.id, null, `Installing ${app.name}…`)}
                          disabled={isBusy}
                          className="flex items-center gap-1 px-3 py-1.5 rounded-lg bg-[#89ff00] hover:bg-[#a3ff47] text-black text-xs font-bold cursor-pointer disabled:opacity-50"
                        >
                          {isBusy ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Download className="w-3.5 h-3.5" />}
                          <span>Install</span>
                        </button>
                      ) : (
                        <>
                          {status.hasUpdate && (
                            <button
                              onClick={() => handleDeploy(app.id, null, `Updating to v${app.version}…`)}
                              disabled={isBusy}
                              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-amber-400 hover:bg-amber-300 text-black text-xs font-bold cursor-pointer disabled:opacity-50"
                            >
                              <Download className="w-3.5 h-3.5" />
                              <span>Update</span>
                            </button>
                          )}
                          {app.launch_url && (
                            <a
                              href={app.launch_url}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-[#89ff00] hover:bg-[#a3ff47] text-black text-xs font-bold"
                            >
                              <ExternalLink className="w-3.5 h-3.5" />
                              <span>Open App</span>
                            </a>
                          )}
                          <button
                            disabled={isBusy}
                            onClick={() => handleAppAction(app.id, status.isRunning ? 'stop' : 'start')}
                            className={`px-2.5 py-1.5 rounded-lg text-xs font-mono cursor-pointer disabled:opacity-40 border ${
                              status.isRunning
                                ? 'bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 border-rose-500/30'
                                : 'bg-emerald-500/20 hover:bg-emerald-500/30 text-emerald-300 border-emerald-500/30'
                            }`}
                          >
                            {status.isRunning ? 'Stop' : 'Start'}
                          </button>
                          <button
                            disabled={isBusy}
                            onClick={() => setConfirmUninstallId(app.id)}
                            className="p-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/25 cursor-pointer disabled:opacity-40"
                            title="Uninstall"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </>
                      )}

                      {app.repo_url && (
                        <a
                          href={app.repo_url}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="flex items-center gap-1 px-2 py-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-neutral-300 border border-white/10 text-xs font-mono"
                          title="Open GitHub Repository"
                        >
                          <GitBranch className="w-3.5 h-3.5" />
                          <span>Repo</span>
                        </a>
                      )}

                      <button
                        onClick={() => setDetailAppId(app.id)}
                        className="ml-auto flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-neutral-200 border border-white/10 text-xs font-mono cursor-pointer"
                        title="App Details, Changelog & Tech Tools"
                      >
                        <Info className="w-3.5 h-3.5 text-cyan-400" />
                        <span>Details</span>
                      </button>
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* ─── APP DETAILS & DEVELOPER TESTING TOOLS MODAL ─── */}
      {detailApp && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/80 backdrop-blur-sm">
          <div className="w-full max-w-2xl max-h-[88vh] overflow-y-auto rounded-3xl p-6 bg-[#14151a] border border-white/15 space-y-5">
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <h4 className="text-lg font-bold text-white">{detailApp.name}</h4>
                  <span className="px-2 py-0.5 rounded-full text-[11px] font-mono bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                    v{detailApp.version}
                  </span>
                </div>
                <p className="text-xs font-mono text-neutral-400 mt-0.5">
                  {detailApp.id} • {detailApp.developer || 'Nexus Fleet'} • ~{detailApp.disk_size_mb || 256} MB • Min{' '}
                  {detailApp.min_ram_mb} MB RAM
                </p>
              </div>
              <button
                onClick={() => setDetailAppId(null)}
                className="p-1.5 rounded-xl bg-white/5 hover:bg-white/10 text-neutral-400 hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {busyAppOps[detailApp.id] && (
              <div className="p-3 rounded-xl bg-cyan-500/10 border border-cyan-500/25 space-y-1.5">
                <div className="flex items-center justify-between text-xs font-mono text-cyan-200">
                  <span className="flex items-center gap-1.5">
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    {busyAppOps[detailApp.id].label}
                  </span>
                  <span>{busyAppOps[detailApp.id].progress}%</span>
                </div>
                <div className="w-full h-2 rounded-full bg-black/50 overflow-hidden">
                  <div
                    className="h-full bg-[#89ff00] transition-all duration-300"
                    style={{ width: `${busyAppOps[detailApp.id].progress}%` }}
                  />
                </div>
              </div>
            )}

            <div className="space-y-2">
              <h5 className="text-xs font-mono uppercase tracking-wider text-neutral-400">About</h5>
              <p className="text-sm text-neutral-200 leading-relaxed">
                {detailApp.long_description || detailApp.description}
              </p>
            </div>

            {detailApp.changelog && (
              <div className="p-3.5 rounded-2xl bg-black/40 border border-white/10 space-y-1">
                <h5 className="text-xs font-mono uppercase tracking-wider text-[#89ff00]">
                  What&apos;s New (v{detailApp.version})
                </h5>
                <p className="text-xs text-neutral-300 leading-relaxed">{detailApp.changelog}</p>
              </div>
            )}

            <div className="flex flex-wrap items-center gap-2">
              {detailApp.launch_url && (
                <a
                  href={detailApp.launch_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[#89ff00] text-black text-xs font-bold"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  <span>Open Web App</span>
                </a>
              )}
              {detailApp.repo_url && (
                <a
                  href={detailApp.repo_url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-white/10 hover:bg-white/15 text-white text-xs font-mono"
                >
                  <GitBranch className="w-3.5 h-3.5" />
                  <span>GitHub Repository</span>
                </a>
              )}
              <button
                onClick={() => openSecrets(detailApp)}
                className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-white/5 hover:bg-white/10 text-neutral-200 border border-white/10 text-xs font-mono cursor-pointer"
              >
                <KeyRound className="w-3.5 h-3.5 text-[#89ff00]" />
                <span>Scoped Secrets</span>
              </button>
            </div>

            {/* Developer & Testing Tools */}
            <div className="p-4 rounded-2xl bg-black/40 border border-white/10 space-y-3">
              <div className="flex items-center gap-2">
                <Wrench className="w-4 h-4 text-cyan-400" />
                <h5 className="text-xs font-mono font-bold uppercase tracking-wider text-cyan-300">
                  Developer &amp; Testing Tools
                </h5>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 text-xs font-mono">
                <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-white/5 border border-white/10">
                  <span className="truncate text-neutral-300">
                    <FolderOpen className="w-3 h-3 inline mr-1.5 text-neutral-400" />
                    ~/.nexus/apps/{detailApp.id}
                  </span>
                  <button
                    onClick={() => handleCopy(`~/.nexus/apps/${detailApp.id}`, 'install path')}
                    className="text-cyan-300 hover:text-cyan-200 cursor-pointer shrink-0"
                    title="Copy install path"
                  >
                    {copiedText === 'install path' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                  </button>
                </div>

                <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-white/5 border border-white/10">
                  <span className="truncate text-neutral-300">
                    <HardDrive className="w-3 h-3 inline mr-1.5 text-neutral-400" />
                    {detailApp.docker_image}
                  </span>
                  <button
                    onClick={() => handleCopy(detailApp.docker_image, 'Docker image')}
                    className="text-cyan-300 hover:text-cyan-200 cursor-pointer shrink-0"
                    title="Copy Docker image"
                  >
                    {copiedText === 'Docker image' ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  disabled={!!busyAppOps[detailApp.id]}
                  onClick={() => handleAppAction(detailApp.id, 'sync_state')}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-cyan-500/15 hover:bg-cyan-500/25 text-cyan-300 border border-cyan-500/30 text-xs font-mono cursor-pointer disabled:opacity-40"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  <span>Sync DB Snapshot</span>
                </button>
                <button
                  disabled={!!busyAppOps[detailApp.id]}
                  onClick={() => handleAppAction(detailApp.id, 'failover')}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-amber-500/15 hover:bg-amber-500/25 text-amber-300 border border-amber-500/30 text-xs font-mono cursor-pointer disabled:opacity-40"
                >
                  <Zap className="w-3.5 h-3.5" />
                  <span>Test Failover Vote</span>
                </button>
                <button
                  disabled={!!busyAppOps[detailApp.id]}
                  onClick={() => handleDeploy(detailApp.id, null, `Deploying ${detailApp.name}…`)}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-white/10 hover:bg-white/15 text-white text-xs font-mono cursor-pointer disabled:opacity-40"
                >
                  <Download className="w-3.5 h-3.5" />
                  <span>Re-deploy / Update</span>
                </button>
                {(detailApp.installations || []).length > 0 && (
                  <button
                    disabled={!!busyAppOps[detailApp.id]}
                    onClick={() => handleAppAction(detailApp.id, 'uninstall')}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 border border-rose-500/30 text-xs font-mono cursor-pointer disabled:opacity-40"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    <span>Uninstall (Keep DB)</span>
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      )}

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
