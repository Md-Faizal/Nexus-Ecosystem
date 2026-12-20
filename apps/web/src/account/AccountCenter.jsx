import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  ArrowLeft,
  BookOpen,
  Check,
  ChevronDown,
  KeyRound,
  Laptop,
  Layers3,
  LogOut,
  RefreshCw,
  Search,
  Server,
  Shield,
  UserRound,
  X,
} from 'lucide-react';
import { monogramComplete } from '../assets';
import { nexusAuth } from '../sdk/nexus-auth';
import NexusAuthModal from '../shared/NexusAuthModal';
import NexusAuthLoader from '../shared/NexusAuthLoader';
import DynamicHalftoneBackground from '../shared/DynamicHalftoneBackground';
import ThemeModeToggle from '../shared/ThemeModeToggle';
import AnimatedSegmentedSlider from '../shared/AnimatedSegmentedSlider';
import { OverviewTab } from './tabs/OverviewTab';
import { AppsTab } from './tabs/AppsTab';
import { DevicesTab } from './tabs/DevicesTab';
import { SecurityTab } from './tabs/SecurityTab';
import { ActivityTab } from './tabs/ActivityTab';
import { readableEvent } from './accountHelpers';
import '../shared/tokens.css';
import './account-center.css';

const TABS = [
  { id: 'overview', label: 'Overview', icon: UserRound },
  { id: 'apps', label: 'Apps', icon: Layers3 },
  { id: 'devices', label: 'Devices', icon: Laptop },
  { id: 'security', label: 'Security', icon: KeyRound },
  { id: 'activity', label: 'Activity', icon: Activity },
];

