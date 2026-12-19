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
  GripVertical,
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
type DockPos = { x: number; y: number } | null;

interface AuthProfile {
  name?: string;
  email?: string;
}

const DOCK_POS_KEY = 'nexus_docs_dock_pos';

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

  // Profile menu
  const [profile, setProfile] = useState<AuthProfile | null>(null);
  const [profileOpen, setProfileOpen] = useState(false);
  const profileRef = useRef<HTMLDivElement>(null);

  // Better Stack monitor IDs (shared key with ClusterTab.jsx)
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

  // Draggable bottom dock state
  const dockRef = useRef<HTMLElement>(null);
  const dragState = useRef<{
    active: boolean;
    moved: boolean;
    pointerId: number;
    startX: number;
    startY: number;
    originX: number;
    originY: number;
  } | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [dockPos, setDockPos] = useState<DockPos>(() => {
    try {
      const raw = localStorage.getItem(DOCK_POS_KEY);
      if (!raw) return null;
      const parsed = JSON.parse(raw);
      if (typeof parsed.x === 'number' && typeof parsed.y === 'number') {
        return { x: parsed.x, y: parsed.y };
      }
    } catch {
      // ignore
    }
    return null;
  });

  const clampPos = (x: number, y: number) => {
    const el = dockRef.current;
    const w = el ? el.offsetWidth : 340;
    const h = el ? el.offsetHeight : 52;
    const pad = 10;
    return {
      x: Math.min(Math.max(x, pad), Math.max(pad, window.innerWidth - w - pad)),
      y: Math.min(Math.max(y, pad), Math.max(pad, window.innerHeight - h - pad)),
    };
  };

  useEffect(() => {
    const onResize = () => {
      setDockPos((prev) => (prev ? clampPos(prev.x, prev.y) : null));
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);

  const onDockPointerDown = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    const el = dockRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    dragState.current = {
      active: true,
      moved: false,
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      originX: rect.left,
      originY: rect.top,
    };
  };

  const onDockPointerMove = (e: React.PointerEvent<HTMLElement>) => {
    const ds = dragState.current;
    if (!ds || !ds.active || e.pointerId !== ds.pointerId) return;
    const dx = e.clientX - ds.startX;
    const dy = e.clientY - ds.startY;
    if (!ds.moved && Math.hypot(dx, dy) < 5) return;
    if (!ds.moved) {
      ds.moved = true;
      setIsDragging(true);
      e.currentTarget.setPointerCapture(e.pointerId);
    }
    setDockPos(clampPos(ds.originX + dx, ds.originY + dy));
  };

  const onDockPointerUp = (e: React.PointerEvent<HTMLElement>) => {
    const ds = dragState.current;
    if (!ds || e.pointerId !== ds.pointerId) return;
    if (ds.moved) {
      const el = dockRef.current;
      if (el) {
        const rect = el.getBoundingClientRect();
        const clamped = clampPos(rect.left, rect.top);
        setDockPos(clamped);
        try {
          localStorage.setItem(DOCK_POS_KEY, JSON.stringify(clamped));
        } catch {
          // ignore
        }
      }
      setTimeout(() => setIsDragging(false), 0);
    }
    dragState.current = null;
  };

  const resetDock = () => {
    setDockPos(null);
    try {
      localStorage.removeItem(DOCK_POS_KEY);
    } catch {
      // ignore
    }
  };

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
            name: u.name || u.full_name || u.display_name || u.username || 'Admin',
            email: u.email,
          });
        }
      })
      .catch(() => {});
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
      // ignore
    }
  };

  const saveMonitorId = (key: string, value: string) => {
    const next = { ...monitorIds, [key]: value };
    setMonitorIds(next);
    try {
      localStorage.setItem('nexus_betterstack_monitors', JSON.stringify(next));
    } catch {
      // ignore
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
      setPings((prev) => ({
        ...prev,
        [site.id]: { status: 'up', ms: Math.round(performance.now() - start) },
      }));
    } catch {
      setPings((prev) => ({ ...prev, [site.id]: { status: 'error' } }));
    }
  };

  const pingAll = () => {
    LIVE_SITES.filter((s) => s.pingUrl).forEach((s) => void pingSite(s));
  };

  const copyPrompt = async () => {
    try {
      await navigator.clipboard.writeText(AI_ONBOARDING_PROMPT);
      setCopiedPrompt(true);
      setTimeout(() => setCopiedPrompt(false), 1800);
    } catch {
      // ignore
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
          d.summary.toLowerCase().includes(q) ||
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
          s.summary.toLowerCase().includes(q) ||
          s.upstream.toLowerCase().includes(q);
        return matchCat && matchQ;
      }),
    [q, siteCategory]
  );

  const liveDocs = filteredDocs.filter((d) => d.status === 'live');
  const plannedDocs = filteredDocs.filter((d) => d.status === 'planned');

  const tabs: { id: Tab; label: string; icon: typeof BookOpen }[] = [
    { id: 'docs', label: 'Docs', icon: BookOpen },
    { id: 'sites', label: 'Sites', icon: Globe },
    { id: 'servers', label: 'Infra', icon: Server },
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
    <div className="min-h-screen flex flex-col pt-20 pb-28">
      {/* Floating Glass Header Dock */}
      <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
        <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
          <button
            type="button"
            onClick={() => setTab('docs')}
            className="flex items-center gap-2.5 min-w-0 pl-1"
          >
            <span className="h-8 w-8 rounded-full bg-[#89ff00]/12 border border-[#89ff00]/35 flex items-center justify-center font-mono-code text-xs font-bold text-[#89ff00] shrink-0">
              N
            </span>
            <span className="hidden sm:flex items-center gap-2 min-w-0">
              <span className="text-sm font-semibold text-white truncate">docs.faizal.uk</span>
              <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full text-[10px] font-mono-code bg-[#89ff00]/12 text-[#89ff00] border border-[#89ff00]/25">
                <Lock className="w-2.5 h-2.5" />
                SSO
              </span>
            </span>
          </button>

          <div className="relative flex-1 max-w-xs">
            <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search..."
              className="w-full pl-8 pr-3 py-1.5 text-xs rounded-full bg-white/[0.05] border border-white/[0.08] text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/45 transition"
            />
          </div>

          <div className="relative" ref={profileRef}>
            <button
              type="button"
              onClick={() => setProfileOpen((v) => !v)}
              className="flex items-center gap-1.5 pl-1 pr-2.5 py-1 rounded-full bg-white/[0.04] border border-white/[0.08] hover:border-[#89ff00]/35 transition"
            >
              <span className="h-6 w-6 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-[10px] font-mono-code font-bold text-[#89ff00]">
                {initials}
              </span>
              <span className="hidden sm:inline text-xs font-medium text-slate-200 max-w-[90px] truncate">
                {profile?.name || 'Admin'}
              </span>
              <ChevronDown className="w-3 h-3 text-slate-400" />
            </button>

            {profileOpen && (
              <div className="absolute right-0 mt-2.5 w-60 squircle-surface p-2 z-50 content-in">
                <div className="px-3 py-2 border-b border-white/[0.08]">
                  <div className="text-xs font-semibold text-white truncate">{profile?.name || 'Nexus Admin'}</div>
                  <div className="text-[11px] font-mono-code text-slate-400 truncate">
                    {profile?.email || 'Nexus SSO session'}
                  </div>
                </div>
                <div className="py-1 space-y-0.5">
                  <a
                    href="https://faizal.uk/admin"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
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
                    className="w-full flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
                  >
                    <span className="inline-flex items-center gap-2">
                      <SlidersHorizontal className="w-3.5 h-3.5 text-slate-400" />
                      Mode
                    </span>
                    <span className="font-mono-code text-[10px] text-[#89ff00]">
                      {advanced ? 'ADV' : 'BASIC'}
                    </span>
                  </button>
                </div>
                <div className="pt-1 border-t border-white/[0.08]">
                  <button
                    type="button"
                    onClick={handleLogout}
                    className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-xs text-rose-300 hover:bg-rose-500/10"
                  >
                    <LogOut className="w-3.5 h-3.5" />
                    Sign out
                  </button>
                </div>
              </div>
            )}
          </div>
        </header>
      </div>

      {/* Main Content with utkal/uca Page Transition */}
      <main key={tab} className="page-in flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-6 space-y-6">
        {/* DOCS */}
        {tab === 'docs' && (
          <div className="space-y-6">
            {liveDocs.map((doc) => (
              <section
                key={doc.id}
                className="squircle-surface p-6 space-y-5 border-[#89ff00]/25 bg-gradient-to-br from-[#0e150f] via-[#0c1016] to-[#0a0d12]"
              >
                <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-4">
                  <div className="space-y-2">
                    <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono-code font-semibold bg-[#89ff00]/15 text-[#89ff00] border border-[#89ff00]/30">
                      <span className="h-1.5 w-1.5 rounded-full bg-[#89ff00] shadow-[0_0_8px_#89ff00]" />
                      LIVE
                    </span>
                    <h2 className="text-2xl font-bold tracking-tight text-white">{doc.name}</h2>
                    <p className="text-sm text-slate-400">{doc.summary}</p>
                    {advanced && <p className="text-[11px] font-mono-code text-slate-500">{doc.repo}</p>}
                  </div>

                  <div className="flex flex-wrap gap-2 shrink-0">
                    <a
                      href={doc.htmlUrl}
                      className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition"
                    >
                      <BookOpen className="w-3.5 h-3.5" />
                      Handbook
                    </a>
                    <a
                      href={doc.pdfUrl}
                      className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-medium bg-white/[0.06] hover:bg-white/[0.1] text-slate-100 border border-white/[0.1] transition"
                    >
                      <FileText className="w-3.5 h-3.5" />
                      PDFs
                    </a>
                  </div>
                </div>

                {doc.stats && (
                  <div className="flex flex-wrap gap-2">
                    {doc.stats.map((st) => (
                      <div
                        key={st.label}
                        className="rounded-xl bg-black/35 border border-white/[0.07] px-3 py-1.5 flex items-baseline gap-2"
                      >
                        <span className="text-[11px] text-slate-500">{st.label}</span>
                        <span className="text-xs font-mono-code font-semibold text-white">{st.value}</span>
                      </div>
                    ))}
                  </div>
                )}

                {doc.volumes && (
                  <div className="space-y-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-mono-code uppercase tracking-wider text-slate-500">Volumes</span>
                      <a href="/pdf/complete-handbook.pdf" className="text-[#89ff00] hover:underline font-medium">
                        Master PDF →
                      </a>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                      {doc.volumes.map((v) => (
                        <a
                          key={v.id}
                          href={v.pdf}
                          className="group rounded-xl border border-white/[0.07] bg-white/[0.02] hover:border-[#89ff00]/35 px-3 py-2.5 flex items-center justify-between gap-2 transition"
                        >
                          <span className="text-xs font-medium text-slate-200 group-hover:text-[#89ff00] truncate">
                            {v.title}
                          </span>
                          <FileText className="w-3.5 h-3.5 text-slate-600 group-hover:text-[#89ff00] shrink-0" />
                        </a>
                      ))}
                    </div>
                  </div>
                )}
              </section>
            ))}

            {/* Planned docs compact list */}
            <section className="squircle-surface p-5 space-y-3">
              <div className="flex items-center justify-between">
                <h3 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">Planned</h3>
                <button
                  type="button"
                  onClick={() => setTab('agent')}
                  className="text-xs text-[#89ff00] hover:underline"
                >
                  Add project →
                </button>
              </div>
              <div className="divide-y divide-white/[0.06]">
                {plannedDocs.map((doc) => (
                  <div key={doc.id} className="py-2.5 flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-sm font-medium text-slate-200">{doc.name}</div>
                      <div className="text-xs text-slate-500 truncate">
                        {doc.summary}
                        {advanced && <span className="font-mono-code text-slate-600"> · {doc.repo}</span>}
                      </div>
                    </div>
                    <span className="px-2 py-0.5 rounded-full text-[10px] font-mono-code bg-white/[0.05] text-slate-500 shrink-0">
                      SOON
                    </span>
                  </div>
                ))}
              </div>
            </section>
          </div>
        )}

        {/* SITES */}
        {tab === 'sites' && (
          <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap gap-1.5">
                {(['all', 'core', 'auth', 'public', 'ops'] as const).map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setSiteCategory(cat)}
                    className={`px-3 py-1 rounded-full text-xs capitalize border transition ${
                      siteCategory === cat
                        ? 'bg-[#89ff00]/15 border-[#89ff00]/40 text-[#89ff00]'
                        : 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:text-white'
                    }`}
                  >
                    {cat === 'all' ? `All (${LIVE_SITES.length})` : cat}
                  </button>
                ))}
              </div>
              <button
                type="button"
                onClick={pingAll}
                className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-xs bg-white/[0.04] border border-white/[0.1] hover:border-[#89ff00]/40 text-slate-200 transition"
              >
                <Radio className="w-3.5 h-3.5 text-[#89ff00]" />
                Ping All
              </button>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
              {filteredSites.map((site) => {
                const ping = pings[site.id];
                return (
                  <div key={site.id} className="squircle-surface p-4 flex flex-col gap-2.5">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <a
                          href={site.url}
                          target="_blank"
                          rel="noreferrer"
                          className="text-sm font-semibold text-white hover:text-[#89ff00] inline-flex items-center gap-1 transition"
                        >
                          <span className="truncate">{site.name}</span>
                          <ExternalLink className="w-3 h-3 opacity-60 shrink-0" />
                        </a>
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">
                          {site.url.replace('https://', '')}
                        </div>
                      </div>
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code shrink-0 border ${
                          site.auth === 'Nexus'
                            ? 'bg-[#89ff00]/10 border-[#89ff00]/30 text-[#89ff00]'
                            : site.auth === 'Public'
                            ? 'bg-sky-500/10 border-sky-500/25 text-sky-300'
                            : 'bg-white/[0.05] border-white/[0.1] text-slate-300'
                        }`}
                      >
                        {site.auth}
                      </span>
                    </div>

                    <p className="text-xs text-slate-400">{site.summary}</p>

                    {advanced && (
                      <div className="rounded-xl bg-black/40 border border-white/[0.07] px-2.5 py-2 text-[11px] font-mono-code space-y-0.5">
                        <div className="text-slate-300 truncate">{site.upstream}</div>
                        {site.notes && <div className="text-slate-500 font-sans">{site.notes}</div>}
                      </div>
                    )}

                    <div className="mt-auto pt-1 flex items-center justify-between text-[11px]">
                      {site.pingUrl ? (
                        <button
                          type="button"
                          onClick={() => void pingSite(site)}
                          className="inline-flex items-center gap-1.5 font-mono-code text-slate-300 hover:text-[#89ff00]"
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
                          {ping?.status === 'up'
                            ? `${ping.ms}ms`
                            : ping?.status === 'error'
                            ? 'ERR'
                            : ping?.status === 'pinging'
                            ? '...'
                            : 'Ping'}
                        </button>
                      ) : (
                        <span className="font-mono-code text-slate-600">—</span>
                      )}
                      <a href={site.url} target="_blank" rel="noreferrer" className="text-[#89ff00] hover:underline">
                        Open →
                      </a>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* INFRA */}
        {tab === 'servers' && (
          <div className="space-y-5">
            <section className="squircle-surface p-5 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Activity className="w-4 h-4 text-[#89ff00]" />
                  <h2 className="text-sm font-semibold text-white">Better Stack</h2>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setEditingMonitors((v) => !v)}
                    className="inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-xs bg-white/[0.04] border border-white/[0.09] text-slate-300 hover:border-[#89ff00]/40"
                  >
                    {editingMonitors ? <Check className="w-3.5 h-3.5 text-[#89ff00]" /> : <Settings2 className="w-3.5 h-3.5" />}
                    {editingMonitors ? 'Done' : 'IDs'}
                  </button>
                  <a
                    href="https://uptime.betterstack.com/"
                    target="_blank"
                    rel="noreferrer"
                    className="text-xs text-[#89ff00] hover:underline inline-flex items-center gap-1"
                  >
                    Open <ExternalLink className="w-3 h-3" />
                  </a>
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                {BETTERSTACK_MONITORS.map((m) => {
                  const id = monitorIds[m.key] || m.defaultId;
                  return (
                    <div key={m.key} className="rounded-xl border border-white/[0.07] bg-black/35 p-3 space-y-2">
                      <div className="text-xs font-medium text-slate-200">{m.name}</div>
                      <img
                        src={`https://incidents.betterstack.com/status-badges/${m.defaultStyle}/monitor/${encodeURIComponent(id)}.svg`}
                        alt={m.name}
                        className="h-6 rounded"
                      />
                      {editingMonitors ? (
                        <input
                          value={id}
                          onChange={(e) => saveMonitorId(m.key, e.target.value)}
                          className="w-full px-2 py-1 text-[11px] font-mono-code rounded bg-slate-900 border border-white/[0.1] text-slate-200"
                        />
                      ) : (
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">{m.url}</div>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>

            <section className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {SERVER_NODES.map((node) => (
                <div key={node.id} className="squircle-surface p-4.5 space-y-2.5">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex items-center gap-2">
                        <HardDrive className="w-4 h-4 text-[#89ff00]" />
                        <h3 className="text-sm font-mono-code font-semibold text-white">{node.name}</h3>
                      </div>
                      <div className="text-xs text-slate-400">{node.role}</div>
                    </div>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border ${
                        node.status === 'live'
                          ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                          : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                      }`}
                    >
                      {node.status === 'live' ? 'LIVE' : 'CFG'}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono-code text-slate-500">{node.host}</div>
                  <p className="text-xs text-slate-400">{node.notes}</p>

                  {advanced && node.containers.length > 0 && (
                    <div className="pt-2 border-t border-white/[0.07] flex flex-wrap gap-1.5">
                      {node.containers.map((c) => (
                        <span
                          key={c}
                          className="px-2 py-0.5 rounded-md bg-black/40 border border-white/[0.08] text-[11px] font-mono-code text-slate-300"
                        >
                          {c}
                        </span>
                      ))}
                    </div>
                  )}

                  {advanced && node.ports.length > 0 && (
                    <div className="pt-2 border-t border-white/[0.07] space-y-1">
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
              <section className="squircle-surface p-5 overflow-x-auto">
                <h3 className="text-xs font-mono-code uppercase tracking-wider text-slate-400 mb-3">CI/CD</h3>
                <table className="w-full text-left text-xs">
                  <thead>
                    <tr className="border-b border-white/[0.08] text-slate-500 font-mono-code">
                      <th className="pb-2 pr-4 font-medium">Repo</th>
                      <th className="pb-2 pr-4 font-medium">File</th>
                      <th className="pb-2 font-medium">Target</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-white/[0.05]">
                    {CI_WORKFLOWS.map((wf) => (
                      <tr key={`${wf.repo}-${wf.file}`}>
                        <td className="py-2 pr-4 font-mono-code text-slate-300 whitespace-nowrap">{wf.repo}</td>
                        <td className="py-2 pr-4 font-mono-code text-[#89ff00] whitespace-nowrap">{wf.file}</td>
                        <td className="py-2 text-slate-400">{wf.target}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
          </div>
        )}

        {/* LINKS */}
        {tab === 'links' && (
          <div className="space-y-5">
            {(['Cloud', 'Repos', 'Endpoints'] as const).map((group) => (
              <section key={group} className="space-y-2.5">
                <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-500">{group}</h2>
                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                  {QUICK_LINKS.filter((l) => l.group === group).map((link) => (
                    <a
                      key={link.name}
                      href={link.url}
                      target={link.url.startsWith('http') ? '_blank' : undefined}
                      rel={link.url.startsWith('http') ? 'noreferrer' : undefined}
                      className="group squircle-surface hover:border-[#89ff00]/35 p-4 flex items-center justify-between gap-3 transition"
                    >
                      <div className="min-w-0">
                        <div className="text-sm font-semibold text-white group-hover:text-[#89ff00] truncate">
                          {link.name}
                        </div>
                        <div className="text-[11px] font-mono-code text-slate-500 truncate">{link.meta}</div>
                      </div>
                      <ExternalLink className="w-3.5 h-3.5 text-slate-500 group-hover:text-[#89ff00] shrink-0" />
                    </a>
                  ))}
                </div>
              </section>
            ))}
          </div>
        )}

        {/* AGENT */}
        {tab === 'agent' && (
          <section className="squircle-surface p-5 sm:p-6 space-y-4">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <Bot className="w-4 h-4 text-[#89ff00]" />
                <h2 className="text-sm font-semibold text-white">Repo Docs Onboarding Prompt</h2>
              </div>
              <button
                type="button"
                onClick={() => void copyPrompt()}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition"
              >
                {copiedPrompt ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                {copiedPrompt ? 'Copied' : 'Copy'}
              </button>
            </div>
            <pre className="rounded-2xl bg-black/50 border border-white/[0.08] p-4 text-xs font-mono-code text-slate-300 whitespace-pre-wrap leading-relaxed overflow-x-auto">
              {AI_ONBOARDING_PROMPT}
            </pre>
          </section>
        )}
      </main>

      {/* Draggable Floating Glass Dock */}
      <nav
        ref={dockRef}
        aria-label="Docs Hub Navigation Dock"
        onPointerDown={onDockPointerDown}
        onPointerMove={onDockPointerMove}
        onPointerUp={onDockPointerUp}
        onPointerCancel={onDockPointerUp}
        style={
          dockPos
            ? { left: dockPos.x, top: dockPos.y, transform: 'none' }
            : { left: '50%', bottom: 20, transform: 'translateX(-50%)' }
        }
        className={`floating-dock fixed z-50 flex items-center gap-1 rounded-full p-1.5 select-none touch-none ${
          isDragging ? 'cursor-grabbing ring-1 ring-[#89ff00]/35' : 'cursor-grab'
        }`}
      >
        <span
          onDoubleClick={resetDock}
          title="Drag to move · Double-click to reset"
          className="px-1 text-slate-500 hover:text-slate-300 hidden sm:flex items-center"
        >
          <GripVertical className="w-3.5 h-3.5" />
        </span>

        {tabs.map(({ id, label, icon: Icon }) => {
          const active = tab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => {
                if (isDragging) return;
                setTab(id);
              }}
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
          onClick={() => {
            if (isDragging) return;
            toggleAdvanced();
          }}
          title="Toggle Basic / Advanced"
          className={`flex items-center gap-1 rounded-full px-2.5 py-2 text-xs font-mono-code font-medium transition ${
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
  );
}
