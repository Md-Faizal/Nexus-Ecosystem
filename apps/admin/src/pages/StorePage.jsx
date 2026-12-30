import React, { useMemo, useState } from 'react';
import {
  ArrowRightLeft,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  GitBranch,
  Layers,
  Package,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Rocket,
  RotateCcw,
  Server,
  Square,
  Trash2,
  TriangleAlert,
  X,
} from 'lucide-react';
import { AnimatedSegmentedSlider } from '@nexus/ui';
import { nexusAuth } from '@nexus/auth';
import { EmptyState } from '../components/ui';

const VIEW_TABS = [
  { id: 'store', label: 'Store', icon: Package },
  { id: 'library', label: 'Library', icon: Layers },
];

const CATEGORY_META = {
  core: {
    label: 'CORE 3',
    className: 'border-[#89ff00]/35 bg-[#89ff00]/12 text-[#89ff00]',
  },
  game: {
    label: 'GAME',
    className: 'border-violet-400/35 bg-violet-500/15 text-violet-300',
  },
  app: {
    label: 'APP',
    className: 'border-sky-400/35 bg-sky-500/15 text-sky-300',
  },
};

function statusDotClass(status) {
  const s = String(status || '').toLowerCase();
  if (s === 'running' || s === 'healthy' || s === 'active') return 'bg-[#89ff00]';
  if (s === 'updating' || s === 'installing' || s === 'starting' || s === 'queued') return 'bg-amber-400 animate-pulse';
  if (s === 'error' || s === 'failed' || s === 'unhealthy' || s === 'exited') return 'bg-rose-400';
  return 'bg-slate-500';
}

