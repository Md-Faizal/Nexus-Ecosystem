import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  BookOpen,
  Bot,
  Check,
  ChevronDown,
  Cloud,
  Copy,
  ExternalLink,
  FileText,
  Globe,
  HardDrive,
  Lock,
  LogOut,
  Radio,
  RefreshCw,
  Search,
  Server,
  Settings2,
  SlidersHorizontal,
  User,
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

interface AuthProfile {
  name?: string;
  username?: string;
  email?: string;
  role?: string;
}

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

  // Profile dropdown state
  const [profile, setProfile] = useState<AuthProfile | null>(null);
  const [profileOpen, setProfileOpen] = useState(false);
  const profileRef = useRef<HTMLDivElement>(null);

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

  useEffect(() => {
    const onOutside = (e: MouseEvent) => {
      if (profileRef.current && !profileRef.current.contains(e.target as Node)) {
        setProfileOpen(false);
      }
    };
    document.addEventListener('mousedown', onOutside);
    return () => document.removeEventListener('mousedown', onOutside);
  }, []);

  useEffect(() => {
    let active = true;
    fetch('https://faizal.uk/api/auth/me', { credentials: 'include' })
      .then((r) => (r.ok ? r.json() : null))
      .then((data) => {
        if (!active || !data) return;
        const u = data.user || data.data || data;
        if (u && (u.email || u.username || u.name)) {
          setProfile({
            name: u.name || u.full_name || u.display_name || u.username || 'Owner',
            username: u.username,
            email: u.email,
            role: u.is_admin ? 'Admin' : u.role || 'Admin',
          });
        }
      })
      .catch(() => {
        // Fallback label stays cleanly visible
      });
    return () => {
      active = false;
    };
  }, []);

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
      // ignore clipboard errors
    }
  };

  const handleLogout = () => {
    window.location.href = 'https://faizal.uk/api/auth/sso-logout?next=https://docs.faizal.uk/';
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
    { id: 'sites', label: 'Sites', icon: Globe },
    { id: 'servers', label: 'Servers', icon: Server },
    { id: 'links', label: 'Links', icon: Cloud },
    { id: 'agent', label: 'Agent', icon: Bot },
  ];

  const initials = (profile?.name || profile?.email || 'MF')
    .split(/\s+/)
    .map((p) => p[0])
    .join('')
    .slice(0, 2)
    .toUpperCase();

  return (
    <div className="min-h-screen flex flex-col pb-28">
      {/* Compact Header */}
      <header className="sticky top-0 z-30 border-b border-white/[0.07] bg-[#06080b]/80 backdrop-blur-xl">
        <div className="max-w-6xl mx-auto px-4 sm:px-6 h-16 flex items-center justify-between gap-3">
          <button
            type="button"
            onClick={() => setTab('docs')}
            className="flex items-center gap-3 min-w-0 text-left group"
          >
            <div className="h-9 w-9 rounded-xl bg-[#89ff00]/10 border border-[#89ff00]/30 flex items-center justify-center shrink-0 shadow-[0_0_20px_-6px_rgba(137,255,0,0.5)]">
              <span className="font-mono-code text-sm font-bold text-[#89ff00]">N</span>
            </div>
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <h1 className="text-sm sm:text-[15px] font-semibold tracking-tight text-white truncate">
                  Nexus Docs Hub
                </h1>
                <span className="hidden sm:inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md text-[10px] font-mono-code font-semibold bg-[#89ff00]/12 text-[#89ff00] border border-[#89ff00]/25">
                  <Lock className="w-2.5 h-2.5" />
                  SSO
                </span>
              </div>
              <p className="text-[11px] font-mono-code text-slate-400 truncate">docs.faizal.uk</p>
            </div>
          </button>

          <div className="flex items-center gap-2 sm:gap-2.5">
            <div className="relative hidden md:block">
              <Search className="w-4 h-4 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search docs, sites, ports..."
                className="w-56 lg:w-64 pl-9 pr-3 py-1.5 text-sm rounded-full bg-white/[0.04] border border-white/[0.09] text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50 transition"
              />
            </div>

            {/* Profile Menu */}
            <div className="relative" ref={profileRef}>
              <button
                type="button"
                onClick={() => setProfileOpen((v) => !v)}
                className="flex items-center gap-2 pl-1.5 pr-2.5 py-1 rounded-full bg-white/[0.04] border border-white/[0.09] hover:border-[#89ff00]/40 transition"
              >
                <span className="h-7 w-7 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-[11px] font-mono-code font-bold text-[#89ff00]">
                  {initials}
                </span>
                <span className="hidden sm:inline text-xs font-medium text-slate-200 max-w-[110px] truncate">
                  {profile?.name || 'Admin'}
                </span>
                <ChevronDown className="w-3.5 h-3.5 text-slate-400" />
              </button>

              {profileOpen && (
                <div className="absolute right-0 mt-2 w-64 squircle-surface p-2 z-50">
                  <div className="px-3 py-2.5 border-b border-white/[0.08]">
                    <div className="flex items-center gap-2.5">
                      <div className="h-9 w-9 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-xs font-mono-code font-bold text-[#89ff00] shrink-0">
                        {initials}
                      </div>
                      <div className="min-w-0">
                        <div className="text-sm font-semibold text-white truncate">
                          {profile?.name || 'Nexus Admin'}
                        </div>
                        <div className="text-[11px] font-mono-code text-slate-400 truncate">
                          {profile?.email || 'Authenticated via Nexus SSO'}
                        </div>
                      </div>
                    </div>
                  </div>

                  <div className="py-1.5 space-y-0.5">
                    <a
                      href="https://faizal.uk/admin"
                      target="_blank"
                      rel="noreferrer"
                      className="flex items-center justify-between px-3 py-2 rounded-xl text-xs font-medium text-slate-200 hover:bg-white/[0.06] transition"
                    >
                      <span className="inline-flex items-center gap-2">
                        <User className="w-3.5 h-3.5 text-[#89ff00]" />
                        Nexus Console
                      </span>
                      <ExternalLink className="w-3 h-3 text-slate-500" />
                    </a>
                    <button
                      type="button"
                      onClick={() => {
                        toggleAdvanced();
                        setProfileOpen(false);
                      }}
                      className="w-full flex items-center justify-between px-3 py-2 rounded-xl text-xs font-medium text-slate-200 hover:bg-white/[0.06] transition"
                    >
                      <span className="inline-flex items-center gap-2">
                        <SlidersHorizontal className="w-3.5 h-3.5 text-slate-400" />
                        Infrastructure Mode
                      </span>
                      <span className="font-mono-code text-[10px] text-[#89ff00]">
                        {advanced ? 'ADV' : 'BASIC'}
                      </span>
                    </button>
                  </div>

                  <div className="pt-1.5 border-t border-white/[0.08]">
                    <button
                      type="button"
                      onClick={handleLogout}
                      className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-xs font-medium text-rose-300 hover:bg-rose-500/10 transition"
                    >
                      <LogOut className="w-3.5 h-3.5" />
                      Sign out of Nexus SSO
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      </header>

      {/* Mobile Search */}
      <div className="md:hidden max-w-6xl w-full mx-auto px-4 pt-4">
        <div className="relative">
          <Search className="w-4 h-4 text-slate-500 absolute left-3.5 top-1/2 -translate-y-1/2" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search docs, sites, ports..."
            className="w-full pl-10 pr-4 py-2 text-sm rounded-full bg-white/[0.04] border border-white/[0.09] text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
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
                <h2 className="text-xs font-mono-code font-semibold uppercase tracking-widest text-slate-400">
                  Live Documentation
                </h2>
                <span className="text-xs font-mono-code text-slate-500">
                  {liveDocs.length} live · {soonDocs.length} planned
                </span>
              </div>

              {liveDocs.map((doc) => (
                <div
                  key={doc.id}
                  className="squircle-surface p-6 sm:p-7 space-y-6 border-[#89ff00]/25 bg-gradient-to-br from-[#0e150f] via-[#0c1016] to-[#0a0d12]"
                >
                  <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-4">
                    <div className="space-y-2.5 max-w-2xl">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-mono-code font-semibold bg-[#89ff00]/15 text-[#89ff00] border border-[#89ff00]/30">
                          <span className="h-1.5 w-1.5 rounded-full bg-[#89ff00] shadow-[0_0_8px_#89ff00]" />
                          LIVE
                        </span>
                        {doc.badge && (
                          <span className="px-2.5 py-0.5 rounded-full text-[11px] bg-white/[0.06] text-slate-300 border border-white/[0.08]">
                            {doc.badge}
                          </span>
                        )}
                      </div>
                      <h3 className="text-2xl sm:text-3xl font-bold tracking-tight text-white">{doc.name}</h3>
                      <p className="text-sm text-slate-400 leading-relaxed">{doc.description}</p>
                      {advanced && (
                        <p className="text-xs font-mono-code text-slate-500">Repo: {doc.repo}</p>
                      )}
                    </div>

                    <div className="flex flex-wrap gap-2 shrink-0">
                      {doc.htmlUrl && (
                        <a
                          href={doc.htmlUrl}
                          className="inline-flex items-center gap-1.5 px-4 py-2.5 rounded-full text-sm font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] shadow-[0_0_24px_-6px_rgba(137,255,0,0.55)] transition"
                        >
                          <BookOpen className="w-4 h-4" />
                          Open Handbook
                        </a>
                      )}
                      {doc.pdfUrl && (
                        <a
                          href={doc.pdfUrl}
                          className="inline-flex items-center gap-1.5 px-4 py-2.5 rounded-full text-sm font-medium bg-white/[0.06] hover:bg-white/[0.1] text-slate-100 border border-white/[0.1] transition"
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
                        <div
                          key={st.label}
                          className="rounded-2xl bg-black/35 border border-white/[0.07] px-3.5 py-2.5"
                        >
                          <div className="text-[11px] text-slate-500">{st.label}</div>
                          <div className="text-sm font-mono-code font-semibold text-white">{st.value}</div>
                        </div>
                      ))}
                    </div>
                  )}

                  {doc.volumes && (
                    <div className="space-y-2.5">
                      <div className="flex items-center justify-between gap-2">
                        <h4 className="text-xs font-mono-code font-semibold uppercase tracking-wider text-slate-400">
                          PDF Volumes
                        </h4>
                        <a
                          href="/pdf/complete-handbook.pdf"
                          className="text-xs font-medium text-[#89ff00] hover:underline"
                        >
                          Download Master PDF →
                        </a>
                      </div>
                      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
                        {doc.volumes.map((v) => (
                          <a
                            key={v.id}
                            href={v.pdf}
                            className="group rounded-2xl border border-white/[0.08] bg-white/[0.025] hover:border-[#89ff00]/35 hover:bg-[#89ff00]/[0.04] p-3.5 transition flex flex-col gap-1"
                          >
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-xs font-semibold text-slate-200 group-hover:text-[#89ff00] truncate">
                                {v.title}
                              </span>
                              <FileText className="w-3.5 h-3.5 text-slate-500 group-hover:text-[#89ff00] shrink-0" />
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
                <h2 className="text-xs font-mono-code font-semibold uppercase tracking-widest text-slate-400">
                  Upcoming Project Docs
                </h2>
                <button
                  onClick={() => setTab('agent')}
                  className="text-xs font-medium text-[#89ff00] hover:underline transition"
                >
                  How to add a project →
                </button>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
                {soonDocs.map((doc) => (
                  <div
                    key={doc.id}
                    className="rounded-[20px] border border-dashed border-white/[0.11] bg-white/[0.02] p-4.5 flex flex-col gap-2"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <h3 className="text-sm font-semibold text-slate-200">{doc.name}</h3>
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code bg-white/[0.05] text-slate-400">
                        SOON
                      </span>
                    </div>
                    <p className="text-xs text-slate-500 leading-relaxed">{doc.description}</p>
                    {advanced && <p className="text-[11px] font-mono-code text-slate-600 mt-auto pt-1">{doc.repo}</p>}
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
                    className={`px-3.5 py-1.5 rounded-full text-xs font-medium capitalize border transition ${
                      siteCategory === cat
                        ? 'bg-[#89ff00]/15 border-[#89ff00]/40 text-[#89ff00]'
                        : 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:text-white'
                    }`}
                  >
                    {cat === 'all' ? 'All (11)' : cat}
                  </button>
                ))}
              </div>

              <button
                onClick={pingAll}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium bg-white/[0.04] border border-white/[0.1] hover:border-[#89ff00]/45 text-slate-200 transition"
              >
                <Radio className="w-3.5 h-3.5 text-[#89ff00]" />
                Ping All
              </button>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
              {filteredSites.map((site) => {
                const ping = pings[site.id];
                return (
                  <div
                    key={site.id}
                    className="squircle-surface p-4.5 flex flex-col gap-3 hover:border-white/[0.16] transition"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <a
                          href={site.url}
                          target="_blank"
                          rel="noreferrer"
                          className="text-sm font-semibold text-white hover:text-[#89ff00] inline-flex items-center gap-1 transition"
                        >
                          <span className="truncate">{site.name}</span>
                          <ExternalLink className="w-3 h-3 shrink-0 opacity-60" />
                        </a>
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">
                          {site.url.replace('https://', '')}
                        </div>
                      </div>

                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code font-medium shrink-0 border ${
                          site.auth === 'Nexus Auth'
                            ? 'bg-[#89ff00]/10 border-[#89ff00]/30 text-[#89ff00]'
                            : site.auth === 'Public'
                            ? 'bg-sky-500/10 border-sky-500/25 text-sky-300'
                            : 'bg-white/[0.05] border-white/[0.1] text-slate-300'
                        }`}
                      >
                        {site.auth}
                      </span>
                    </div>

                    <p className="text-xs text-slate-400 leading-relaxed">{site.description}</p>

                    {advanced && (
                      <div className="rounded-xl bg-black/40 border border-white/[0.07] p-2.5 text-[11px] space-y-1">
                        <div className="font-mono-code text-slate-300 truncate">Upstream: {site.upstream}</div>
                        {site.advanced && <div className="text-slate-500">{site.advanced}</div>}
                      </div>
                    )}

                    <div className="mt-auto pt-1 flex items-center justify-between gap-2">
                      {site.pingUrl ? (
                        <button
                          onClick={() => void pingSite(site)}
                          className="inline-flex items-center gap-1.5 text-[11px] font-mono-code text-slate-300 hover:text-[#89ff00] transition"
                        >
                          {ping?.status === 'pinging' ? (
                            <RefreshCw className="w-3 h-3 animate-spin text-[#89ff00]" />
                          ) : (
                            <Activity
                              className={`w-3 h-3 ${
                                ping?.status === 'up'
                                  ? 'text-[#89ff00]'
                                  : ping?.status === 'error'
                                  ? 'text-rose-400'
                                  : 'text-slate-500'
                              }`}
                            />
                          )}
                          <span>
                            {ping?.status === 'up'
                              ? `UP · ${ping.ms}ms`
                              : ping?.status === 'error'
                              ? 'UNREACHABLE'
                              : ping?.status === 'pinging'
                              ? 'PINGING...'
                              : 'Ping'}
                          </span>
                        </button>
                      ) : (
                        <span className="text-[11px] font-mono-code text-slate-600">Internal</span>
                      )}

                      <a
                        href={site.url}
                        target="_blank"
                        rel="noreferrer"
                        className="text-[11px] font-medium text-[#89ff00] hover:underline"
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
          <div className="space-y-6">
            {/* Better Stack Live Status Badges */}
            <section className="squircle-surface p-5 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Activity className="w-4 h-4 text-[#89ff00]" />
                  <h2 className="text-sm font-semibold text-white">Better Stack Live Uptime</h2>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => setEditingMonitors((v) => !v)}
                    className="inline-flex items-center gap-1 px-3 py-1 rounded-full text-xs bg-white/[0.04] border border-white/[0.09] text-slate-300 hover:border-[#89ff00]/40"
                  >
                    {editingMonitors ? <Check className="w-3.5 h-3.5 text-[#89ff00]" /> : <Settings2 className="w-3.5 h-3.5" />}
                    {editingMonitors ? 'Done' : 'Monitor IDs'}
                  </button>
                  <a
                    href="https://uptime.betterstack.com/"
                    target="_blank"
                    rel="noreferrer"
                    className="text-xs font-medium text-[#89ff00] hover:underline inline-flex items-center gap-1"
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
                    <div key={m.key} className="rounded-2xl border border-white/[0.07] bg-black/35 p-3.5 space-y-2">
                      <div className="text-xs font-semibold text-slate-200">{m.name}</div>
                      <img src={src} alt={`${m.name} status`} className="h-6 rounded" />
                      {editingMonitors ? (
                        <input
                          value={id}
                          onChange={(e) => saveMonitorId(m.key, e.target.value)}
                          placeholder="Better Stack monitor ID"
                          className="w-full px-2.5 py-1 text-[11px] font-mono-code rounded-lg bg-slate-900 border border-white/[0.1] text-slate-200"
                        />
                      ) : (
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">{m.url}</div>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Server Cards */}
            <section className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {SERVER_NODES.map((node) => (
                <div key={node.id} className="squircle-surface p-5 space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex items-center gap-2">
                        <HardDrive className="w-4 h-4 text-[#89ff00]" />
                        <h3 className="text-sm font-semibold text-white">{node.name}</h3>
                      </div>
                      <div className="text-xs text-slate-400 mt-0.5">
                        {node.role} · {node.provider}
                      </div>
                    </div>
                    <span
                      className={`px-2.5 py-0.5 rounded-full text-[10px] font-mono-code font-medium border ${
                        node.status === 'verified-live'
                          ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                          : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                      }`}
                    >
                      {node.status === 'verified-live' ? 'LIVE' : 'CONFIG'}
                    </span>
                  </div>

                  <p className="text-xs text-slate-400 leading-relaxed">{node.notes}</p>
                  <div className="text-[11px] font-mono-code text-slate-500">{node.locationOrHost}</div>

                  {advanced && node.containers.length > 0 && (
                    <div className="space-y-1.5 pt-2.5 border-t border-white/[0.07]">
                      <div className="text-[10px] font-mono-code uppercase tracking-wider text-slate-500 font-semibold">
                        Containers / Stack
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {node.containers.map((c) => (
                          <span
                            key={c}
                            className="px-2 py-0.5 rounded-md bg-black/40 border border-white/[0.08] text-[11px] font-mono-code text-slate-300"
                          >
                            {c}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}

                  {advanced && node.ports.length > 0 && (
                    <div className="space-y-1 pt-2.5 border-t border-white/[0.07]">
                      <div className="text-[10px] font-mono-code uppercase tracking-wider text-slate-500 font-semibold">
                        Ports
                      </div>
                      {node.ports.map((p) => (
                        <div key={p.port} className="flex items-center justify-between text-[11px]">
                          <span className="font-mono-code text-[#89ff00]">{p.port}</span>
                          <span className="text-slate-400">{p.service}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </section>

            {advanced && (
              <section className="squircle-surface p-5 space-y-3 overflow-x-auto">
                <h2 className="text-sm font-semibold text-white">CI/CD Workflows</h2>
                <table className="w-full text-left text-xs">
                  <thead>
                    <tr className="border-b border-white/[0.08] text-slate-500 font-mono-code">
                      <th className="pb-2 pr-4 font-medium">Repo</th>
                      <th className="pb-2 pr-4 font-medium">Workflow</th>
                      <th className="pb-2 font-medium">Purpose</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-white/[0.05]">
                    {CI_WORKFLOWS.map((wf) => (
                      <tr key={`${wf.repo}-${wf.file}`}>
                        <td className="py-2 pr-4 font-mono-code text-slate-300 whitespace-nowrap">{wf.repo}</td>
                        <td className="py-2 pr-4 font-mono-code text-[#89ff00] whitespace-nowrap">{wf.file}</td>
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
                <h2 className="text-xs font-mono-code font-semibold uppercase tracking-widest text-slate-400">
                  {group}
                </h2>
                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                  {QUICK_LINKS.filter((l) => l.group === group).map((link) => (
                    <a
                      key={link.name}
                      href={link.url}
                      target={link.url.startsWith('http') ? '_blank' : undefined}
                      rel={link.url.startsWith('http') ? 'noreferrer' : undefined}
                      className="group squircle-surface hover:border-[#89ff00]/35 p-4.5 transition flex flex-col gap-1.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-sm font-semibold text-white group-hover:text-[#89ff00]">
                          {link.name}
                        </span>
                        <ExternalLink className="w-3.5 h-3.5 text-slate-500 group-hover:text-[#89ff00] shrink-0" />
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
          <div className="squircle-surface p-6 space-y-4 border-sky-500/20">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="space-y-1">
                <div className="flex items-center gap-2 text-[#89ff00]">
                  <Bot className="w-5 h-5" />
                  <h2 className="text-lg font-bold text-white">AI Agent Documentation Prompt</h2>
                </div>
                <p className="text-sm text-slate-400">
                  Copy this prompt into any AI agent working inside a repo so it documents itself and links into{' '}
                  <span className="font-mono-code text-slate-200">docs.faizal.uk</span>.
                </p>
              </div>

              <button
                onClick={() => void copyPrompt()}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition"
              >
                {copiedPrompt ? <Check className="w-4 h-4" /> : <Copy className="w-4 h-4" />}
                {copiedPrompt ? 'Copied!' : 'Copy Prompt'}
              </button>
            </div>

            <pre className="rounded-2xl bg-black/50 border border-white/[0.08] p-4 text-xs font-mono-code text-slate-300 whitespace-pre-wrap leading-relaxed overflow-x-auto">
              {AI_ONBOARDING_PROMPT}
            </pre>
          </div>
        )}
      </main>

      {/* MacOS Customer Portal–inspired Floating Glass Dock */}
      <div className="fixed bottom-5 left-1/2 z-50 -translate-x-1/2 px-3 max-w-full">
        <nav aria-label="Docs Hub Navigation Dock" className="floating-dock flex items-center gap-1 rounded-full p-1.5">
          {tabs.map(({ id, label, icon: Icon }) => {
            const active = tab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setTab(id)}
                className={`flex items-center gap-1.5 rounded-full px-3 sm:px-3.5 py-2 text-xs font-medium transition-all ${
                  active
                    ? 'bg-[#89ff00] text-[#06080b] font-semibold shadow-[0_0_20px_-4px_rgba(137,255,0,0.65)]'
                    : 'text-slate-300 hover:bg-white/[0.08] hover:text-white'
                }`}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <span className="hidden sm:inline">{label}</span>
              </button>
            );
          })}

          <div className="mx-1 h-5 w-px bg-white/10" />

          <button
            type="button"
            onClick={toggleAdvanced}
            title={`View: ${advanced ? 'Advanced' : 'Basic'} (click to toggle)`}
            className={`flex items-center gap-1 rounded-full px-2.5 sm:px-3 py-2 text-xs font-mono-code font-medium transition ${
              advanced
                ? 'bg-[#89ff00]/15 text-[#89ff00] border border-[#89ff00]/30'
                : 'text-slate-400 hover:bg-white/[0.08] hover:text-white'
            }`}
          >
            <SlidersHorizontal className="w-3.5 h-3.5" />
            <span className="hidden sm:inline">{advanced ? 'ADV' : 'BSC'}</span>
          </button>
        </nav>
      </div>
    </div>
  );
}
