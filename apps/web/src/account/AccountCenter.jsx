import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  KeyRound,
  Laptop,
  Layers3,
  Lock,
  LogOut,
  Monitor,
  Moon,
  RefreshCw,
  Search,
  Server,
  Shield,
  SlidersHorizontal,
  Sun,
  UserRound,
  X,
} from 'lucide-react';
import { monogramComplete } from '../assets';
import { nexusAuth } from '../sdk/nexus-auth';
import NexusAuthModal from '../shared/NexusAuthModal';
import { AnimatedSegmentedSlider } from './components/AnimatedSegmentedSlider';
import { DynamicHalftoneBackground } from './components/DynamicHalftoneBackground';
import { readableEvent } from './components/ui';
import { OverviewTab } from './tabs/OverviewTab';
import { AppsTab } from './tabs/AppsTab';
import { DevicesTab } from './tabs/DevicesTab';
import { SecurityTab } from './tabs/SecurityTab';
import { ActivityTab } from './tabs/ActivityTab';
import './account.css';

const TABS = [
  { id: 'overview', label: 'Overview', icon: UserRound },
  { id: 'apps', label: 'Apps', icon: Layers3 },
  { id: 'devices', label: 'Devices', icon: Laptop },
  { id: 'security', label: 'Security', icon: KeyRound },
  { id: 'activity', label: 'Activity', icon: Activity },
];

const EMPTY_DATA = {
  grants: [],
  apps: [],
  sessions: [],
  tokens: [],
  activity: [],
  errors: {},
};

function requestJson(path, options) {
  return nexusAuth.request(path, options).then((response) => {
    if (!response.success) {
      throw new Error(response.error || 'The request could not be completed.');
    }
    return response;
  });
}

function getInitialTab() {
  const hash = window.location.hash.slice(1);
  return TABS.some((t) => t.id === hash) ? hash : 'overview';
}