function AppEditorModal({ mode, app, busy, onClose, onSaved }) {
  const isEditing = mode === 'edit';
  const [error, setError] = useState('');
  const [form, setForm] = useState(() => ({
    id: app?.id || '',
    name: app?.name || '',
    description: app?.description || '',
    long_description: app?.long_description || '',
    category: app?.category || 'app',
    version: app?.version || '1.0.0',
    docker_image: app?.docker_image || '',
    min_ram_mb: String(app?.min_ram_mb ?? 128),
    is_core_three: Boolean(app?.is_core_three),
    tags: Array.isArray(app?.tags) ? app.tags.join(', ') : '',
    launch_url: app?.launch_url || '',
    repo_url: app?.repo_url || '',
  }));

  const submit = async (e) => {
    e.preventDefault();
    setError('');
    const idClean = form.id.trim().toLowerCase();
    if (!isEditing && !/^[a-z0-9-]{2,64}$/.test(idClean)) {
      setError('App ID must be 2–64 lowercase letters, digits, or hyphens.');
      return;
    }
    if (!form.name.trim() || !form.docker_image.trim()) {
      setError('Name and Docker image are required.');
      return;
    }

    const parsedTags = form.tags
      .split(',')
      .map((t) => t.trim())
      .filter(Boolean);

    const payload = {
      ...(isEditing ? {} : { id: idClean }),
      name: form.name.trim(),
      description: form.description.trim(),
      long_description: form.long_description.trim(),
      category: form.category,
      version: form.version.trim() || '1.0.0',
      docker_image: form.docker_image.trim(),
      min_ram_mb: Math.max(16, Number.parseInt(form.min_ram_mb, 10) || 128),
      is_core_three: form.is_core_three,
      tags: parsedTags,
      launch_url: form.launch_url.trim() || null,
      repo_url: form.repo_url.trim() || null,
    };

    try {
      if (isEditing) {
        await nexusAuth.request(`/api/store/apps/${encodeURIComponent(app.id)}`, {
          method: 'PUT',
          body: JSON.stringify(payload),
        });
      } else {
        await nexusAuth.request('/api/store/apps', {
          method: 'POST',
          body: JSON.stringify(payload),
        });
      }
      onSaved(isEditing ? `Updated ${payload.name}.` : `Registered ${idClean} in Store.`);
      onClose();
    } catch (err) {
      setError(err?.message || 'Request failed.');
    }
  };

  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby="store-editor-title"
        onSubmit={submit}
        className="w-full max-w-2xl max-h-[90vh] overflow-y-auto rounded-3xl border border-white/10 bg-[#0b1014] p-5 shadow-2xl sm:p-7"
      >
        <div className="mb-5 flex items-start justify-between gap-4">
          <div>
            <div className="text-[10px] font-mono-code uppercase tracking-[0.2em] text-[#89ff00]">
              Nexus Store Catalog
            </div>
            <h2 id="store-editor-title" className="mt-1 text-lg font-semibold text-white">
              {isEditing ? `Edit ${app.name}` : 'Register new app'}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full p-1.5 text-slate-400 hover:bg-white/10 hover:text-white transition cursor-pointer"
            aria-label="Close modal"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {error && (
          <div className="mb-4 flex items-center gap-2 rounded-xl border border-rose-500/35 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
            <TriangleAlert className="w-4 h-4 shrink-0" />
            <span>{error}</span>
          </div>
        )}

        <div className="grid gap-3 sm:grid-cols-2">
          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">App ID</span>
            <input
              required
              disabled={isEditing}
              value={form.id}
              onChange={(e) => setForm((c) => ({ ...c, id: e.target.value }))}
              placeholder="my-service-rust"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white placeholder:text-slate-600 disabled:opacity-50"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Display Name</span>
            <input
              required
              value={form.name}
              onChange={(e) => setForm((c) => ({ ...c, name: e.target.value }))}
              placeholder="My Service"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1 sm:col-span-2">
            <span className="text-[11px] font-medium text-slate-300">Docker Image</span>
            <input
              required
              value={form.docker_image}
              onChange={(e) => setForm((c) => ({ ...c, docker_image: e.target.value }))}
              placeholder="ghcr.io/owner/image:latest"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Version</span>
            <input
              value={form.version}
              onChange={(e) => setForm((c) => ({ ...c, version: e.target.value }))}
              placeholder="1.0.0"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Category</span>
            <select
              value={form.category}
              onChange={(e) => setForm((c) => ({ ...c, category: e.target.value }))}
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white"
            >
              <option value="app">App</option>
              <option value="core">Core 3</option>
              <option value="game">Game</option>
            </select>
          </label>

          <label className="space-y-1 sm:col-span-2">
            <span className="text-[11px] font-medium text-slate-300">Short Description</span>
            <input
              value={form.description}
              onChange={(e) => setForm((c) => ({ ...c, description: e.target.value }))}
              placeholder="One-line summary for the Store card"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1 sm:col-span-2">
            <span className="text-[11px] font-medium text-slate-300">Details</span>
            <textarea
              rows={2}
              value={form.long_description}
              onChange={(e) => setForm((c) => ({ ...c, long_description: e.target.value }))}
              placeholder="Optional longer description"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Min RAM (MB)</span>
            <input
              type="number"
              min={16}
              value={form.min_ram_mb}
              onChange={(e) => setForm((c) => ({ ...c, min_ram_mb: e.target.value }))}
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Tags (comma-separated)</span>
            <input
              value={form.tags}
              onChange={(e) => setForm((c) => ({ ...c, tags: e.target.value }))}
              placeholder="rust, api, docker"
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Launch URL</span>
            <input
              value={form.launch_url}
              onChange={(e) => setForm((c) => ({ ...c, launch_url: e.target.value }))}
              placeholder="https://..."
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Repository URL</span>
            <input
              value={form.repo_url}
              onChange={(e) => setForm((c) => ({ ...c, repo_url: e.target.value }))}
              placeholder="https://github.com/..."
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm text-white placeholder:text-slate-600"
            />
          </label>

          <label className="flex items-center gap-2.5 sm:col-span-2 pt-1 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={form.is_core_three}
              onChange={(e) => setForm((c) => ({ ...c, is_core_three: e.target.checked }))}
              className="h-4 w-4 rounded accent-[#89ff00]"
            />
            <span className="text-xs text-slate-300">
              Mark as <strong className="text-white">Core 3</strong> (shares cluster JWT signing secret on install)
            </span>
          </label>
        </div>

        <div className="mt-6 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-white/10 px-4 py-2 text-xs font-medium text-slate-300 hover:bg-white/5 transition cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-xl bg-[#89ff00] px-4 py-2 text-xs font-semibold text-black hover:bg-[#9eff29] transition disabled:opacity-50 cursor-pointer"
          >
            {isEditing ? 'Save Changes' : 'Create App'}
          </button>
        </div>
      </form>
    </div>
  );
}

