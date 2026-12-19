import { useMemo, useState } from 'react';
import {
  Activity,
  BookOpen,
  Bot,
  Check,
  Cloud,
  Copy,
  ExternalLink,
  FileText,
  Globe,
  HardDrive,
  Lock,
  Radio,
  RefreshCw,
  Search,
  Server,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
} from 'lucide-react';
import {
  AI_ONBOARDING_PROMPT,
  BETTERSTACK_MONITORS,
  CI_WORKFLOWS,
  DOC_PROJECTS,
  LIVE_SITES,
  QUICK_LINKS,
  SERVER_NODES,
  type LiveSite,
} from './data/catalog';

type Tab = 'docs' | 'sites' | 'servers' | 'links' | 'agent';
type PingState = { status: 'idle' | 'pinging' | 'up' | 'error'; ms?: number };

export default function App() {
  const [tab, setTab] = useState<Tab>('docs');
  const [query, setQuery] = useState('');
  const [siteCategory, setSiteCategory] = useState<'all' | LiveSite['category']>('all');
  const [advanced, setAdvanced] = useState(() => {
    try {
      return localStorage.getItem('nexus_docs_advanced') === 'true';
    } catch {
      return false;
    }
  });
  const [pings, setPings] = useState<Record<string, PingState>>({});
  const [copiedPrompt, setCopiedPrompt] = useState(false);

  // Better Stack live badge config (shared key format with Nexus ClusterTab.jsx)
  const [monitorIds, setMonitorIds] = useState<Record<string, string>>(() => {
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
  const [editingMonitors, setEditingMonitors] = useState(false);

  const toggleAdvanced = () => {
    const next = !advanced;
    setAdvanced(next);
    try {
      localStorage.setItem('nexus_docs_advanced', String(next));
    } catch {
      // ignore storage errors
    }
  };

  const saveMonitorId = (key: string, value: string) => {
    const next = { ...monitorIds, [key]: value };
    setMonitorIds(next);
    try {
      localStorage.setItem('nexus_betterstack_monitors', JSON.stringify(next));
    } catch {
      // ignore storage errors
    }
  };

  const pingSite = async (site: LiveSite) => {
    if (!site.pingUrl) return;
    setPings((prev) => ({ ...prev, [site.id]: { status: 'pinging' } }));
    const start = performance.now();
    try {
      await fetch(site.pingUrl, {
        method: 'GET',
        mode: 'no-cors',
        cache: 'no-store',
        signal: AbortSignal.timeout(5000),
      });
      const ms = Math.round(performance.now() - start);
      setPings((prev) => ({ ...prev, [site.id]: { status: 'up', ms } }));
    } catch {
      setPings((prev) => ({ ...prev, [site.id]: { status: 'error' } }));
    }
  };

  const pingAll = () => {
    LIVE_SITES.filter((s) => s.pingUrl).forEach((s) => {
      void pingSite(s);
    });
  };

  const copyPrompt = async () => {
    try {
      await navigator.clipboard.writeText(AI_ONBOARDING_PROMPT);
      setCopiedPrompt(true);
      setTimeout(() => setCopiedPrompt(false), 2000);
    } catch {
      // fallback ignored
    }
  };

  const q = query.trim().toLowerCase();

  const filteredDocs = useMemo(
    () =>
      DOC_PROJECTS.filter(
        (d) =>
          !q ||
          d.name.toLowerCase().includes(q) ||
          d.description.toLowerCase().includes(q) ||
          d.repo.toLowerCase().includes(q)
      ),
    [q]
  );

  const filteredSites = useMemo(
    () =>
      LIVE_SITES.filter((s) => {
        const matchCat = siteCategory === 'all' || s.category === siteCategory;
        const matchQ =
          !q ||
          s.name.toLowerCase().includes(q) ||
          s.url.toLowerCase().includes(q) ||
          s.description.toLowerCase().includes(q) ||
          s.upstream.toLowerCase().includes(q);
        return matchCat && matchQ;
      }),
    [q, siteCategory]
  );

  const liveDocs = filteredDocs.filter((d) => d.status === 'live');
  const soonDocs = filteredDocs.filter((d) => d.status === 'coming-soon');

  const tabs: { id: Tab; label: string; icon: typeof BookOpen }[] = [
    { id: 'docs', label: 'Docs', icon: BookOpen },
    { id: 'sites', label: 'Live Sites', icon: Globe },
    { id: 'servers', label: 'Servers & Status', icon: Server },
    { id: 'links', label: 'Quick Links', icon: Cloud },
    { id: 'agent', label: 'Agent Guide', icon: Bot },
  ];

  return (
    <div className="min-h-screen flex flex-col">
      {/* Top Bar */}
      <header className="sticky top-0 z-30 border-b border-slate-800/80 bg-[#07090d]/85 backdrop-blur-md">
        <div className="max-w-6xl mx-auto px-4 sm:px-6 h-16 flex items-center justify-between gap-4">
          <div className="flex items-center gap-3 min-w-0">
            <div className="h-9 w-9 rounded-lg bg-emerald-500/15 border border-emerald-500/30 flex items-center justify-center shrink-0">
              <ShieldCheck className="w-5 h-5 text-emerald-400" />
            </div>
            <div className="min-w-0">
              <h1 className="text-sm sm:text-base font-semibold tracking-tight text-slate-100 truncate">
                Nexus Docs Hub
              </h1>
              <p className="text-[11px] text-slate-400 truncate">docs.faizal.uk · Central Ecosystem Portal</p>
            </div>
          </div>

          <div className="flex items-center gap-2 sm:gap-3">
            <div className="relative hidden md:block">
              <Search className="w-4 h-4 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search docs, sites, ports..."
                className="w-56 lg:w-64 pl-9 pr-3 py-1.5 text-sm rounded-lg bg-slate-900/90 border border-slate-800 text-slate-200 placeholder:text-slate-500 focus:outline-none focus:border-emerald-500/60"
              />
            </div>

            <button
              onClick={toggleAdvanced}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium border transition ${
                advanced
                  ? 'bg-emerald-500/15 border-emerald-500/40 text-emerald-300'
                  : 'bg-slate-900 border-slate-800 text-slate-300 hover:border-slate-700'
              }`}
              title="Toggle Basic / Advanced infrastructure details"
            >
              <SlidersHorizontal className="w-3.5 h-3.5" />
              <span>{advanced ? 'Advanced' : 'Basic'}</span>
            </button>

            <span className="hidden sm:inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-[11px] font-medium bg-emerald-500/10 border border-emerald-500/25 text-emerald-300">
              <Lock className="w-3 h-3" />
              Nexus Auth
            </span>
          </div>
        </div>

        {/* Navigation Tabs */}
        <div className="max-w-6xl mx-auto px-4 sm:px-6 flex items-center gap-1 overflow-x-auto pb-0">
          {tabs.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              onClick={() => setTab(id)}
              className={`flex items-center gap-1.5 px-3.5 py-2.5 text-xs sm:text-sm font-medium border-b-2 whitespace-nowrap transition ${
                tab === id
                  ? 'border-emerald-400 text-emerald-300'
                  : 'border-transparent text-slate-400 hover:text-slate-200'
              }`}
            >
              <Icon className="w-4 h-4" />
              {label}
            </button>
          ))}
        </div>
      </header>

      {/* Mobile Search */}
      <div className="md:hidden max-w-6xl w-full mx-auto px-4 pt-4">
        <div className="relative">
          <Search className="w-4 h-4 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search docs, sites, ports..."
            className="w-full pl-9 pr-3 py-2 text-sm rounded-lg bg-slate-900/90 border border-slate-800 text-slate-200 placeholder:text-slate-500 focus:outline-none focus:border-emerald-500/60"
          />
        </div>
      </div>

      {/* Main Content */}
      <main className="flex-1 max-w-6xl w-full mx-auto px-4 sm:px-6 py-8 space-y-8">
        {/* DOCS TAB */}
        {tab === 'docs' && (
          <div className="space-y-8">
            <section className="space-y-4">
              <div className="flex items-center justify-between">
                <h2 className="text-sm font-semibold uppercase tracking-wider text-slate-400">
                  Live Documentation
                </h2>
                <span className="text-xs text-slate-500">
                  {liveDocs.length} live · {soonDocs.length} planned
                </span>
              </div>

              {liveDocs.map((doc) => (
                <div
                  key={doc.id}
                  className="rounded-2xl border border-emerald-500/30 bg-gradient-to-br from-[#0d1514] via-[#0c1118] to-[#0a0e14] p-6 space-y-6"
                >
                  <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-4">
                    <div className="space-y-2 max-w-2xl">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-semibold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                          <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                          Live
                        </span>
                        {doc.badge && (
                          <span className="px-2 py-0.5 rounded-full text-[11px] bg-slate-800 text-slate-300">
                            {doc.badge}
                          </span>
                        )}
                      </div>
                      <h3 className="text-xl sm:text-2xl font-bold text-slate-100">{doc.name}</h3>
                      <p className="text-sm text-slate-400">{doc.description}</p>
                      {advanced && (
                        <p className="text-xs font-mono text-slate-500">Repo: {doc.repo}</p>
                      )}
                    </div>

                    <div className="flex flex-wrap gap-2 shrink-0">
                      {doc.htmlUrl && (
                        <a
                          href={doc.htmlUrl}
                          className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg text-sm font-semibold bg-emerald-500 hover:bg-emerald-400 text-slate-950 transition"
                        >
                          <BookOpen className="w-4 h-4" />
                          Open Handbook
                        </a>
                      )}
                      {doc.pdfUrl && (
                        <a
                          href={doc.pdfUrl}
                          className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg text-sm font-medium bg-slate-800/90 hover:bg-slate-700 text-slate-100 border border-slate-700 transition"
                        >
                          <FileText className="w-4 h-4" />
                          Browse PDFs
                        </a>
                      )}
                    </div>
                  </div>

                  {doc.stats && (
                    <div className="grid grid-cols-3 gap-3 max-w-md">
                      {doc.stats.map((st) => (
                        <div key={st.label} className="rounded-lg bg-slate-900/70 border border-slate-800 px-3 py-2">
                          <div className="text-[11px] text-slate-500">{st.label}</div>
                          <div className="text-sm font-semibold text-slate-100">{st.value}</div>
                        </div>
                      ))}
                    </div>
                  )}

                  {doc.volumes && (
                    <div className="space-y-2">
                      <div className="flex items-center justify-between">
                        <h4 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                          PDF Volumes
                        </h4>
                        <a href="/pdf/complete-handbook.pdf" className="text-xs text-emerald-400 hover:text-emerald-300">
                          Download Complete Master PDF →
                        </a>
                      </div>
                      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
                        {doc.volumes.map((v) => (
                          <a
                            key={v.id}
                            href={v.pdf}
                            className="group rounded-lg border border-slate-800/90 bg-slate-900/50 hover:border-emerald-500/40 hover:bg-slate-900 p-3 transition flex flex-col gap-1"
                          >
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-xs font-semibold text-slate-200 group-hover:text-emerald-300 truncate">
                                {v.title}
                              </span>
                              <FileText className="w-3.5 h-3.5 text-slate-500 group-hover:text-emerald-400 shrink-0" />
                            </div>
                            <span className="text-[11px] text-slate-500 line-clamp-2">{v.description}</span>
                          </a>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              ))}
            </section>

            {/* Coming Soon Grid */}
            <section className="space-y-3">
              <div className="flex items-center justify-between">
                <h2 className="text-sm font-semibold uppercase tracking-wider text-slate-400">
                  Upcoming Project Docs
                </h2>
                <button
                  onClick={() => setTab('agent')}
                  className="text-xs text-sky-400 hover:text-sky-300 transition"
                >
                  How to add a project →
                </button>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
                {soonDocs.map((doc) => (
                  <div
                    key={doc.id}
                    className="rounded-xl border border-dashed border-slate-800 bg-slate-900/35 p-4 flex flex-col gap-2"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <h3 className="text-sm font-semibold text-slate-200">{doc.name}</h3>
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-medium bg-slate-800 text-slate-400">
                        Coming soon
                      </span>
                    </div>
                    <p className="text-xs text-slate-500 leading-relaxed">{doc.description}</p>
                    {advanced && <p className="text-[11px] font-mono text-slate-600 mt-auto pt-1">{doc.repo}</p>}
                  </div>
                ))}
              </div>
            </section>
          </div>
        )}

        {/* LIVE SITES TAB */}
        {tab === 'sites' && (
          <div className="space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex flex-wrap items-center gap-1.5">
                {(['all', 'core', 'auth', 'public', 'ops'] as const).map((cat) => (
                  <button
                    key={cat}
                    onClick={() => setSiteCategory(cat)}
                    className={`px-3 py-1.5 rounded-lg text-xs font-medium capitalize border transition ${
                      siteCategory === cat
                        ? 'bg-emerald-500/15 border-emerald-500/40 text-emerald-300'
                        : 'bg-slate-900 border-slate-800 text-slate-400 hover:text-slate-200'
                    }`}
                  >
                    {cat === 'all' ? 'All Sites (11)' : cat}
                  </button>
                ))}
              </div>

              <button
                onClick={pingAll}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium bg-slate-900 border border-slate-700 hover:border-emerald-500/50 text-slate-200 transition"
              >
                <Radio className="w-3.5 h-3.5 text-emerald-400" />
                Ping All
              </button>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
              {filteredSites.map((site) => {
                const ping = pings[site.id];
                return (
                  <div
                    key={site.id}
                    className="rounded-xl border border-slate-800 bg-[#0d1117] p-4 flex flex-col gap-3 hover:border-slate-700 transition"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <a
                          href={site.url}
                          target="_blank"
                          rel="noreferrer"
                          className="text-sm font-semibold text-slate-100 hover:text-emerald-300 inline-flex items-center gap-1 transition"
                        >
                          <span className="truncate">{site.name}</span>
                          <ExternalLink className="w-3 h-3 shrink-0 opacity-60" />
                        </a>
                        <div className="text-[11px] font-mono text-slate-500 truncate">
                          {site.url.replace('https://', '')}
                        </div>
                      </div>

                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-medium shrink-0 border ${
                          site.auth === 'Nexus Auth'
                            ? 'bg-emerald-500/10 border-emerald-500/25 text-emerald-300'
                            : site.auth === 'Public'
                            ? 'bg-sky-500/10 border-sky-500/25 text-sky-300'
                            : 'bg-slate-800 border-slate-700 text-slate-300'
                        }`}
                      >
                        {site.auth}
                      </span>
                    </div>

                    <p className="text-xs text-slate-400 leading-relaxed">{site.description}</p>

                    {advanced && (
                      <div className="rounded-lg bg-slate-950/70 border border-slate-800/80 p-2.5 text-[11px] space-y-1">
                        <div className="font-mono text-slate-300 truncate">Upstream: {site.upstream}</div>
                        {site.advanced && <div className="text-slate-500">{site.advanced}</div>}
                      </div>
                    )}

                    <div className="mt-auto pt-1 flex items-center justify-between gap-2">
                      {site.pingUrl ? (
                        <button
                          onClick={() => void pingSite(site)}
                          className="inline-flex items-center gap-1.5 text-[11px] text-slate-300 hover:text-emerald-300 transition"
                        >
                          {ping?.status === 'pinging' ? (
                            <RefreshCw className="w-3 h-3 animate-spin text-sky-400" />
                          ) : (
                            <Activity
                              className={`w-3 h-3 ${
                                ping?.status === 'up'
                                  ? 'text-emerald-400'
                                  : ping?.status === 'error'
                                  ? 'text-rose-400'
                                  : 'text-slate-500'
                              }`}
                            />
                          )}
                          <span>
                            {ping?.status === 'up'
                              ? `Reachable · ${ping.ms}ms`
                              : ping?.status === 'error'
                              ? 'Unreachable / blocked'
                              : ping?.status === 'pinging'
                              ? 'Pinging...'
                              : 'Ping'}
                          </span>
                        </button>
                      ) : (
                        <span className="text-[11px] text-slate-600">Internal / no public ping</span>
                      )}

                      <a
                        href={site.url}
                        target="_blank"
                        rel="noreferrer"
                        className="text-[11px] font-medium text-emerald-400 hover:text-emerald-300"
                      >
                        Open →
                      </a>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* SERVERS & STATUS TAB */}
        {tab === 'servers' && (
          <div className="space-y-8">
            {/* Better Stack Live Status Badges (shared config with Nexus ClusterTab) */}
            <section className="rounded-xl border border-slate-800 bg-[#0d1117] p-5 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Activity className="w-4 h-4 text-emerald-400" />
                  <h2 className="text-sm font-semibold text-slate-100">Better Stack Live Uptime</h2>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => setEditingMonitors((v) => !v)}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md text-xs bg-slate-900 border border-slate-800 text-slate-300 hover:border-slate-700"
                  >
                    {editingMonitors ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Settings2 className="w-3.5 h-3.5" />}
                    {editingMonitors ? 'Done' : 'Monitor IDs'}
                  </button>
                  <a
                    href="https://uptime.betterstack.com/"
                    target="_blank"
                    rel="noreferrer"
                    className="text-xs text-emerald-400 hover:text-emerald-300 inline-flex items-center gap-1"
                  >
                    Dashboard <ExternalLink className="w-3 h-3" />
                  </a>
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                {BETTERSTACK_MONITORS.map((m) => {
                  const id = monitorIds[m.key] || m.defaultId;
                  const src = `https://incidents.betterstack.com/status-badges/${m.defaultStyle}/monitor/${encodeURIComponent(id)}.svg`;
                  return (
                    <div key={m.key} className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 space-y-2">
                      <div className="text-xs font-medium text-slate-200">{m.name}</div>
                      <img src={src} alt={`${m.name} status`} className="h-6 rounded" />
                      {editingMonitors ? (
                        <input
                          value={id}
                          onChange={(e) => saveMonitorId(m.key, e.target.value)}
                          placeholder="Better Stack monitor ID"
                          className="w-full px-2 py-1 text-[11px] font-mono rounded bg-slate-900 border border-slate-700 text-slate-200"
                        />
                      ) : (
                        <div className="text-[11px] font-mono text-slate-500 truncate">{m.url}</div>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Server Cards */}
            <section className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {SERVER_NODES.map((node) => (
                <div key={node.id} className="rounded-xl border border-slate-800 bg-[#0d1117] p-5 space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex items-center gap-2">
                        <HardDrive className="w-4 h-4 text-sky-400" />
                        <h3 className="text-sm font-semibold text-slate-100">{node.name}</h3>
                      </div>
                      <div className="text-xs text-slate-400 mt-0.5">
                        {node.role} · {node.provider}
                      </div>
                    </div>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-medium border ${
                        node.status === 'verified-live'
                          ? 'bg-emerald-500/10 border-emerald-500/25 text-emerald-300'
                          : 'bg-slate-800 border-slate-700 text-slate-400'
                      }`}
                    >
                      {node.status === 'verified-live' ? 'Verified Live' : 'Configured'}
                    </span>
                  </div>

                  <p className="text-xs text-slate-400 leading-relaxed">{node.notes}</p>
                  <div className="text-[11px] font-mono text-slate-500">{node.locationOrHost}</div>

                  {advanced && node.containers.length > 0 && (
                    <div className="space-y-1.5 pt-2 border-t border-slate-800/80">
                      <div className="text-[10px] uppercase tracking-wider text-slate-500 font-semibold">
                        Containers / Stack
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {node.containers.map((c) => (
                          <span key={c} className="px-2 py-0.5 rounded bg-slate-900 border border-slate-800 text-[11px] font-mono text-slate-300">
                            {c}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}

                  {advanced && node.ports.length > 0 && (
                    <div className="space-y-1 pt-2 border-t border-slate-800/80">
                      <div className="text-[10px] uppercase tracking-wider text-slate-500 font-semibold">
                        Ports
                      </div>
                      {node.ports.map((p) => (
                        <div key={p.port} className="flex items-center justify-between text-[11px]">
                          <span className="font-mono text-emerald-300">{p.port}</span>
                          <span className="text-slate-400">{p.service}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </section>

            {/* Advanced CI/CD Table */}
            {advanced && (
              <section className="rounded-xl border border-slate-800 bg-[#0d1117] p-5 space-y-3 overflow-x-auto">
                <h2 className="text-sm font-semibold text-slate-100">CI/CD Workflows</h2>
                <table className="w-full text-left text-xs">
                  <thead>
                    <tr className="border-b border-slate-800 text-slate-500">
                      <th className="pb-2 pr-4 font-medium">Repo</th>
                      <th className="pb-2 pr-4 font-medium">Workflow</th>
                      <th className="pb-2 font-medium">Purpose</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-800/60">
                    {CI_WORKFLOWS.map((wf) => (
                      <tr key={`${wf.repo}-${wf.file}`}>
                        <td className="py-2 pr-4 font-mono text-slate-300 whitespace-nowrap">{wf.repo}</td>
                        <td className="py-2 pr-4 font-mono text-emerald-300 whitespace-nowrap">{wf.file}</td>
                        <td className="py-2 text-slate-400">{wf.purpose}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
          </div>
        )}

        {/* QUICK LINKS TAB */}
        {tab === 'links' && (
          <div className="space-y-6">
            {(['Ops & Cloud', 'Repositories', 'Health & Docs'] as const).map((group) => (
              <section key={group} className="space-y-3">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-400">{group}</h2>
                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                  {QUICK_LINKS.filter((l) => l.group === group).map((link) => (
                    <a
                      key={link.name}
                      href={link.url}
                      target={link.url.startsWith('http') ? '_blank' : undefined}
                      rel={link.url.startsWith('http') ? 'noreferrer' : undefined}
                      className="group rounded-xl border border-slate-800 bg-[#0d1117] hover:border-emerald-500/40 p-4 transition flex flex-col gap-1.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-sm font-semibold text-slate-100 group-hover:text-emerald-300">
                          {link.name}
                        </span>
                        <ExternalLink className="w-3.5 h-3.5 text-slate-500 group-hover:text-emerald-400 shrink-0" />
                      </div>
                      <span className="text-xs text-slate-400">{link.description}</span>
                    </a>
                  ))}
                </div>
              </section>
            ))}
          </div>
        )}

        {/* AGENT GUIDE TAB */}
        {tab === 'agent' && (
          <div className="space-y-4">
            <div className="rounded-2xl border border-sky-500/30 bg-[#0c121b] p-6 space-y-4">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="space-y-1">
                  <div className="flex items-center gap-2 text-sky-300">
                    <Bot className="w-5 h-5" />
                    <h2 className="text-lg font-bold text-slate-100">AI Agent Documentation Prompt</h2>
                  </div>
                  <p className="text-sm text-slate-400">
                    Copy and paste this prompt into any AI coding agent working inside a project repo so it documents
                    the repo cleanly and links it into <span className="font-mono text-slate-200">docs.faizal.uk</span>.
                  </p>
                </div>

                <button
                  onClick={() => void copyPrompt()}
                  className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg text-xs font-semibold bg-sky-500 hover:bg-sky-400 text-slate-950 transition"
                >
                  {copiedPrompt ? <Check className="w-4 h-4" /> : <Copy className="w-4 h-4" />}
                  {copiedPrompt ? 'Copied!' : 'Copy Prompt'}
                </button>
              </div>

              <pre className="rounded-xl bg-slate-950 border border-slate-800 p-4 text-xs font-mono text-slate-300 whitespace-pre-wrap leading-relaxed overflow-x-auto">
                {AI_ONBOARDING_PROMPT}
              </pre>
            </div>
          </div>
        )}
      </main>

      <footer className="border-t border-slate-800/70 py-4">
        <div className="max-w-6xl mx-auto px-4 sm:px-6 flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-500">
          <span>Nexus Ecosystem · Owned by Md-Faizal/Nexus-Ecosystem</span>
          <span>Protected by Nexus Central Auth</span>
        </div>
      </footer>
    </div>
  );
}