export default function AccountCenter() {
  const [tab, setTab] = useState(getInitialTab);
  const [user, setUser] = useState(null);
  const [data, setData] = useState(EMPTY_DATA);
  const [loading, setLoading] = useState(true);
  const [signedOut, setSignedOut] = useState(false);
  const [busyAction, setBusyAction] = useState('');
  const [notice, setNotice] = useState(null);

  // Basic / Advanced toggle (matches docs portal)
  const [advanced, setAdvanced] = useState(() => {
    try {
      return localStorage.getItem('nexus_account_advanced') === 'true';
    } catch {
      return false;
    }
  });

  // Theme mode (matches docs portal: system / light / dark)
  const [themeMode, setThemeMode] = useState(() => {
    try {
      const saved =
        localStorage.getItem('nexus_account_theme') ||
        localStorage.getItem('nexus_theme_mode');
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
      localStorage.setItem('nexus_account_theme', themeMode);
      localStorage.setItem('nexus_theme_mode', themeMode);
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
    const order = ['system', 'light', 'dark'];
    setThemeMode((prev) => order[(order.indexOf(prev) + 1) % order.length]);
  };

  const toggleAdvanced = () => {
    const next = !advanced;
    setAdvanced(next);
    try {
      localStorage.setItem('nexus_account_advanced', String(next));
    } catch {
      // ignore
    }
  };

  const ThemeIcon = themeMode === 'light' ? Sun : themeMode === 'dark' ? Moon : Monitor;

  // Search state (docs portal pattern: auto-tab switch + cancel-restore + arrow keys)
  const [query, setQuery] = useState('');
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchIdx, setSearchIdx] = useState(0);
  const searchRef = useRef(null);
  const searchInputRef = useRef(null);
  const preSearchTabRef = useRef(null);

  // Profile dropdown
  const [profileOpen, setProfileOpen] = useState(false);
  const profileRef = useRef(null);

  const notify = useCallback((type, text) => {
    setNotice({ type, text });
  }, []);

  useEffect(() => {
    if (!notice) return undefined;
    const timer = window.setTimeout(() => setNotice(null), 4200);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const navigateTab = useCallback((nextTab) => {
    setTab(nextTab);
    window.history.replaceState(null, '', `/account#${nextTab}`);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  }, []);

  const restorePreSearchTab = useCallback(() => {
    if (preSearchTabRef.current) {
      setTab(preSearchTabRef.current);
      window.history.replaceState(null, '', `/account#${preSearchTabRef.current}`);
      preSearchTabRef.current = null;
    }
  }, []);

  const loadAccount = useCallback(async () => {
    setLoading(true);
    setSignedOut(false);
    try {
      const token = nexusAuth.getAccessToken();
      const meRes = await fetch('/api/auth/me', {
        credentials: 'include',
        headers: token ? { Authorization: `Bearer ${token}` } : undefined,
      });
      if (meRes.status === 401 || meRes.status === 403) {
        setLoading(false);
        setSignedOut(true);
        return;
      }
      const profile = await meRes.json();
      if (!profile.success || !profile.user) {
        setLoading(false);
        setSignedOut(true);
        return;
      }
      setUser(profile.user);

      const endpoints = [
        ['grants', '/api/auth/grants', 'grants'],
        ['apps', '/api/auth/apps', 'apps'],
        ['sessions', '/api/auth/sessions', 'sessions'],
        ['tokens', '/api/auth/tokens', 'tokens'],
        ['activity', '/api/auth/activity', 'activity'],
      ];
      const results = await Promise.allSettled(
        endpoints.map(([, path]) => requestJson(path))
      );
      const nextData = { ...EMPTY_DATA, errors: {} };

      results.forEach((result, idx) => {
        const [key, , listKey] = endpoints[idx];
        if (result.status === 'fulfilled') {
          nextData[key] = result.value[listKey] || [];
        } else {
          nextData.errors[key] = result.reason?.message || 'Unable to load this section.';
        }
      });

      const authFailure = results.some(
        (result) => result.status === 'rejected' && result.reason?.status === 401
      );
      if (authFailure) {
        nexusAuth.setSession(null, null);
        setUser(null);
        setSignedOut(true);
        return;
      }
      setData(nextData);
    } catch (error) {
      if (error.status === 401) {
        nexusAuth.setSession(null, null);
        setUser(null);
        setSignedOut(true);
      } else {
        notify('error', error.message || 'Account data could not be loaded.');
      }
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    loadAccount();
  }, [loadAccount]);

  useEffect(() => {
    const syncHash = () => setTab(getInitialTab());
    window.addEventListener('hashchange', syncHash);
    return () => window.removeEventListener('hashchange', syncHash);
  }, []);

  useEffect(() => {
    const onOutside = (e) => {
      if (profileRef.current && !profileRef.current.contains(e.target)) {
        setProfileOpen(false);
      }
      if (searchRef.current && !searchRef.current.contains(e.target)) {
        setSearchOpen(false);
      }
    };
    const onKey = (e) => {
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
  }, [restorePreSearchTab]);

  const q = query.trim().toLowerCase();

  // Unified global search results (same structure as docs portal)
  const searchResults = useMemo(() => {
    const hits = [];
    const match = (s) => Boolean(s && String(s).toLowerCase().includes(q));

    if (!q || TABS.some((t) => match(t.label))) {
      TABS.forEach((t) => {
        if (!q || match(t.label)) {
          hits.push({
            id: `tab-${t.id}`,
            group: 'Pages',
            title: t.label,
            meta: 'Switch view',
            onSelect: () => navigateTab(t.id),
          });
        }
      });
    }

    data.grants.forEach((g) => {
      if (match(g.app_name) || match(g.app_slug) || match(g.description)) {
        hits.push({
          id: `grant-${g.id}`,
          group: 'Authorized Apps',
          title: g.app_name,
          meta: g.app_slug || 'Connected app',
          onSelect: () => navigateTab('apps'),
        });
      }
    });

    data.apps.forEach((a) => {
      if (match(a.name) || match(a.slug) || match(a.description)) {
        hits.push({
          id: `app-${a.id}`,
          group: 'Ecosystem Apps',
          title: a.name,
          meta: a.is_first_party ? 'First-party' : 'Third-party',
          onSelect: () => navigateTab('apps'),
        });
      }
    });

    data.sessions.forEach((s) => {
      if (match(s.device_name) || match(s.client_app) || match(s.ip_address) || match(s.device_type)) {
        hits.push({
          id: `session-${s.id}`,
          group: 'Devices',
          title: s.device_name || s.client_app || 'Device',
          meta: s.is_current ? 'This device' : s.ip_address || 'Session',
          onSelect: () => navigateTab('devices'),
        });
      }
    });

    data.tokens.forEach((t) => {
      if (match(t.name) || match(t.prefix)) {
        hits.push({
          id: `token-${t.id}`,
          group: 'Tokens',
          title: t.name,
          meta: `${t.prefix}••••••`,
          onSelect: () => navigateTab('security'),
        });
      }
    });

    ['Password reset', 'Security PIN', 'Recovery question', 'CLI device authorization'].forEach(
      (label) => {
        if (q && match(label)) {
          hits.push({
            id: `action-${label}`,
            group: 'Security',
            title: label,
            meta: label.includes('CLI') ? 'Devices' : 'Security',
            onSelect: () => navigateTab(label.includes('CLI') ? 'devices' : 'security'),
          });
        }
      }
    );

    data.activity.forEach((ev) => {
      const title = readableEvent(ev.event);
      if (q && (match(title) || match(ev.details))) {
        hits.push({
          id: `act-${ev.id}`,
          group: 'Activity',
          title,
          meta: ev.details || 'Account event',
          onSelect: () => navigateTab('activity'),
        });
      }
    });

    return hits.slice(0, 12);
  }, [q, data, navigateTab]);

  // Auto-switch to the best matching tab while typing
  useEffect(() => {
    if (!q || q.length < 2) {
      if (!q && preSearchTabRef.current) {
        restorePreSearchTab();
      }
      return;
    }
    if (!preSearchTabRef.current) {
      preSearchTabRef.current = tab;
    }
    const counts = {
      overview: 'overview profile identity checkup email'.includes(q) ? 1 : 0,
      apps:
        data.grants.filter((g) => `${g.app_name} ${g.app_slug} ${g.description}`.toLowerCase().includes(q)).length +
        data.apps.filter((a) => `${a.name} ${a.slug} ${a.description}`.toLowerCase().includes(q)).length,
      devices:
        data.sessions.filter((s) => `${s.device_name} ${s.client_app} ${s.ip_address}`.toLowerCase().includes(q)).length +
        ('cli device authorize code'.includes(q) ? 1 : 0),
      security:
        data.tokens.filter((t) => `${t.name} ${t.prefix}`.toLowerCase().includes(q)).length +
        ('password pin recovery question token pat'.includes(q) ? 1 : 0),
      activity: data.activity.filter((ev) => `${readableEvent(ev.event)} ${ev.details}`.toLowerCase().includes(q)).length,
    };
    if (counts[tab] === 0) {
      const next = TABS.map((t) => t.id).find((id) => counts[id] > 0);
      if (next) setTab(next);
    }
  }, [q, data, tab, restorePreSearchTab]);

  const runSearchHit = (hit) => {
    preSearchTabRef.current = null;
    setSearchOpen(false);
    setQuery('');
    hit.onSelect();
  };

  const runAction = async (actionId, action, successText) => {
    setBusyAction(actionId);
    setNotice(null);
    try {
      await action();
      notify('success', successText);
      await loadAccount();
    } catch (error) {
      notify('error', error.message || 'The action could not be completed.');
    } finally {
      setBusyAction('');
    }
  };

  const copyText = async (text, successText) => {
    try {
      await navigator.clipboard.writeText(text);
      notify('success', successText);
    } catch {
      notify('error', 'Clipboard access is unavailable.');
    }
  };

  const handleLogout = async () => {
    setBusyAction('sign-out');
    setProfileOpen(false);
    try {
      await nexusAuth.logout();
      setUser(null);
      setSignedOut(true);
    } finally {
      setBusyAction('');
    }
  };

  const initials = (user?.full_name || user?.email || 'MF')
    .split(/\s+/)
    .map((p) => p[0])
    .join('')
    .slice(0, 2)
    .toUpperCase();

  if (signedOut) {
    return (
      <div className="nexus-account-root relative min-h-screen">
        <DynamicHalftoneBackground />
        <NexusAuthModal
          isOpen
          fullPage
          productName="Nexus Account"
          onClose={() => window.location.assign('/')}
          onSuccess={loadAccount}
        />
      </div>
    );
  }

  return (
    <div className="nexus-account-root relative min-h-screen flex flex-col pt-20 pb-28">
      <DynamicHalftoneBackground />

      {/* Floating Glass Header Dock (copied from docs portal) */}
      <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
        <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
          <button
            type="button"
            onClick={() => navigateTab('overview')}
            className="flex items-center gap-2.5 min-w-0 pl-1 cursor-pointer"
          >
            <img
              src={monogramComplete}
              alt="FZ"
              className="h-6 w-auto shrink-0 drop-shadow-[0_0_12px_rgba(137,255,0,0.28)]"
            />
            <span className="hidden sm:flex items-center gap-2 min-w-0">
              <span className="text-sm font-semibold text-white truncate">Account</span>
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
                  setSearchIdx((i) =>
                    searchResults.length ? (i - 1 + searchResults.length) % searchResults.length : 0
                  );
                } else if (e.key === 'Enter' && searchOpen && searchResults[searchIdx]) {
                  e.preventDefault();
                  runSearchHit(searchResults[searchIdx]);
                }
              }}
              placeholder="Search apps, devices, tokens, activity... (Ctrl+K)"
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
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-slate-500 hover:text-white transition cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}

            {searchOpen && q.length > 0 && (
              <div className="absolute left-0 right-0 mt-2.5 liquid-glass-panel p-1.5 z-50 content-in max-h-80 overflow-y-auto no-scrollbar">
                {searchResults.length === 0 ? (
                  <div className="px-3 py-4 text-center text-xs text-slate-500">
                    No matches for &ldquo;{query}&rdquo;
                  </div>
                ) : (
                  <div className="space-y-0.5">
                    {searchResults.map((hit, idx) => (
                      <button
                        key={hit.id}
                        type="button"
                        onMouseEnter={() => setSearchIdx(idx)}
                        onClick={() => runSearchHit(hit)}
                        className={`w-full text-left px-3 py-2 rounded-xl flex items-center justify-between gap-3 transition cursor-pointer ${
                          idx === searchIdx
                            ? 'bg-[#89ff00]/14 text-white'
                            : 'hover:bg-white/[0.05] text-slate-200'
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="text-xs font-medium truncate">{hit.title}</div>
                          <div className="text-[10px] font-mono-code text-slate-500 truncate">
                            {hit.group} · {hit.meta}
                          </div>
                        </div>
                        <ChevronRight className="w-3.5 h-3.5 text-slate-500 shrink-0" />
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
              className="liquid-glass-pill flex items-center gap-1.5 pl-1 pr-2.5 py-1 rounded-full cursor-pointer"
            >
              <span className="h-6 w-6 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-[10px] font-mono-code font-bold text-[#89ff00] overflow-hidden">
                {user?.avatar_url ? (
                  <img src={user.avatar_url} alt="" className="w-full h-full object-cover" />
                ) : (
                  initials
                )}
              </span>
              <span className="hidden sm:inline text-xs font-medium text-slate-200 max-w-[110px] truncate">
                {user?.full_name || 'Account'}
              </span>
              <ChevronDown className="w-3 h-3 text-slate-400" />
            </button>

            {profileOpen && (
              <div className="absolute right-0 mt-2.5 w-64 liquid-glass-panel p-2 z-50 content-in">
                <div className="px-3 py-2 border-b border-white/[0.08] flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-white truncate">
                      {user?.full_name || 'Account'}
                    </div>
                    <div className="text-[11px] font-mono-code text-slate-400 truncate">
                      {user?.email || 'Loading account…'}
                    </div>
                  </div>
                </div>
                <div className="py-1 space-y-0.5">
                  <a
                    href="https://docs.faizal.uk"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
                  >
                    <span className="inline-flex items-center gap-2">
                      <BookOpen className="w-3.5 h-3.5 text-[#89ff00]" />
                      Docs Hub
                    </span>
                    <ExternalLink className="w-3 h-3 text-slate-500" />
                  </a>
                  <a
                    href="/admin"
                    className="flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
                  >
                    <span className="inline-flex items-center gap-2">
                      <Server className="w-3.5 h-3.5 text-slate-400" />
                      Admin Console
                    </span>
                    <ChevronRight className="w-3 h-3 text-slate-500" />
                  </a>
                  <button
                    type="button"
                    onClick={() => {
                      setProfileOpen(false);
                      loadAccount();
                    }}
                    disabled={loading}
                    className="w-full flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06] cursor-pointer disabled:opacity-50"
                  >
                    <span className="inline-flex items-center gap-2">
                      <RefreshCw className={`w-3.5 h-3.5 text-slate-400 ${loading ? 'animate-spin' : ''}`} />
                      Refresh
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      toggleAdvanced();
                      setProfileOpen(false);
                    }}
                    className="w-full flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06] cursor-pointer"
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
                    disabled={busyAction === 'sign-out'}
                    className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-xs text-rose-300 hover:bg-rose-500/10 cursor-pointer disabled:opacity-50"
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

      {/* Floating Notice Toast */}
      {notice && (
        <div className="fixed top-20 left-1/2 -translate-x-1/2 z-50 px-4 max-w-[92vw] content-in">
          <div
            role="status"
            className={`liquid-glass-panel inline-flex items-center gap-2.5 px-4 py-2 text-xs font-medium ${
              notice.type === 'success' ? 'text-[#89ff00]' : 'text-rose-300'
            }`}
          >
            {notice.type === 'success' ? (
              <Check className="w-3.5 h-3.5 shrink-0" />
            ) : (
              <Shield className="w-3.5 h-3.5 shrink-0" />
            )}
            <span>{notice.text}</span>
            <button
              type="button"
              onClick={() => setNotice(null)}
              aria-label="Dismiss"
              className="opacity-70 hover:opacity-100 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* Main Content with Docs Portal Transition */}
      <main
        key={tab}
        className="relative z-10 page-in flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-6 space-y-5"
      >
        {loading && !user ? (
          <div className="space-y-4">
            <section className="squircle-surface p-6 animate-pulse space-y-3">
              <div className="flex items-center gap-4">
                <div className="h-16 w-16 rounded-full bg-white/[0.06]" />
                <div className="space-y-2 flex-1">
                  <div className="h-5 w-44 rounded-lg bg-white/[0.06]" />
                  <div className="h-3.5 w-60 rounded-lg bg-white/[0.05]" />
                </div>
              </div>
            </section>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              {[0, 1, 2].map((i) => (
                <div key={i} className="squircle-surface p-5 h-28 animate-pulse" />
              ))}
            </div>
          </div>
        ) : user ? (
          <>
            {tab === 'overview' && (
              <OverviewTab
                user={user}
                data={data}
                advanced={advanced}
                onCopy={copyText}
                onNavigate={navigateTab}
              />
            )}
            {tab === 'apps' && (
              <AppsTab
                grants={data.grants}
                apps={data.apps}
                errors={data.errors}
                advanced={advanced}
                busyAction={busyAction}
                onRetry={loadAccount}
                onGrant={(app) =>
                  runAction(
                    `grant-add:${app.id}`,
                    () =>
                      requestJson(`/api/auth/grants/${encodeURIComponent(app.id)}`, {
                        method: 'POST',
                        body: JSON.stringify({
                          scopes: Array.isArray(app.allowed_scopes) && app.allowed_scopes.length > 0
                            ? app.allowed_scopes
                            : ['profile:read'],
                        }),
                      }),
                    `Authorized ${app.name}.`
                  )
                }
                onRevoke={(grant) =>
                  runAction(
                    `grant:${grant.app_id}`,
                    () =>
                      requestJson(`/api/auth/grants/${encodeURIComponent(grant.app_id)}`, {
                        method: 'DELETE',
                      }),
                    `Removed access for ${grant.app_name}.`
                  )
                }
              />
            )}
            {tab === 'devices' && (
              <DevicesTab
                sessions={data.sessions}
                error={data.errors.sessions}
                advanced={advanced}
                busyAction={busyAction}
                requestJson={requestJson}
                onNotify={notify}
                onRetry={loadAccount}
                onRevokeSession={(session) =>
                  runAction(
                    `session:${session.id}`,
                    () =>
                      requestJson(`/api/auth/sessions/${encodeURIComponent(session.id)}`, {
                        method: 'DELETE',
                      }),
                    'Device session signed out.'
                  )
                }
                onRevokeAll={() =>
                  runAction(
                    'sessions:all',
                    () => requestJson('/api/auth/sessions', { method: 'DELETE' }),
                    'Signed out all other devices.'
                  )
                }
              />
            )}
            {tab === 'security' && (
              <SecurityTab
                user={user}
                tokens={data.tokens}
                error={data.errors.tokens}
                advanced={advanced}
                busyAction={busyAction}
                requestJson={requestJson}
                onNotify={notify}
                onReload={loadAccount}
                onCopy={copyText}
                onRevokeToken={(token) =>
                  runAction(
                    `token:${token.id}`,
                    () =>
                      requestJson(`/api/auth/tokens/${encodeURIComponent(token.id)}`, {
                        method: 'DELETE',
                      }),
                    'Access token revoked.'
                  )
                }
              />
            )}
            {tab === 'activity' && (
              <ActivityTab
                activity={data.activity}
                error={data.errors.activity}
                advanced={advanced}
                query={query}
                onRetry={loadAccount}
              />
            )}
          </>
        ) : (
          <section className="squircle-surface p-8 text-center text-sm text-slate-400">
            Account profile unavailable.
          </section>
        )}
      </main>

      {/* Fixed Bottom Floating Glass Dock (copied from docs portal) */}
      <div className="fixed bottom-5 left-1/2 z-50 -translate-x-1/2 px-3 max-w-full">
        <nav
          aria-label="Account Navigation Dock"
          className="floating-dock flex items-center gap-1 rounded-full p-1.5"
        >
          <AnimatedSegmentedSlider options={TABS} value={tab} onChange={navigateTab} />

          <div className="mx-1 h-5 w-px bg-white/10" />

          <button
            type="button"
            onClick={cycleTheme}
            title={`Theme: ${themeMode} (click to switch)`}
            aria-label={`Theme: ${themeMode}`}
            className="flex items-center gap-1 rounded-full px-2.5 py-2 text-xs font-medium text-slate-400 hover:bg-white/[0.08] hover:text-white transition cursor-pointer"
          >
            <ThemeIcon className="w-3.5 h-3.5" />
            <span className="hidden sm:inline capitalize">{themeMode}</span>
          </button>

          <button
            type="button"
            onClick={toggleAdvanced}
            title="Toggle Basic / Advanced"
            className={`flex items-center gap-1 rounded-full px-2.5 py-2 text-xs font-mono-code font-medium transition cursor-pointer ${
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