function DeleteAppModal({ app, busy, onClose, onConfirm }) {
  const [uninstall, setUninstall] = useState(false);
  const installCount = Array.isArray(app?.installations) ? app.installations.length : 0;

  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="delete-app-title"
        className="w-full max-w-md rounded-3xl border border-rose-500/25 bg-[#0b1014] p-6 shadow-2xl"
      >
        <div className="flex items-start gap-3">
          <div className="rounded-2xl bg-rose-500/15 p-2.5 text-rose-400">
            <Trash2 className="w-5 h-5" />
          </div>
          <div>
            <h2 id="delete-app-title" className="text-base font-semibold text-white">
              Delete {app.name}?
            </h2>
            <p className="mt-1 text-xs leading-relaxed text-slate-400">
              Removes <span className="font-mono-code text-slate-200">{app.id}</span> from the Nexus Store catalog
              {installCount > 0 ? ` (${installCount} node record${installCount === 1 ? '' : 's'}).` : '.'}
            </p>
          </div>
        </div>

        <label className="mt-4 flex items-start gap-2.5 rounded-2xl border border-white/10 bg-white/[0.03] p-3 cursor-pointer select-none">
          <input
            type="checkbox"
            checked={uninstall}
            onChange={(e) => setUninstall(e.target.checked)}
            className="mt-0.5 h-4 w-4 rounded accent-rose-500"
          />
          <span className="text-xs leading-relaxed text-slate-300">
            Also uninstall &amp; stop running containers on online nodes
            <span className="block font-mono-code text-[10px] text-slate-500 mt-0.5">
              DELETE /api/store/apps/{app.id}?uninstall=true
            </span>
          </span>
        </label>

        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="rounded-xl border border-white/10 px-4 py-2 text-xs font-medium text-slate-300 hover:bg-white/5 transition cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => onConfirm(app.id, uninstall)}
            className="rounded-xl bg-rose-500 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-400 transition disabled:opacity-50 cursor-pointer"
          >
            {uninstall ? 'Delete & Uninstall' : 'Delete from Catalog'}
          </button>
        </div>
      </div>
    </div>
  );
}

