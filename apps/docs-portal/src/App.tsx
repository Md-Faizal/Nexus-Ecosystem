import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  BookOpen,
  Bot,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Copy,
  ExternalLink,
  FileText,
  Globe,
  HardDrive,
  Lock,
  LogOut,
  Monitor,
  Moon,
  Radio,
  RefreshCw,
  Search,
  Server,
  Settings2,
  SlidersHorizontal,
  Sun,
  User,
  X,
} from 'lucide-react';
import {
  AI_ONBOARDING_PROMPT,
  BETTERSTACK_MONITORS,
  DOC_PROJECTS,
  LIVE_SITES,
  QUICK_LINKS,
  type DocProject,
  type LiveSite,
  type QuickLink,
} from './data/catalog';
import { AnimatedSegmentedSlider } from '@nexus/ui/AnimatedSegmentedSlider.jsx';
import { DynamicHalftoneBackground } from '@nexus/ui/DynamicHalftoneBackground.jsx';
import { BetterStackLogo, CloudflareLogo, GitHubLogo } from './components/BrandLogos';

type Tab = 'docs' | 'sites' | 'infra' | 'links' | 'agent';
type ThemeMode = 'system' | 'light' | 'dark';
type PingState = { status: 'idle' | 'pinging' | 'up' | 'error'; ms?: number };

interface AuthProfile {
  name?: string;
  email?: string;
  avatarUrl?: string;
}

interface QuorumCandidate {
  node_id?: string;
  name?: string;
  role?: string;
  status?: string;
  is_leader?: boolean;
  cpu?: { usagePercent?: number };
  memory?: { usedPercent?: number };
  disk?: { usedPercent?: number };
}

interface QuorumStatus {
  leader?: string;
  term?: number;
  quorum_healthy?: boolean;
  candidates?: QuorumCandidate[];
  nodes?: QuorumCandidate[];
}

function LinkIcon({ brand }: { brand?: QuickLink['brand'] }) {
  switch (brand) {
    case 'github':
      return <GitHubLogo className="w-5 h-5 text-white" />;
    case 'cloudflare':
    case 'zerotrust':
      return <CloudflareLogo className="w-5 h-5 text-[#f38020]" />;
    case 'betterstack':
      return <BetterStackLogo className="w-5 h-5 text-[#89ff00]" />;
    case 'health':
      return <Activity className="w-5 h-5 text-[#89ff00]" />;
    case 'pdf':
      return <FileText className="w-5 h-5 text-sky-400" />;
    case 'docs':
    default:
      return <BookOpen className="w-5 h-5 text-[#89ff00]" />;
  }
}

const SITE_GROUPS: { id: LiveSite['category']; label: string }[] = [
  { id: 'core', label: 'Core' },
  { id: 'auth', label: 'Auth & Mail' },
  { id: 'public', label: 'Public' },
  { id: 'ops', label: 'Ops' },
];