const EMPTY_DATA = {
  grants: [],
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
  const [user, setUser] = useState(null);
  const [data, setData] = useState(EMPTY_DATA);
  const [loading, setLoading] = useState(true);
  const [signedOut, setSignedOut] = useState(false);
  const [tab, setTab] = useState(getInitialTab);
  const [notice, setNotice] = useState(null);
  const [busyAction, setBusyAction] = useState('');

  // Search state
  const [query, setQuery] = useState('');
  const [searchOpen, setSearchOpen] = useState(false);
  const searchRef = useRef(null);
  const searchInputRef = useRef(null);
  const preSearchTabRef = useRef(null);

  // Profile dropdown state
  const [profileOpen, setProfileOpen] = useState(false);
  const profileRef = useRef(null);

  const notify = useCallback((type, text) => {
    setNotice({ type, text });
  }, []);

  const loadAccount = useCallback(async () => {
    setLoading(true);
    setSignedOut(false);
    try {
      const meRes = await fetch('/api/auth/me', {
        credentials: 'include',
        headers: nexusAuth.getAccessToken()
          ? { Authorization: `Bearer ${nexusAuth.getAccessToken()}` }
          : undefined,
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
        ['sessions', '/api/auth/sessions', 'sessions'],
        ['tokens', '/api/auth/tokens', 'tokens'],
        ['activity', '/api/auth/activity', 'activity'],
      ];
      const results = await Promise.allSettled(
        endpoints.map(([, path]) => requestJson(path))
      );
      const nextData = { ...EMPTY_DATA, errors: {} };

      results.forEach((result, index) => {
        const [key, , listKey] = endpoints[index];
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
    const syncHash = () => {
      const next = getInitialTab();
      setTab(next);
    };
    window.addEventListener('hashchange', syncHash);
    return () => window.removeEventListener('hashchange', syncHash);
  }, []);

  useEffect(() => {
    if (!notice) return undefined;
    const timer = window.setTimeout(() => setNotice(null), 4500);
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
        if (query) {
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
  }, [query, restorePreSearchTab]);

  // Search index across all Account data
  const searchResults = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const items = [];

    for (const grant of data.grants) {
      const hay = `${grant.app_name || ''} ${grant.app_slug || ''} ${grant.description || ''}`.toLowerCase();
      if (hay.includes(q)) {
        items.push({
          id: `grant-${grant.id}`,
          tab: 'apps',
          group: 'App',
          title: grant.app_name,
          sub: grant.description || grant.app_slug,
          icon: Layers3,
        });
      }
    }
    for (const session of data.sessions) {
      const hay = `${session.device_name || ''} ${session.client_app || ''} ${session.ip_address || ''}`.toLowerCase();
      if (hay.includes(q)) {
        items.push({
          id: `session-${session.id}`,
          tab: 'devices',
          group: 'Device',
          title: session.device_name || session.client_app || 'Device',
          sub: session.ip_address || session.device_type || 'Session',
          icon: Laptop,
        });
      }
    }
    for (const token of data.tokens) {
      const hay = `${token.name || ''} ${token.prefix || ''}`.toLowerCase();
      if (hay.includes(q)) {
        items.push({
          id: `token-${token.id}`,
          tab: 'security',
          group: 'Token',
          title: token.name,
          sub: `${token.prefix}••••••`,
          icon: KeyRound,
        });
      }
    }
    for (const sec of ['Password', 'Security PIN', 'Recovery question', 'Tokens']) {
      if (sec.toLowerCase().includes(q)) {
        items.push({
          id: `sec-${sec}`,
          tab: 'security',
          group: 'Security',
          title: sec,
          sub: 'Open Security settings',
          icon: Shield,
        });
      }
    }
    for (const ev of data.activity) {
      const title = readableEvent(ev.event);
      const hay = `${title} ${ev.details || ''}`.toLowerCase();
      if (hay.includes(q)) {
        items.push({
          id: `act-${ev.id}`,
          tab: 'activity',
          group: 'Activity',
          title,
          sub: ev.details || 'Account event',
          icon: Activity,
        });
      }
    }
    return items.slice(0, 12);
  }, [query, data]);

  const handleQueryChange = (val) => {
    if (!preSearchTabRef.current && val.trim().length > 0) {
      preSearchTabRef.current = tab;
    }
    setQuery(val);
    setSearchOpen(val.trim().length > 0);
    if (val.trim().length === 0) {
      restorePreSearchTab();
    }
  };

  const selectSearchResult = (item) => {
    preSearchTabRef.current = null;
    setSearchOpen(false);
    setQuery('');
    navigateTab(item.tab);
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
      notify('error', 'Clipboard access is unavailable in this browser.');
    }
  };

  const signOut = async () => {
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

  const accountUrl = new URL('/account', window.location.origin).toString();
  const initials =
    user?.full_name
      ?.trim()
      ?.split(/\s+/)
      .slice(0, 2)
      .map((s) => s[0]?.toUpperCase())
      .join('') || 'N';

  if (signedOut) {
    return (
      <NexusAuthModal
        isOpen
        fullPage
        productName="Nexus Account"
        onClose={() => window.location.assign('/')}
        onSuccess={loadAccount}
      />
    );
  }

  return (
    <main className="nexus-account-shell min-h-screen relative">
      <DynamicHalftoneBackground />

      {/* ─── FLOATING TOP LIQUID-GLASS DOCK ─── */}
      <div className="sticky top-3 z-40 px-3 sm:px-6 pt-3">
        <header className="floating-dock max-w-3xl mx-auto h-14 px-2.5 sm:px-3 rounded-full flex items-center gap-2 sm:gap-3">
          {/* Back button + FZ monogram */}
          <div className="flex items-center gap-2 shrink-0">
            <a
              href="/"
              aria-label="Back to Nexus"
              title="Back to Nexus"
              className="liquid-glass-circle w-9 h-9 text-slate-600 dark:text-slate-300 hover:text-slate-900 dark:hover:text-white"
            >
              <ArrowLeft className="w-4 h-4" />
            </a>
            <a
              href="/account#overview"
              onClick={(e) => {
                e.preventDefault();
                navigateTab('overview');
              }}
              className="hidden sm:inline-flex items-center px-1"
              title="Nexus Account"
            >
              <img src={monogramComplete} alt="FZ" className="h-5 w-auto block" />
            </a>
          </div>

          {/* Search bar */}
          <div ref={searchRef} className="relative flex-1 min-w-0">
            <div className="liquid-glass-pill h-9 px-3 rounded-full flex items-center gap-2">
              <Search className="w-3.5 h-3.5 text-slate-400 shrink-0" />
              <input
                ref={searchInputRef}
                type="text"
                value={query}
                onFocus={() => query.trim() && setSearchOpen(true)}
                onChange={(e) => handleQueryChange(e.target.value)}
                placeholder="Search apps, devices, tokens…"
                className="w-full min-w-0 bg-transparent text-xs text-slate-900 dark:text-white placeholder:text-slate-400 outline-none"
              />
              {query ? (
                <button
                  type="button"
                  onClick={() => handleQueryChange('')}
                  aria-label="Clear search"
                  className="text-slate-400 hover:text-slate-900 dark:hover:text-white cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              ) : (
                <kbd className="hidden md:inline-flex items-center px-1.5 py-0.5 rounded-md text-[10px] font-mono text-slate-400 bg-slate-900/[0.05] dark:bg-white/[0.06]">
                  Ctrl K
                </kbd>
              )}
            </div>

            {searchOpen && query.trim().length > 0 && (
              <div className="liquid-glass-panel no-scrollbar absolute left-0 right-0 top-12 max-h-72 overflow-y-auto p-1.5 z-50">
                {searchResults.length === 0 ? (
                  <div className="px-3 py-4 text-center text-xs text-slate-500 dark:text-slate-400">
                    No results for &ldquo;{query.trim()}&rdquo;
                  </div>
                ) : (
                  searchResults.map((item) => {
                    const Icon = item.icon;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => selectSearchResult(item)}
                        className="w-full flex items-center gap-3 px-3 py-2 rounded-2xl text-left hover:bg-slate-900/[0.05] dark:hover:bg-white/[0.06] transition-colors cursor-pointer"
                      >
                        <Icon className="w-4 h-4 text-[#3f7d00] dark:text-[#89ff00] shrink-0" />
                        <div className="min-w-0 flex-1">
                          <div className="text-xs font-medium text-slate-900 dark:text-white truncate">
                            {item.title}
                          </div>
                          <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate">
                            {item.sub}
                          </div>
                        </div>
                        <span className="text-[10px] font-mono uppercase text-slate-400 shrink-0">
                          {item.group}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>
            )}
          </div>

          {/* Profile capsule */}
          <div ref={profileRef} className="relative shrink-0">
            <button
              type="button"
              onClick={() => setProfileOpen((v) => !v)}
              className="liquid-glass-pill h-9 pl-1.5 pr-2.5 rounded-full flex items-center gap-1.5 cursor-pointer"
            >
              <span className="w-6 h-6 rounded-full bg-[#89ff00]/20 text-[#3f7d00] dark:text-[#89ff00] text-[11px] font-bold flex items-center justify-center overflow-hidden">
                {user?.avatar_url ? (
                  <img src={user.avatar_url} alt="" className="w-full h-full object-cover" />
                ) : (
                  initials
                )}
              </span>
              <ChevronDown className="w-3.5 h-3.5 text-slate-500 dark:text-slate-400" />
            </button>

            {profileOpen && (
              <div className="liquid-glass-panel absolute right-0 top-12 w-64 p-2 z-50 space-y-1">
                <div className="px-3 py-2.5 border-b border-slate-900/[0.06] dark:border-white/[0.06]">
                  <div className="text-xs font-semibold text-slate-900 dark:text-white truncate">
                    {user?.full_name || 'Account'}
                  </div>
                  <div className="text-[11px] text-slate-500 dark:text-slate-400 truncate">
                    {user?.email || 'Loading account…'}
                  </div>
                </div>

                <a
                  href="https://docs.faizal.uk"
                  className="flex items-center gap-2.5 px-3 py-2 rounded-xl text-xs text-slate-700 dark:text-slate-200 hover:bg-slate-900/[0.05] dark:hover:bg-white/[0.06] transition-colors"
                >
                  <BookOpen className="w-3.5 h-3.5 text-slate-400" />
                  Docs
                </a>
                <a
                  href="/admin"
                  className="flex items-center gap-2.5 px-3 py-2 rounded-xl text-xs text-slate-700 dark:text-slate-200 hover:bg-slate-900/[0.05] dark:hover:bg-white/[0.06] transition-colors"
                >
                  <Server className="w-3.5 h-3.5 text-slate-400" />
                  Admin console
                </a>
                <button
                  type="button"
                  onClick={() => {
                    setProfileOpen(false);
                    loadAccount();
                  }}
                  disabled={loading}
                  className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl text-xs text-slate-700 dark:text-slate-200 hover:bg-slate-900/[0.05] dark:hover:bg-white/[0.06] transition-colors cursor-pointer disabled:opacity-50"
                >
                  <RefreshCw className={`w-3.5 h-3.5 text-slate-400 ${loading ? 'animate-spin' : ''}`} />
                  Refresh data
                </button>
                {user && (
                  <button
                    type="button"
                    onClick={signOut}
                    disabled={busyAction === 'sign-out'}
                    className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl text-xs text-rose-600 dark:text-rose-300 hover:bg-rose-500/10 transition-colors cursor-pointer disabled:opacity-50"
                  >
                    <LogOut className="w-3.5 h-3.5" />
                    Sign out
                  </button>
                )}
              </div>
            )}
          </div>
        </header>
      </div>

      {/* ─── FLOATING NOTICE TOAST ─── */}
      {notice && (
        <div className="fixed top-20 left-1/2 -translate-x-1/2 z-50 px-4 max-w-[92vw]">
          <div
            role="status"
            className={`liquid-glass-panel inline-flex items-center gap-2.5 px-4 py-2.5 text-xs font-medium ${
              notice.type === 'success'
                ? 'text-emerald-700 dark:text-[#89ff00]'
                : 'text-rose-600 dark:text-rose-300'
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
              className="opacity-60 hover:opacity-100 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* ─── MAIN CONTENT ─── */}
      <div className="relative z-10 max-w-3xl mx-auto px-3 sm:px-6 pt-5 pb-28 page-in">
        {loading && !user ? (
          <div className="min-h-[50vh] flex items-center justify-center">
            <NexusAuthLoader mode="loading" />
          </div>
        ) : user ? (
          <>
            {tab === 'overview' && (
              <OverviewTab
                user={user}
                data={data}
                accountUrl={accountUrl}
                onCopy={copyText}
                onNavigate={navigateTab}
              />
            )}
            {tab === 'apps' && (
              <AppsTab
                grants={data.grants}
                error={data.errors.grants}
                busyAction={busyAction}
                onRetry={loadAccount}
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
                busyAction={busyAction}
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
                onRetry={loadAccount}
              />
            )}
          </>
        ) : (
          <div className="squircle-surface p-8 text-center text-sm text-slate-500 dark:text-slate-400">
            Account profile unavailable.
          </div>
        )}
      </div>

      {/* ─── FLOATING BOTTOM LIQUID-GLASS DOCK ─── */}
      <div className="fixed bottom-4 inset-x-0 z-40 px-3 flex justify-center pointer-events-none">
        <nav
          aria-label="Account sections"
          className="floating-dock pointer-events-auto rounded-full p-1.5 flex items-center gap-1.5 max-w-full overflow-x-auto no-scrollbar"
        >
          <AnimatedSegmentedSlider options={TABS} value={tab} onChange={navigateTab} />
          <div className="w-px h-5 bg-slate-900/10 dark:bg-white/10 shrink-0" />
          <ThemeModeToggle />
        </nav>
      </div>
    </main>
  );
}