function RolloutModal({ app, busy, onClose, onConfirm }) {
  const [version, setVersion] = useState(app?.version || '1.0.0');
  const [image, setImage] = useState(app?.docker_image || '');

  const submit = (e) => {
    e.preventDefault();
    if (!version.trim()) return;
    onConfirm(app.id, version.trim(), image.trim() || undefined);
  };

  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        onSubmit={submit}
        className="w-full max-w-md rounded-3xl border border-white/10 bg-[#0b1014] p-6 shadow-2xl"
      >
        <div className="text-[10px] font-mono-code uppercase tracking-[0.2em] text-[#89ff00]">
          Fleet Rollout
        </div>
        <h2 className="mt-1 text-base font-semibold text-white">Roll out {app.name}</h2>
        <p className="mt-1 text-xs text-slate-400">
          Updates the catalog version in <span className="font-mono-code">sqld</span> and pushes upgrades to every node with this app installed.
        </p>

        <div className="mt-4 space-y-3">
          <label className="block space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Target Version</span>
            <input
              required
              value={version}
              onChange={(e) => setVersion(e.target.value)}
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white"
            />
          </label>
          <label className="block space-y-1">
            <span className="text-[11px] font-medium text-slate-300">Docker Image Override (optional)</span>
            <input
              value={image}
              onChange={(e) => setImage(e.target.value)}
              className="w-full rounded-xl border border-white/10 bg-black/40 px-3 py-2 text-sm font-mono-code text-white"
            />
          </label>
        </div>

        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="rounded-xl border border-white/10 px-4 py-2 text-xs font-medium text-slate-300 hover:bg-white/5 transition cursor-pointer"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={busy}
            className="flex items-center gap-1.5 rounded-xl bg-[#89ff00] px-4 py-2 text-xs font-semibold text-black hover:bg-[#9eff29] transition disabled:opacity-50 cursor-pointer"
          >
            <Rocket className="w-3.5 h-3.5" />
            Push Rollout
          </button>
        </div>
      </form>
    </div>
  );
}