export default function App() {
  const [tab, setTab] = useState<Tab>('docs');
  const [selectedDocId, setSelectedDocId] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [advanced, setAdvanced] = useState(() => {
    try {
      return localStorage.getItem('nexus_docs_advanced') === 'true';
    } catch {
      return false;
    }
  });
  const [themeMode, setThemeMode] = useState<ThemeMode>(() => {
    try {
      const saved = localStorage.getItem('nexus_docs_theme');
      if (saved === 'light' || saved === 'dark' || saved === 'system') return saved;
    } catch {
      // ignore
    }
    return 'system';
  });

  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const apply = () => {
      const isDark = themeMode === 'dark' || (themeMode === 'system' && mq.matches);
      document.documentElement.classList.toggle('dark', isDark);
    };
    apply();
    try {
      localStorage.setItem('nexus_docs_theme', themeMode);
    } catch {
      // ignore
    }
    if (themeMode === 'system') {
      mq.addEventListener('change', apply);
      return () => mq.removeEventListener('change', apply);
    }
    return undefined;
  }, [themeMode]);

  const cycleTheme = () => {
    const order: ThemeMode[] = ['system', 'light', 'dark'];
    setThemeMode((prev) => order[(order.indexOf(prev) + 1) % order.length]);
  };

  const ThemeIcon = themeMode === 'light' ? Sun : themeMode === 'dark' ? Moon : Monitor;
  const [pings, setPings] = useState<Record<string, PingState>>({});
  const [copiedPrompt, setCopiedPrompt] = useState(false);

  // Live Quorum infra (no hardcoded nodes, IPs, ports, or roles)
  const [quorum, setQuorum] = useState<QuorumStatus | null>(null);
  const [quorumLoading, setQuorumLoading] = useState(false);
  const [quorumError, setQuorumError] = useState<string | null>(null);

  // Profile menu & auth gate (never render dashboard before /api/auth/me resolves)
  const [profile, setProfile] = useState<AuthProfile | null>(null);
  const [authChecked, setAuthChecked] = useState(false);
  const [signedOut, setSignedOut] = useState(false);
  const [dashExiting, setDashExiting] = useState(false);
  const [profileOpen, setProfileOpen] = useState(false);
  const profileRef = useRef<HTMLDivElement>(null);

  // Global search dropdown
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchIdx, setSearchIdx] = useState(0);
  const searchRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const preSearchTabRef = useRef<{ tab: Tab; docId: string | null } | null>(null);

  // Better Stack monitor IDs (shared localStorage keys with ClusterTab.jsx)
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

  const restorePreSearchTab = () => {
    if (preSearchTabRef.current) {
      setTab(preSearchTabRef.current.tab);
      setSelectedDocId(preSearchTabRef.current.docId);
      preSearchTabRef.current = null;
    }
  };

  useEffect(() => {
    const onOutside = (e: MouseEvent) => {
      if (profileRef.current && !profileRef.current.contains(e.target as Node)) {
        setProfileOpen(false);
      }
      if (searchRef.current && !searchRef.current.contains(e.target as Node)) {
        setSearchOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        searchInputRef.current?.focus();
      } else if (e.key === 'Escape') {
        setSearchOpen(false);
        setProfileOpen(false);
        if (preSearchTabRef.current) {
          setQuery('');
          restorePreSearchTab();
        }
      }
    };
    document.addEventListener('mousedown', onOutside);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onOutside);
      document.removeEventListener('keydown', onKey);
    };
  }, []);

  const redirectToCentralAuth = () => {
    const issuer = ((import.meta as unknown as { env?: Record<string, string> }).env?.VITE_NEXUS_AUTH_ISSUER || 'https://auth.faizal.uk').replace(/\/+$/, '');
    const target = encodeURIComponent(window.location.href);
    window.location.replace(`${issuer}/?next=${target}`);
  };

  const loadProfile = () => {
    fetch('/api/auth/me', { credentials: 'include' })
      .then((r) => {
        if (r.status === 401 || r.status === 403) {
          setSignedOut(true);
          setProfile(null);
          redirectToCentralAuth();
          return null;
        }
        if (r.ok) {
          setSignedOut(false);
          return r.json();
        }
        setSignedOut(true);
        setProfile(null);
        redirectToCentralAuth();
        return null;
      })
      .then((data) => {
        if (!data) return;
        const u = data.user || data.data || data;
        if (u && (u.email || u.username || u.name)) {
          setProfile({
            name: u.name || u.full_name || u.display_name || u.username || 'Admin',
            email: u.email,
            avatarUrl: u.avatar_url || u.avatarUrl || undefined,
          });
          setSignedOut(false);
        } else {
          setSignedOut(true);
          redirectToCentralAuth();
        }
      })
      .catch(() => {
        setSignedOut(true);
        redirectToCentralAuth();
      })
      .finally(() => {
        setAuthChecked(true);
      });
  };

  useEffect(() => {
    loadProfile();
  }, []);

  const fetchQuorum = async () => {
    setQuorumLoading(true);
    setQuorumError(null);
    try {
      const token = localStorage.getItem('nexus_auth_token');
      const res = await fetch('/api/quorum/status', {
        credentials: 'include',
        headers: token ? { Authorization: `Bearer ${token}` } : undefined,
      });
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = await res.json();
      setQuorum(data);
    } catch (err) {
      setQuorumError(err instanceof Error ? err.message : 'Unavailable');
    } finally {
      setQuorumLoading(false);
    }
  };

  useEffect(() => {
    if (tab === 'infra' && profile && !quorum && !quorumLoading) {
      void fetchQuorum();
    }
  }, [tab, profile]);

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
    setProfileOpen(false);
    setDashExiting(true);
    try {
      localStorage.removeItem('nexus_auth_token');
    } catch {
      // ignore
    }
    window.setTimeout(() => {
      const issuer = ((import.meta as unknown as { env?: Record<string, string> }).env?.VITE_NEXUS_AUTH_ISSUER || 'https://auth.faizal.uk').replace(/\/+$/, '');
      window.location.href = `${issuer}/api/auth/sso-logout?next=${encodeURIComponent(`${window.location.origin}/`)}`;
    }, 360);
  };

  const q = query.trim().toLowerCase();

  // Uniform sorted docs list (live first, then alphabetical)
  const sortedDocs = useMemo(
    () =>
      [...DOC_PROJECTS]
        .filter(
          (d) =>
            !q ||
            d.name.toLowerCase().includes(q) ||
            d.summary.toLowerCase().includes(q) ||
            d.repo.toLowerCase().includes(q)
        )
        .sort((a, b) => {
          if (a.status !== b.status) return a.status === 'live' ? -1 : 1;
          return a.name.localeCompare(b.name);
        }),
    [q]
  );

  const selectedDoc: DocProject | undefined = selectedDocId
    ? DOC_PROJECTS.find((d) => d.id === selectedDocId)
    : undefined;

  const filteredSites = useMemo(
    () =>
      LIVE_SITES.filter(
        (s) =>
          !q ||
          s.name.toLowerCase().includes(q) ||
          s.url.toLowerCase().includes(q) ||
          s.summary.toLowerCase().includes(q)
      ),
    [q]
  );

  const filteredLinks = useMemo(
    () =>
      QUICK_LINKS.filter(
        (l) =>
          !q ||
          l.name.toLowerCase().includes(q) ||
          l.meta.toLowerCase().includes(q) ||
          l.group.toLowerCase().includes(q)
      ),
    [q]
  );

  // Auto-switch to the best matching tab when the current tab has 0 matches; remember origin tab to restore on cancel
  useEffect(() => {
    if (!q || q.length < 2) {
      if (!q && preSearchTabRef.current) {
        restorePreSearchTab();
      }
      return;
    }
    if (!preSearchTabRef.current) {
      preSearchTabRef.current = { tab, docId: selectedDocId };
    }
    const counts: Record<Tab, number> = {
      docs: sortedDocs.length + DOC_PROJECTS.reduce((n, d) => n + (d.volumes || []).filter((v) => v.title.toLowerCase().includes(q)).length, 0),
      sites: filteredSites.length,
      infra: (BETTERSTACK_MONITORS.some((m) => m.name.toLowerCase().includes(q) || 'better stack uptime'.includes(q)) || 'quorum cluster nodes infra server'.includes(q)) ? 1 : 0,
      links: filteredLinks.length,
      agent: 'agent onboarding prompt document repo'.includes(q) ? 1 : 0,
    };
    if (counts[tab] === 0) {
      const nextTab = (['docs', 'sites', 'links', 'infra', 'agent'] as Tab[]).find((t) => counts[t] > 0);
      if (nextTab) {
        if (nextTab !== 'docs') setSelectedDocId(null);
        setTab(nextTab);
      }
    }
  }, [q, sortedDocs.length, filteredSites.length, filteredLinks.length]);

  const tabs: { id: Tab; label: string; icon: typeof BookOpen }[] = [
    { id: 'docs', label: 'Docs', icon: BookOpen },
    { id: 'sites', label: 'Sites', icon: Globe },
    { id: 'infra', label: 'Infra', icon: Server },
    { id: 'links', label: 'Links', icon: Cloud },
    { id: 'agent', label: 'Agent', icon: Bot },
  ];

  // Unified global search results across docs, volumes, sites, links, and sections
  type SearchHit = {
    id: string;
    group: string;
    title: string;
    meta: string;
    href?: string;
    external?: boolean;
    onSelect: () => void;
  };

  const searchResults = useMemo<SearchHit[]>(() => {
    const hits: SearchHit[] = [];
    const match = (s?: string) => Boolean(s && s.toLowerCase().includes(q));

    if (!q || tabs.some((t) => match(t.label))) {
      tabs.forEach((t) => {
        if (!q || match(t.label)) {
          hits.push({
            id: `tab-${t.id}`,
            group: 'Pages',
            title: t.label,
            meta: 'Switch view',
            onSelect: () => {
              setTab(t.id);
              if (t.id !== 'docs') setSelectedDocId(null);
            },
          });
        }
      });
    }

    DOC_PROJECTS.forEach((d) => {
      if (!q || match(d.name) || match(d.summary) || match(d.repo)) {
        hits.push({
          id: `doc-${d.id}`,
          group: 'Docs',
          title: d.name,
          meta: d.status === 'live' ? 'Live' : 'Planned',
          onSelect: () => {
            setTab('docs');
            setSelectedDocId(d.id);
          },
        });
      }
      if (q && d.volumes) {
        d.volumes.forEach((v) => {
          if (match(v.title) || match(v.id)) {
            hits.push({
              id: `vol-${d.id}-${v.id}`,
              group: 'PDF Volumes',
              title: v.title,
              meta: `${d.name} · PDF`,
              href: v.pdf,
              onSelect: () => {
                window.location.href = v.pdf;
              },
            });
          }
        });
      }
    });

    LIVE_SITES.forEach((s) => {
      if (!q || match(s.name) || match(s.url) || match(s.summary) || match(s.auth)) {
        hits.push({
          id: `site-${s.id}`,
          group: 'Sites',
          title: s.name,
          meta: s.url.replace('https://', ''),
          href: s.url,
          external: true,
          onSelect: () => {
            window.open(s.url, '_blank', 'noreferrer');
          },
        });
      }
    });

    QUICK_LINKS.forEach((l) => {
      if (!q || match(l.name) || match(l.meta) || match(l.group)) {
        const ext = l.url.startsWith('http');
        hits.push({
          id: `link-${l.name}`,
          group: 'Links',
          title: l.name,
          meta: l.meta,
          href: l.url,
          external: ext,
          onSelect: () => {
            if (ext) window.open(l.url, '_blank', 'noreferrer');
            else window.location.href = l.url;
          },
        });
      }
    });

    return hits.slice(0, 12);
  }, [q]);

  const runSearchHit = (hit: SearchHit) => {
    preSearchTabRef.current = null;
    setSearchOpen(false);
    setQuery('');
    hit.onSelect();
  };

  const initials = (profile?.name || profile?.email || 'MF')
    .split(/\s+/)
    .map((p) => p[0])
    .join('')
    .slice(0, 2)
    .toUpperCase();

  const liveNodes: QuorumCandidate[] = quorum?.candidates || quorum?.nodes || [];

  useEffect(() => {
    const url = new URL(window.location.href);
    if (url.searchParams.has('from_auth')) {
      url.searchParams.delete('from_auth');
      window.history.replaceState(null, '', url.pathname + url.search + url.hash);
    }
  }, []);

  if (!authChecked || signedOut || !profile) {
    return (
      <div className="relative min-h-screen">
        <DynamicHalftoneBackground />
        <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
          <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
            <div className="flex items-center gap-2.5 min-w-0 pl-1">
              <img
                src="/favicon.svg?v=fz"
                alt="FZ"
                className="h-6 w-auto shrink-0 drop-shadow-[0_0_12px_rgba(137,255,0,0.28)]"
              />
            </div>
          </header>
        </div>
      </div>
    );
  }

  return (
    <div className="relative min-h-screen flex flex-col pt-20 pb-28">
      <DynamicHalftoneBackground />
      {/* Floating Glass Header Dock */}
      <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
        <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
          <button
            type="button"
            onClick={() => {
              setTab('docs');
              setSelectedDocId(null);
            }}
            className="flex items-center gap-2.5 min-w-0 pl-1"
          >
            <img
              src="/favicon.svg?v=fz"
              alt="FZ"
              className="h-6 w-auto shrink-0 drop-shadow-[0_0_12px_rgba(137,255,0,0.28)]"
            />
            <span className="hidden sm:flex items-center gap-2 min-w-0">
              <span className="text-sm font-semibold text-white truncate">Docs</span>
              <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full text-[10px] font-mono-code bg-[#89ff00]/12 text-[#89ff00] border border-[#89ff00]/25">
                <Lock className="w-2.5 h-2.5" />
                SSO
              </span>
            </span>
          </button>

          <div className="relative flex-1 max-w-sm" ref={searchRef}>
            <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              ref={searchInputRef}
              value={query}
              onFocus={() => {
                if (query.trim().length > 0) setSearchOpen(true);
              }}
              onChange={(e) => {
                const next = e.target.value;
                setQuery(next);
                setSearchIdx(0);
                setSearchOpen(next.trim().length > 0);
              }}
              onKeyDown={(e) => {
                if (e.key === 'ArrowDown') {
                  e.preventDefault();
                  setSearchOpen(true);
                  setSearchIdx((i) => (searchResults.length ? (i + 1) % searchResults.length : 0));
                } else if (e.key === 'ArrowUp') {
                  e.preventDefault();
                  setSearchIdx((i) => (searchResults.length ? (i - 1 + searchResults.length) % searchResults.length : 0));
                } else if (e.key === 'Enter' && searchOpen && searchResults[searchIdx]) {
                  e.preventDefault();
                  runSearchHit(searchResults[searchIdx]);
                }
              }}
              placeholder="Search docs, PDFs, sites, links... (Ctrl+K)"
              className="liquid-glass-pill w-full pl-8 pr-8 py-1.5 text-xs rounded-full text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => {
                  setQuery('');
                  setSearchIdx(0);
                  setSearchOpen(false);
                  restorePreSearchTab();
                  searchInputRef.current?.focus();
                }}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-slate-500 hover:text-white transition"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}

            {searchOpen && q.length > 0 && (
              <div className="absolute left-0 right-0 mt-2.5 liquid-glass-panel p-1.5 z-50 content-in max-h-80 overflow-y-auto no-scrollbar">
                {searchResults.length === 0 ? (
                  <div className="px-3 py-4 text-center text-xs text-slate-500">
                    No matches for "{query}"
                  </div>
                ) : (
                  <div className="space-y-0.5">
                    {searchResults.map((hit, idx) => (
                      <button
                        key={hit.id}
                        type="button"
                        onMouseEnter={() => setSearchIdx(idx)}
                        onClick={() => runSearchHit(hit)}
                        className={`w-full text-left px-3 py-2 rounded-xl flex items-center justify-between gap-3 transition ${
                          idx === searchIdx ? 'bg-[#89ff00]/14 text-white' : 'hover:bg-white/[0.05] text-slate-200'
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="text-xs font-medium truncate">{hit.title}</div>
                          <div className="text-[10px] font-mono-code text-slate-500 truncate">
                            {hit.group} · {hit.meta}
                          </div>
                        </div>
                        {hit.external ? (
                          <ExternalLink className="w-3 h-3 text-slate-500 shrink-0" />
                        ) : (
                          <ChevronRight className="w-3.5 h-3.5 text-slate-500 shrink-0" />
                        )}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>

          <div className="relative" ref={profileRef}>
            <button
              type="button"
              onClick={() => setProfileOpen((v) => !v)}
              className="liquid-glass-pill flex items-center gap-1.5 pl-1 pr-2.5 py-1 rounded-full"
            >
              <span className="h-6 w-6 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-[10px] font-mono-code font-bold text-[#89ff00] overflow-hidden shrink-0">
                {profile?.avatarUrl ? (
                  <img src={profile.avatarUrl} alt="" className="w-full h-full object-cover" />
                ) : (
                  initials
                )}
              </span>
              <span className="hidden sm:inline text-xs font-medium text-slate-200 max-w-[110px] truncate">
                {profile?.name || 'Account'}
              </span>
              <ChevronDown className="w-3 h-3 text-slate-400" />
            </button>

            {profileOpen && (
              <div className="absolute right-0 mt-2.5 w-64 liquid-glass-panel p-2 z-50 content-in">
                <div className="px-3 py-2 border-b border-white/[0.08] flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-white truncate">{profile?.name || 'Account'}</div>
                    <div className="text-[11px] font-mono-code text-slate-400 truncate">
                      {profile?.email || 'Loading account…'}
                    </div>
                  </div>
                  <a
                    href="https://auth.faizal.uk/account"
                    target="_blank"
                    rel="noreferrer"
                    title="Open Nexus Account"
                    aria-label="Open Nexus Account"
                    className="liquid-glass-circle h-7 w-7 text-slate-200 hover:text-[#89ff00] shrink-0"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                  </a>
                </div>
                <div className="py-1 space-y-0.5">
                  <a
                    href="https://admin.faizal.uk/"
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
      <main key={`${tab}-${selectedDocId ?? 'list'}`} className={`relative z-10 flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-6 space-y-5 ${dashExiting ? 'animate-dashboard-exit' : 'animate-dashboard-enter'}`}>
        {/* DOCS: Uniform List -> Detail View */}
        {tab === 'docs' && !selectedDoc && (
          <section className="squircle-surface p-3 sm:p-4">
            <div className="flex items-center justify-between px-2 pb-3 border-b border-white/[0.07]">
              <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
                Documentation ({sortedDocs.length})
              </h2>
              <button
                type="button"
                onClick={() => setTab('agent')}
                className="text-xs text-[#89ff00] hover:underline"
              >
                Add project →
              </button>
            </div>
            <div className="divide-y divide-white/[0.06]">
              {sortedDocs.map((doc) => (
                <button
                  key={doc.id}
                  type="button"
                  onClick={() => setSelectedDocId(doc.id)}
                  className="w-full text-left px-2 sm:px-3 py-3.5 flex items-center justify-between gap-4 hover:bg-white/[0.03] rounded-xl transition group"
                >
                  <div className="min-w-0 space-y-0.5">
                    <div className="flex items-center gap-2.5">
                      <span className="text-sm font-semibold text-white group-hover:text-[#89ff00] transition truncate">
                        {doc.name}
                      </span>
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code font-medium shrink-0 border ${
                          doc.status === 'live'
                            ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                            : 'bg-white/[0.04] border-white/[0.08] text-slate-500'
                        }`}
                      >
                        {doc.status === 'live' ? 'LIVE' : 'PLANNED'}
                      </span>
                    </div>
                    <div className="text-xs text-slate-400 truncate">
                      {doc.summary}
                      {advanced && <span className="font-mono-code text-slate-600"> · {doc.repo}</span>}
                    </div>
                  </div>
                  <ChevronRight className="w-4 h-4 text-slate-600 group-hover:text-[#89ff00] shrink-0 transition" />
                </button>
              ))}
            </div>
          </section>
        )}

        {tab === 'docs' && selectedDoc && (
          <section className="squircle-surface p-6 space-y-5">
            <button
              type="button"
              onClick={() => setSelectedDocId(null)}
              aria-label="Back to all docs"
              title="All docs"
              className="inline-flex items-center gap-2 text-xs font-medium text-slate-300 hover:text-white transition group"
            >
              <span className="liquid-glass-circle h-9 w-9 text-white group-hover:text-[#89ff00]">
                <ChevronLeft className="w-4 h-4 -ml-0.5" />
              </span>
              <span>All docs</span>
            </button>

            <div className="flex flex-col sm:flex-row sm:items-start justify-between gap-4">
              <div className="space-y-1.5">
                <div className="flex items-center gap-2.5 flex-wrap">
                  <h2 className="text-2xl font-bold tracking-tight text-white">{selectedDoc.name}</h2>
                  <span
                    className={`px-2.5 py-0.5 rounded-full text-[10px] font-mono-code font-semibold border ${
                      selectedDoc.status === 'live'
                        ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                        : 'bg-white/[0.04] border-white/[0.08] text-slate-400'
                    }`}
                  >
                    {selectedDoc.status === 'live' ? 'LIVE' : 'PLANNED'}
                  </span>
                </div>
                <p className="text-sm text-slate-400">{selectedDoc.summary}</p>
                <p className="text-[11px] font-mono-code text-slate-500">{selectedDoc.repo}</p>
              </div>

              <div className="flex flex-wrap gap-2 shrink-0">
                {selectedDoc.htmlUrl && (
                  <a
                    href={selectedDoc.htmlUrl}
                    className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition"
                  >
                    <BookOpen className="w-3.5 h-3.5" />
                    Open Handbook
                  </a>
                )}
                {selectedDoc.pdfUrl && (
                  <a
                    href={selectedDoc.pdfUrl}
                    className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-medium bg-white/[0.06] hover:bg-white/[0.1] text-slate-100 border border-white/[0.1] transition"
                  >
                    <FileText className="w-3.5 h-3.5" />
                    PDFs
                  </a>
                )}
              </div>
            </div>

            {selectedDoc.stats && (
              <div className="flex flex-wrap gap-2">
                {selectedDoc.stats.map((st) => (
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

            {selectedDoc.volumes && selectedDoc.volumes.length > 0 && (
              <div className="space-y-2.5 pt-2 border-t border-white/[0.07]">
                <div className="flex items-center justify-between text-xs">
                  <span className="font-mono-code uppercase tracking-wider text-slate-500">Volumes</span>
                  {selectedDoc.masterPdfUrl && (
                    <a href={selectedDoc.masterPdfUrl} className="text-[#89ff00] hover:underline font-medium">
                      Master PDF →
                    </a>
                  )}
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                  {selectedDoc.volumes.map((v) => (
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

            {selectedDoc.status === 'planned' && (
              <div className="rounded-2xl bg-black/35 border border-white/[0.08] p-4 flex flex-wrap items-center justify-between gap-3">
                <span className="text-xs text-slate-400">
                  Docs not published yet. Use the Agent Guide prompt inside this repo to build and link it.
                </span>
                <button
                  type="button"
                  onClick={() => setTab('agent')}
                  className="text-xs font-medium text-[#89ff00] hover:underline"
                >
                  Open Agent Guide →
                </button>
              </div>
            )}
          </section>
        )}

        {/* SITES: Grouped & Sorted */}
        {tab === 'sites' && (
          <div className="space-y-4">
            <div className="flex items-center justify-between">
              <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
                Sites ({filteredSites.length})
              </h2>
              <button
                type="button"
                onClick={pingAll}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200"
              >
                <Radio className="w-3.5 h-3.5 text-[#89ff00]" />
                Ping All
              </button>
            </div>

            {SITE_GROUPS.map((group) => {
              const items = filteredSites
                .filter((s) => s.category === group.id)
                .sort((a, b) => a.name.localeCompare(b.name));
              if (items.length === 0) return null;
              return (
                <section key={group.id} className="squircle-surface p-3 sm:p-4">
                  <div className="px-2 pb-2 border-b border-white/[0.06] text-[11px] font-mono-code uppercase tracking-wider text-slate-500">
                    {group.label}
                  </div>
                  <div className="divide-y divide-white/[0.05]">
                    {items.map((site) => {
                      const ping = pings[site.id];
                      return (
                        <div
                          key={site.id}
                          className="px-2 py-2.5 flex flex-wrap sm:flex-nowrap items-center justify-between gap-3"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <a
                                href={site.url}
                                target="_blank"
                                rel="noreferrer"
                                className="text-sm font-semibold text-white hover:text-[#89ff00] truncate transition"
                              >
                                {site.name}
                              </a>
                              <span
                                className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code shrink-0 border ${
                                  site.auth === 'Nexus'
                                    ? 'bg-[#89ff00]/10 border-[#89ff00]/30 text-[#89ff00]'
                                    : site.auth === 'Public'
                                    ? 'bg-sky-500/10 border-sky-500/25 text-sky-300'
                                    : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                                }`}
                              >
                                {site.auth}
                              </span>
                            </div>
                            <div className="text-xs text-slate-500 truncate">
                              <span className="font-mono-code text-slate-400">{site.url.replace('https://', '')}</span>
                              <span className="mx-1.5 text-slate-700">·</span>
                              {site.summary}
                            </div>
                          </div>

                          <div className="flex items-center gap-3 shrink-0 text-[11px]">
                            {site.pingUrl ? (
                              <button
                                type="button"
                                onClick={() => void pingSite(site)}
                                className="inline-flex items-center gap-1 font-mono-code text-slate-300 hover:text-[#89ff00] w-16 justify-end"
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
                                  : 'Ping'}
                              </button>
                            ) : (
                              <span className="font-mono-code text-slate-700 w-16 text-right">—</span>
                            )}
                            <a
                              href={site.url}
                              target="_blank"
                              rel="noreferrer"
                              className="text-slate-400 hover:text-[#89ff00] transition"
                              aria-label={`Open ${site.name}`}
                            >
                              <ExternalLink className="w-3.5 h-3.5" />
                            </a>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </section>
              );
            })}
          </div>
        )}

        {/* INFRA: Dynamic Live Quorum API + Better Stack */}
        {tab === 'infra' && (
          <div className="space-y-5">
            <section className="squircle-surface p-5 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <BetterStackLogo className="w-4 h-4 text-[#89ff00]" />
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

            {/* Dynamic Quorum Nodes (zero hardcoded node names/IPs/ports) */}
            <section className="squircle-surface p-5 space-y-4">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <HardDrive className="w-4 h-4 text-[#89ff00]" />
                  <h2 className="text-sm font-semibold text-white">Live Cluster Nodes</h2>
                </div>
                <button
                  type="button"
                  onClick={() => void fetchQuorum()}
                  className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200"
                >
                  <RefreshCw className={`w-3.5 h-3.5 text-[#89ff00] ${quorumLoading ? 'animate-spin' : ''}`} />
                  Refresh
                </button>
              </div>

              {quorumError && (
                <div className="rounded-xl bg-black/35 border border-white/[0.08] p-4 text-xs text-slate-400">
                  Live quorum data unavailable ({quorumError}). Sign in via Nexus Console or check `/api/quorum/status`.
                </div>
              )}

              {!quorumError && liveNodes.length === 0 && !quorumLoading && (
                <div className="rounded-xl bg-black/35 border border-white/[0.08] p-4 text-xs text-slate-500">
                  No cluster nodes reported by <span className="font-mono-code">/api/quorum/status</span>.
                </div>
              )}

              {liveNodes.length > 0 && (
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {liveNodes.map((n, i) => {
                    const name = n.name || n.node_id || `node-${i + 1}`;
                    const online = (n.status || '').toLowerCase() === 'online';
                    return (
                      <div key={name} className="rounded-xl border border-white/[0.07] bg-black/35 p-4 space-y-2">
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-sm font-mono-code font-semibold text-white">{name}</span>
                          <span
                            className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code border ${
                              online
                                ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                                : 'bg-white/[0.05] border-white/[0.1] text-slate-400'
                            }`}
                          >
                            {n.is_leader ? 'LEADER' : n.status?.toUpperCase() || 'UNKNOWN'}
                          </span>
                        </div>
                        {advanced && (
                          <div className="text-[11px] font-mono-code text-slate-400 flex flex-wrap gap-3">
                            {n.role && <span>role: {n.role}</span>}
                            {typeof n.cpu?.usagePercent === 'number' && <span>cpu: {Math.round(n.cpu.usagePercent)}%</span>}
                            {typeof n.memory?.usedPercent === 'number' && <span>mem: {Math.round(n.memory.usedPercent)}%</span>}
                            {typeof n.disk?.usedPercent === 'number' && <span>disk: {Math.round(n.disk.usedPercent)}%</span>}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          </div>
        )}

        {/* LINKS: Grouped, Sorted, Real Brand Logos */}
        {tab === 'links' && (
          <div className="space-y-4">
            {(['Cloud', 'Repositories', 'Endpoints'] as const).map((group) => {
              const items = filteredLinks
                .filter((l) => l.group === group)
                .sort((a, b) => a.name.localeCompare(b.name));
              if (items.length === 0) return null;
              return (
                <section key={group} className="squircle-surface p-3 sm:p-4">
                  <div className="px-2 pb-2 border-b border-white/[0.06] text-[11px] font-mono-code uppercase tracking-wider text-slate-500">
                    {group}
                  </div>
                  <div className="divide-y divide-white/[0.05]">
                    {items.map((link) => (
                      <a
                        key={link.name}
                        href={link.url}
                        target={link.url.startsWith('http') ? '_blank' : undefined}
                        rel={link.url.startsWith('http') ? 'noreferrer' : undefined}
                        className="group px-2 py-3 flex items-center justify-between gap-3 hover:bg-white/[0.03] rounded-xl transition"
                      >
                        <div className="flex items-center gap-3 min-w-0">
                          <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0">
                            <LinkIcon brand={link.brand} />
                          </span>
                          <div className="min-w-0">
                            <div className="text-sm font-semibold text-white group-hover:text-[#89ff00] truncate transition">
                              {link.name}
                            </div>
                            <div className="text-[11px] font-mono-code text-slate-500 truncate">{link.meta}</div>
                          </div>
                        </div>
                        <ExternalLink className="w-3.5 h-3.5 text-slate-600 group-hover:text-[#89ff00] shrink-0 transition" />
                      </a>
                    ))}
                  </div>
                </section>
              );
            })}
          </div>
        )}

        {/* AGENT */}
        {tab === 'agent' && (
          <section className="squircle-surface p-5 sm:p-6 space-y-4">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <Bot className="w-4 h-4 text-[#89ff00]" />
                <h2 className="text-sm font-semibold text-white">Repo Onboarding Prompt</h2>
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

      {/* Fixed Bottom Floating Glass Dock with Draggable Sliding Page Selector */}
      <div className="fixed bottom-5 left-1/2 z-50 -translate-x-1/2 px-3 max-w-full">
        <nav aria-label="Docs Hub Navigation Dock" className="floating-dock flex items-center gap-1 rounded-full p-1.5">
          <AnimatedSegmentedSlider
            options={tabs}
            value={tab}
            onChange={(next) => {
              setTab(next);
              if (next !== 'docs') setSelectedDocId(null);
            }}
          />

          <div className="mx-1 h-5 w-px bg-white/10" />

          <button
            type="button"
            onClick={cycleTheme}
            title={`Theme: ${themeMode} (click to switch)`}
            aria-label={`Theme: ${themeMode}`}
            className="flex items-center gap-1 rounded-full px-2.5 py-2 text-xs font-medium text-slate-400 hover:bg-white/[0.08] hover:text-white transition"
          >
            <ThemeIcon className="w-3.5 h-3.5" />
            <span className="hidden sm:inline capitalize">{themeMode}</span>
          </button>

          <button
            type="button"
            onClick={toggleAdvanced}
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
    </div>
  );
}