export function StorePage({
  storeApps = [],
  fleetNodes = [],
  query = '',
  busyAction = '',
  onRefresh,
  onNotify,
}) {
  const [view, setView] = useState('store');
  const [selectedNode, setSelectedNode] = useState('all');
  const [categoryFilter, setCategoryFilter] = useState('all');
  const [editorState, setEditorState] = useState(null); // { mode: 'create'|'edit', app?: object }
  const [deleteTarget, setDeleteTarget] = useState(null);
  const [rolloutTarget, setRolloutTarget] = useState(null);
  const [localBusy, setLocalBusy] = useState('');
  const [rolloutBanner, setRolloutBanner] = useState(null);

  const isBusy = Boolean(busyAction || localBusy);

  const filteredApps = useMemo(() => {
    const q = query.trim().toLowerCase();
    return storeApps.filter((app) => {
      const installs = Array.isArray(app.installations) ? app.installations : [];
      if (view === 'library' && installs.length === 0) return false;
      if (categoryFilter !== 'all' && app.category !== categoryFilter) return false;
      if (selectedNode !== 'all' && view === 'library') {
        if (!installs.some((i) => i.node_id === selectedNode)) return false;
      }
      if (!q) return true;
      return (
        String(app.id || '').toLowerCase().includes(q) ||
        String(app.name || '').toLowerCase().includes(q) ||
        String(app.description || '').toLowerCase().includes(q) ||
        String(app.docker_image || '').toLowerCase().includes(q) ||
        (Array.isArray(app.tags) && app.tags.some((t) => String(t).toLowerCase().includes(q)))
      );
    });
  }, [storeApps, view, categoryFilter, selectedNode, query]);

  const installedCount = useMemo(
    () => storeApps.filter((a) => Array.isArray(a.installations) && a.installations.length > 0).length,
    [storeApps]
  );

  const runStoreCall = async (key, fn, okMsg) => {
    setLocalBusy(key);
    try {
      const res = await fn();
      if (okMsg) onNotify?.('success', typeof okMsg === 'function' ? okMsg(res) : okMsg);
      await onRefresh?.();
      return res;
    } catch (err) {
      onNotify?.('error', err?.message || 'Action failed.');
      return null;
    } finally {
      setLocalBusy('');
    }
  };

  const handleInstall = (app) =>
    runStoreCall(
      `install-${app.id}`,
      () =>
        nexusAuth.request(`/api/store/apps/${encodeURIComponent(app.id)}/deploy`, {
          method: 'POST',
          body: JSON.stringify({
            node_id: selectedNode === 'all' ? undefined : selectedNode,
            start_after_install: true,
          }),
        }),
      `Install dispatched for ${app.name}${selectedNode === 'all' ? ' (auto-elected node)' : ` on ${selectedNode}`}.`
    );

  const handleAction = (app, action) =>
    runStoreCall(
      `action-${app.id}-${action}`,
      () =>
        nexusAuth.request(`/api/store/apps/${encodeURIComponent(app.id)}/action`, {
          method: 'POST',
          body: JSON.stringify({
            node_id: selectedNode === 'all' ? undefined : selectedNode,
            action,
          }),
        }),
      `${action} sent for ${app.name}.`
    );

  const handleRollout = async (appId, version, dockerImage) => {
    const res = await runStoreCall(
      `rollout-${appId}`,
      () =>
        nexusAuth.request(`/api/store/apps/${encodeURIComponent(appId)}/rollout`, {
          method: 'POST',
          body: JSON.stringify({ version, docker_image: dockerImage }),
        }),
      `Rollout dispatched for ${appId} @ v${version}.`
    );
    if (res) {
      setRolloutBanner({
        app_id: res.app_id || appId,
        version: res.version || version,
        dispatched_online: res.dispatched_online || [],
        queued_offline: res.queued_offline || [],
        failed_nodes: res.failed_nodes || [],
      });
      setRolloutTarget(null);
    }
  };

  const handleDelete = async (appId, uninstall) => {
    const qs = uninstall ? '?uninstall=true' : '';
    const res = await runStoreCall(
      `delete-${appId}`,
      () =>
        nexusAuth.request(`/api/store/apps/${encodeURIComponent(appId)}${qs}`, {
          method: 'DELETE',
        }),
      (data) =>
        uninstall
          ? `Deleted ${appId} (uninstalled on ${(data?.uninstalled_online_nodes || []).length} online node(s)).`
          : `Deleted ${appId} from Store catalog.`
    );
    if (res) setDeleteTarget(null);
  };

  return (
    <div className="space-y-5">
      {/* Live Rollout Monitor */}
      {(() => {
        const deployedApps = storeApps.filter((a) => Array.isArray(a.installations) && a.installations.length > 0);
        if (deployedApps.length === 0) return null;
        const activeCount = deployedApps.reduce(
          (sum, a) =>
            sum +
            a.installations.filter((i) =>
              ['updating', 'installing', 'starting', 'queued'].includes(String(i.status || '').toLowerCase())
            ).length,
          0
        );
        return (
          <div className="squircle-surface rounded-3xl border border-white/10 bg-[#0b1014]/80 p-4">
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-300">
                <span className={`h-2 w-2 rounded-full ${activeCount > 0 ? 'bg-amber-400 animate-pulse' : 'bg-[#89ff00]'}`} />
                Live Rollout Monitor
              </div>
              <div className="text-[11px] font-mono-code text-slate-400">
                {activeCount > 0 ? `${activeCount} node rollout(s) in progress` : `${deployedApps.length} app(s) synced`}
              </div>
            </div>
            <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {deployedApps.map((app) => {
                const installs = app.installations || [];
                const drifted = installs.some(
                  (i) => i.version && app.version && String(i.version) !== String(app.version)
                );
                return (
                  <div
                    key={app.id}
                    className={`rounded-2xl border p-3 transition ${
                      drifted ? 'border-amber-400/30 bg-amber-500/5' : 'border-white/10 bg-black/30'
                    }`}
                  >
                    <div className="mb-2 flex items-center justify-between gap-2">
                      <span className="truncate text-xs font-semibold text-white">{app.name}</span>
                      <span className="shrink-0 font-mono-code text-[10px] text-slate-400">
                        v{app.version || 'latest'}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {installs.map((inst) => (
                        <span
                          key={`${app.id}-${inst.node_id}`}
                          className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-black/40 px-2 py-0.5 text-[10px] font-mono-code text-slate-300"
                          title={`${inst.node_id}: ${inst.status || 'unknown'}${inst.version ? ` (v${inst.version})` : ''}`}
                        >
                          <span className={`h-1.5 w-1.5 rounded-full ${statusDotClass(inst.status)}`} />
                          {inst.node_id}
                          {inst.version ? `·${inst.version}` : ''}
                        </span>
                      ))}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        );
      })()}

      {/* Top Toolbar */}
      <div className="squircle-surface flex flex-col gap-4 rounded-3xl border border-white/10 bg-[#0b1014]/80 p-4 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap items-center gap-3">
          <div className="rounded-full border border-white/10 bg-black/40 p-1">
            <AnimatedSegmentedSlider options={VIEW_TABS} value={view} onChange={setView} />
          </div>

          <div className="flex items-center gap-1.5 text-xs text-slate-400">
            <span className="font-mono-code text-white">{storeApps.length}</span> apps
            <span className="text-white/20">·</span>
            <span className="font-mono-code text-[#89ff00]">{installedCount}</span> installed
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-2 rounded-xl border border-white/10 bg-black/40 px-2.5 py-1.5">
            <Server className="w-3.5 h-3.5 text-slate-400" />
            <select
              value={selectedNode}
              onChange={(e) => setSelectedNode(e.target.value)}
              aria-label="Target node"
              className="bg-transparent text-xs text-white focus:outline-none cursor-pointer"
            >
              <option value="all" className="bg-[#0b1014]">All nodes (auto)</option>
              {fleetNodes.map((n) => (
                <option key={n.node_id} value={n.node_id} className="bg-[#0b1014]">
                  {n.hostname || n.node_id} {n.online ? '●' : '○'}
                </option>
              ))}
            </select>
          </div>

          <select
            value={categoryFilter}
            onChange={(e) => setCategoryFilter(e.target.value)}
            aria-label="Category filter"
            className="rounded-xl border border-white/10 bg-black/40 px-2.5 py-1.5 text-xs text-white focus:outline-none cursor-pointer"
          >
            <option value="all" className="bg-[#0b1014]">All categories</option>
            <option value="core" className="bg-[#0b1014]">Core 3</option>
            <option value="app" className="bg-[#0b1014]">Apps</option>
            <option value="game" className="bg-[#0b1014]">Games</option>
          </select>

          <button
            type="button"
            onClick={() => onRefresh?.()}
            className="liquid-glass-circle flex h-8 w-8 items-center justify-center rounded-full border border-white/10 text-slate-300 hover:text-white transition cursor-pointer"
            title="Refresh Store"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={() => setEditorState({ mode: 'create' })}
            className="flex items-center gap-1.5 rounded-xl bg-[#89ff00] px-3.5 py-1.5 text-xs font-semibold text-black hover:bg-[#9eff29] transition cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            Add App
          </button>
        </div>
      </div>

      {/* Rollout Result Banner */}
      {rolloutBanner && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#89ff00]/30 bg-[#89ff00]/10 px-4 py-3 text-xs">
          <div className="flex flex-wrap items-center gap-2 text-slate-100">
            <CheckCircle2 className="w-4 h-4 text-[#89ff00] shrink-0" />
            <span className="font-semibold">
              Rollout <span className="font-mono-code">{rolloutBanner.app_id}</span> @ v{rolloutBanner.version}
            </span>
            <span className="text-slate-300">
              Online: <strong className="text-[#89ff00]">{rolloutBanner.dispatched_online.length}</strong>
              {' · '}
              Queued: <strong className="text-amber-300">{rolloutBanner.queued_offline.length}</strong>
              {' · '}
              Failed: <strong className="text-rose-300">{rolloutBanner.failed_nodes.length}</strong>
            </span>
          </div>
          <button
            type="button"
            onClick={() => setRolloutBanner(null)}
            className="text-slate-400 hover:text-white cursor-pointer"
            aria-label="Dismiss rollout banner"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* App Cards Grid */}
      {filteredApps.length === 0 ? (
        <EmptyState
          icon={Package}
          title={view === 'library' ? 'No installed apps match' : 'No Store apps found'}
          description={
            view === 'library'
              ? 'Switch to Store to install an app onto one of your nodes.'
              : 'Click Add App to register a Docker image in the Nexus Store catalog.'
          }
        />
      ) : (
        <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          {filteredApps.map((app) => {
            const cat = CATEGORY_META[app.category] || CATEGORY_META.app;
            const installs = Array.isArray(app.installations) ? app.installations : [];
            const installedOnSelected =
              selectedNode === 'all'
                ? installs.length > 0
                : installs.some((i) => i.node_id === selectedNode);

            return (
              <div
                key={app.id}
                className="squircle-surface group flex flex-col justify-between rounded-3xl border border-white/10 bg-[#0e1117]/90 p-5 transition hover:border-[#89ff00]/30"
              >
                <div className="space-y-3">
                  {/* Badges Row */}
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span
                        className={`rounded-full border px-2 py-0.5 text-[10px] font-mono-code font-semibold ${cat.className}`}
                      >
                        {cat.label}
                      </span>
                      <span className="rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[10px] font-mono-code text-slate-300">
                        v{app.version}
                      </span>
                      {app.min_ram_mb ? (
                        <span className="inline-flex items-center gap-1 rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[10px] font-mono-code text-slate-400">
                          <Cpu className="w-2.5 h-2.5" />
                          {app.min_ram_mb}MB
                        </span>
                      ) : null}
                    </div>

                    <div className="flex items-center gap-1">
                      {app.launch_url && (
                        <a
                          href={app.launch_url}
                          target="_blank"
                          rel="noreferrer"
                          className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white transition"
                          title="Open app"
                        >
                          <ExternalLink className="w-3.5 h-3.5" />
                        </a>
                      )}
                      {app.repo_url && (
                        <a
                          href={app.repo_url}
                          target="_blank"
                          rel="noreferrer"
                          className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white transition"
                          title="Source repository"
                        >
                          <GitBranch className="w-3.5 h-3.5" />
                        </a>
                      )}
                      <button
                        type="button"
                        onClick={() => setEditorState({ mode: 'edit', app })}
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white transition cursor-pointer"
                        title="Edit app"
                      >
                        <Pencil className="w-3.5 h-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => setDeleteTarget(app)}
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/15 hover:text-rose-400 transition cursor-pointer"
                        title="Delete app"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* Title & Image */}
                  <div>
                    <h3 className="text-base font-semibold text-white">{app.name}</h3>
                    <div className="mt-0.5 text-[11px] font-mono-code text-slate-500">{app.id}</div>
                    {app.description && (
                      <p className="mt-2 line-clamp-2 text-xs leading-relaxed text-slate-400">
                        {app.description}
                      </p>
                    )}
                    <div className="mt-2.5 truncate rounded-xl border border-white/5 bg-black/40 px-2.5 py-1.5 text-[11px] font-mono-code text-slate-300">
                      {app.docker_image}
                    </div>
                  </div>

                  {/* Leader & Node Installations */}
                  <div className="space-y-1.5 pt-1">
                    {app.active_leader_node && (
                      <div className="flex items-center justify-between text-[11px]">
                        <span className="text-slate-500">Leader</span>
                        <span className="font-mono-code text-[#89ff00]">{app.active_leader_node}</span>
                      </div>
                    )}

                    <div className="flex flex-wrap gap-1.5">
                      {installs.length === 0 ? (
                        <span className="text-[11px] text-slate-500">Not installed on any node</span>
                      ) : (
                        installs.map((inst) => (
                          <span
                            key={`${app.id}-${inst.node_id}`}
                            className="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-white/[0.04] px-2.5 py-1 text-[10px] font-mono-code text-slate-200"
                            title={`${inst.node_id}: ${inst.container_status} (v${inst.installed_version || '?'})`}
                          >
                            <span className={`h-1.5 w-1.5 rounded-full ${statusDotClass(inst.container_status)}`} />
                            <span>{inst.node_id}</span>
                            <span className="text-slate-500">· {inst.container_status}</span>
                          </span>
                        ))
                      )}
                    </div>
                  </div>
                </div>

                {/* Action Bar */}
                <div className="mt-4 flex flex-wrap items-center gap-1.5 border-t border-white/5 pt-3">
                  {!installedOnSelected && (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => handleInstall(app)}
                      className="flex items-center gap-1.5 rounded-xl bg-[#89ff00] px-3 py-1.5 text-xs font-semibold text-black hover:bg-[#9eff29] transition disabled:opacity-50 cursor-pointer"
                    >
                      <Download className="w-3.5 h-3.5" />
                      Install
                    </button>
                  )}

                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => handleAction(app, 'start')}
                    className="flex items-center gap-1 rounded-xl border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-[11px] font-medium text-slate-200 hover:bg-white/10 transition disabled:opacity-50 cursor-pointer"
                    title="Start"
                  >
                    <Play className="w-3 h-3" />
                    Start
                  </button>

                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => handleAction(app, 'stop')}
                    className="flex items-center gap-1 rounded-xl border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-[11px] font-medium text-slate-200 hover:bg-white/10 transition disabled:opacity-50 cursor-pointer"
                    title="Stop"
                  >
                    <Square className="w-3 h-3" />
                    Stop
                  </button>

                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => handleAction(app, 'restart')}
                    className="flex items-center gap-1 rounded-xl border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-[11px] font-medium text-slate-200 hover:bg-white/10 transition disabled:opacity-50 cursor-pointer"
                    title="Restart"
                  >
                    <RotateCcw className="w-3 h-3" />
                    Restart
                  </button>

                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => setRolloutTarget(app)}
                    className="flex items-center gap-1 rounded-xl border border-[#89ff00]/30 bg-[#89ff00]/10 px-2.5 py-1.5 text-[11px] font-medium text-[#89ff00] hover:bg-[#89ff00]/20 transition disabled:opacity-50 cursor-pointer"
                    title="Push rollout to all installed nodes"
                  >
                    <Rocket className="w-3 h-3" />
                    Rollout
                  </button>

                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => handleAction(app, 'failover')}
                    className="flex items-center gap-1 rounded-xl border border-amber-400/25 bg-amber-500/10 px-2.5 py-1.5 text-[11px] font-medium text-amber-300 hover:bg-amber-500/20 transition disabled:opacity-50 cursor-pointer"
                    title="Failover leader election"
                  >
                    <ArrowRightLeft className="w-3 h-3" />
                    Failover
                  </button>

                  {installedOnSelected && (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => handleAction(app, 'uninstall')}
                      className="ml-auto flex items-center gap-1 rounded-xl border border-rose-500/25 bg-rose-500/10 px-2.5 py-1.5 text-[11px] font-medium text-rose-300 hover:bg-rose-500/20 transition disabled:opacity-50 cursor-pointer"
                      title="Uninstall from selected node"
                    >
                      Uninstall
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}

      {editorState && (
        <AppEditorModal
          mode={editorState.mode}
          app={editorState.app}
          busy={isBusy}
          onClose={() => setEditorState(null)}
          onSaved={(msg) => {
            onNotify?.('success', msg);
            onRefresh?.();
          }}
        />
      )}

      {deleteTarget && (
        <DeleteAppModal
          app={deleteTarget}
          busy={isBusy}
          onClose={() => setDeleteTarget(null)}
          onConfirm={handleDelete}
        />
      )}

      {rolloutTarget && (
        <RolloutModal
          app={rolloutTarget}
          busy={isBusy}
          onClose={() => setRolloutTarget(null)}
          onConfirm={handleRollout}
        />
      )}
    </div>
  );
}
