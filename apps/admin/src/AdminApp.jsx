import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  HardDrive,
  Lock,
  LogOut,
  Mail,
  Monitor,
  Moon,
  Package,
  RefreshCw,
  Search,
  Server,
  Settings,
  ShieldAlert,
  SlidersHorizontal,
  Sun,
  UserRound,
  X,
} from 'lucide-react';
import { AnimatedSegmentedSlider, DynamicHalftoneBackground, fzMonogram } from '@nexus/ui';
import { nexusAuth } from '@nexus/auth';
import { OverviewPage } from './pages/OverviewPage';
import { ClusterPage } from './pages/ClusterPage';
import { StorePage } from './pages/StorePage';
import { ServicesPage } from './pages/ServicesPage';
import { MailPage } from './pages/MailPage';
import { SecurityPage } from './pages/SecurityPage';
import { SettingsPage } from './pages/SettingsPage';
import ReportPreviewModal from './components/ReportPreviewModal';
import './admin.css';

const TABS = [
  { id: 'overview', label: 'Overview', icon: Activity },
  { id: 'cluster', label: 'Cluster', icon: Server },
  { id: 'store', label: 'Store', icon: Package },
  { id: 'services', label: 'Services', icon: HardDrive },
  { id: 'mail', label: 'Mail', icon: Mail },
  { id: 'security', label: 'Security', icon: ShieldAlert },
  { id: 'settings', label: 'Settings', icon: Settings },
];

function getInitialTab() {
  const hash = window.location.hash.slice(1);
  return TABS.some((t) => t.id === hash) ? hash : 'overview';
}

export default function AdminApp({ user, onLogout }) {
  const [tab, setTab] = useState(getInitialTab);
  const [refreshing, setRefreshing] = useState(false);
  const [busyAction, setBusyAction] = useState('');
  const [notice, setNotice] = useState(null);
  const [dashExiting, setDashExiting] = useState(false);

  const handleAnimatedLogout = () => {
    setProfileOpen(false);
    setDashExiting(true);
    window.setTimeout(() => onLogout(), 360);
  };

  // Live API state (zero hardcoded node names, IPs, ports, or services)
  const [quorum, setQuorum] = useState(null);
  const [fleetNodes, setFleetNodes] = useState([]);
  const [services, setServices] = useState([]);
  const [storeApps, setStoreApps] = useState([]);
  const [ociStatus, setOciStatus] = useState(null);
  const [mailStatus, setMailStatus] = useState(null);
  const [messages, setMessages] = useState([]);
  const [projects, setProjects] = useState([]);
  const [accessLogs, setAccessLogs] = useState([]);
  const [bannedIps, setBannedIps] = useState([]);
  const [analytics, setAnalytics] = useState({ totalViews: 0, uniqueVisitors: 0, recentVisitors: [] });
  const [reportErrors, setReportErrors] = useState({
    total_error_count: 0,
    ssh_auth_failures: 0,
    systemd: [],
    nginx: [],
  });

  // Health report preview modal
  const [reportModalOpen, setReportModalOpen] = useState(false);
  const [reportHtml, setReportHtml] = useState('');
  const [loadingPreview, setLoadingPreview] = useState(false);

  // Basic / Advanced toggle (matches Docs & Account)
  const [advanced, setAdvanced] = useState(() => {
    try {
      return localStorage.getItem('nexus_admin_advanced') === 'true';
    } catch {
      return false;
    }
  });

  // Theme mode (matches Docs & Account)
  const [themeMode, setThemeMode] = useState(() => {
    try {
      const saved =
        localStorage.getItem('nexus_admin_theme') ||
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
      localStorage.setItem('nexus_admin_theme', themeMode);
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
      localStorage.setItem('nexus_admin_advanced', String(next));
    } catch {
      // ignore
    }
  };

  const ThemeIcon = themeMode === 'light' ? Sun : themeMode === 'dark' ? Moon : Monitor;

  // Search state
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
    const timer = window.setTimeout(() => setNotice(null), 4000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const navigateTab = useCallback((nextTab) => {
    setTab(nextTab);
    window.history.replaceState(null, '', `#${nextTab}`);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  }, []);

  const restorePreSearchTab = useCallback(() => {
    if (preSearchTabRef.current) {
      setTab(preSearchTabRef.current);
      window.history.replaceState(null, '', `#${preSearchTabRef.current}`);
      preSearchTabRef.current = null;
    }
  }, []);

  useEffect(() => {
    const onOutside = (e) => {
      if (profileRef.current && !profileRef.current.contains(e.target)) setProfileOpen(false);
      if (searchRef.current && !searchRef.current.contains(e.target)) setSearchOpen(false);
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

  const fetchAll = useCallback(async () => {
    setRefreshing(true);
    try {
      const results = await Promise.allSettled([
        nexusAuth.request('/api/quorum/status'),
        nexusAuth.request('/api/fleet/nodes'),
        nexusAuth.request('/api/services'),
        nexusAuth.request('/api/store/apps'),
        nexusAuth.request('/api/oci-allocator/status'),
        nexusAuth.request('/api/fleet/mail-relay/status'),
        nexusAuth.request('/api/messages'),
        fetch('/api/projects').then((r) => r.json()),
        nexusAuth.request('/api/access-logs'),
        nexusAuth.request('/api/banned-ips'),
        nexusAuth.request('/api/system-stats'),
        nexusAuth.request('/api/health-report/errors'),
      ]);

      const val = (i) => (results[i].status === 'fulfilled' ? results[i].value : null);

      if (val(0)) setQuorum(val(0));
      if (val(1)) setFleetNodes(val(1).nodes || (Array.isArray(val(1)) ? val(1) : []));
      if (val(2)?.services) setServices(val(2).services);
      if (val(3)) setStoreApps(val(3).apps || (Array.isArray(val(3)) ? val(3) : []));
      if (val(4)) setOciStatus(val(4));
      setMailStatus(val(5));
      if (Array.isArray(val(6))) setMessages(val(6));
      if (Array.isArray(val(7))) setProjects(val(7));
      if (Array.isArray(val(8))) setAccessLogs(val(8));
      if (Array.isArray(val(9))) setBannedIps(val(9));
      if (val(10)?.stats?.analytics) setAnalytics(val(10).stats.analytics);
      if (val(11)) setReportErrors(val(11));
    } finally {
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    fetchAll();
    const timer = window.setInterval(fetchAll, 15000);
    return () => window.clearInterval(timer);
  }, [fetchAll]);

  const runAction = async (id, fn, okMsg) => {
    setBusyAction(id);
    try {
      const result = await fn();
      notify('success', typeof okMsg === 'function' ? okMsg(result) : okMsg);
      await fetchAll();
      return true;
    } catch (err) {
      notify('error', err?.message || 'Action failed.');
      return false;
    } finally {
      setBusyAction('');
    }
  };

  const openReportPreview = async () => {
    setReportModalOpen(true);
    setLoadingPreview(true);
    try {
      const res = await fetch('/api/health-report/preview', { credentials: 'include' });
      setReportHtml(res.ok ? await res.text() : '<p style="padding:24px;color:#fb7185">Failed to load preview.</p>');
    } catch (err) {
      setReportHtml(`<p style="padding:24px;color:#fb7185">${err.message}</p>`);
    } finally {
      setLoadingPreview(false);
    }
  };

  const q = query.trim().toLowerCase();
  const searchResults = useMemo(() => {
    const hits = [];
    const match = (s) => Boolean(s && String(s).toLowerCase().includes(q));

    TABS.forEach((t) => {
      if (!q || match(t.label)) {
        hits.push({ id: `tab-${t.id}`, group: 'Pages', title: t.label, meta: 'Switch view', onSelect: () => navigateTab(t.id) });
      }
    });
    services.forEach((s) => {
      if (q && (match(s.name) || match(s.id) || match(s.node))) {
        hits.push({ id: `svc-${s.id}`, group: 'Services', title: s.name || s.id, meta: s.status || 'service', onSelect: () => navigateTab('services') });
      }
    });
    (quorum?.candidates || quorum?.nodes || fleetNodes || []).forEach((n, i) => {
      const name = n.name || n.node_id || `node-${i + 1}`;
      if (q && (match(name) || match(n.role))) {
        hits.push({ id: `node-${name}`, group: 'Nodes', title: name, meta: n.status || 'node', onSelect: () => navigateTab('cluster') });
      }
    });
    bannedIps.forEach((b) => {
      if (q && (match(b.ip) || match(b.reason))) {
        hits.push({ id: `ban-${b.ip}`, group: 'Firewall', title: b.ip, meta: b.reason || 'Banned', onSelect: () => navigateTab('security') });
      }
    });
    messages.forEach((m) => {
      if (q && (match(m.subject) || match(m.name) || match(m.email))) {
        hits.push({ id: `msg-${m.id}`, group: 'Inbox', title: m.subject || m.name, meta: m.email || 'Message', onSelect: () => navigateTab('settings') });
      }
    });
    return hits.slice(0, 12);
  }, [q, services, quorum, fleetNodes, bannedIps, messages, navigateTab]);

  const runSearchHit = (hit) => {
    preSearchTabRef.current = null;
    setSearchOpen(false);
    setQuery('');
    hit.onSelect();
  };

  const initials = (user?.full_name || user?.email || 'AD')
    .split(/\s+/)
    .map((p) => p[0])
    .join('')
    .slice(0, 2)
    .toUpperCase();

  return (
    <div className="nexus-admin-root relative min-h-screen flex flex-col pt-20 pb-28">
      <DynamicHalftoneBackground />

      {/* Floating Glass Header Dock (exact match to Docs & Account) */}
      <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
        <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
          <button
            type="button"
            onClick={() => navigateTab('overview')}
            className="flex items-center gap-2.5 min-w-0 pl-1 cursor-pointer"
          >
            <img
              src={fzMonogram}
              alt="FZ"
              className="h-6 w-auto shrink-0 drop-shadow-[0_0_12px_rgba(137,255,0,0.28)]"
            />
            <span className="hidden sm:flex items-center gap-2 min-w-0">
              <span className="text-sm font-semibold text-white truncate">Admin</span>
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
              placeholder="Search nodes, services, IPs, messages... (Ctrl+K)"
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
                          idx === searchIdx ? 'bg-[#89ff00]/14 text-white' : 'hover:bg-white/[0.05] text-slate-200'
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
              <span className="h-6 w-6 rounded-full bg-[#89ff00]/15 border border-[#89ff00]/35 flex items-center justify-center text-[10px] font-mono-code font-bold text-[#89ff00] overflow-hidden shrink-0">
                {user?.avatar_url ? (
                  <img src={user.avatar_url} alt="" className="w-full h-full object-cover" />
                ) : (
                  initials
                )}
              </span>
              <span className="hidden sm:inline text-xs font-medium text-slate-200 max-w-[110px] truncate">
                {user?.full_name || 'Admin'}
              </span>
              <ChevronDown className="w-3 h-3 text-slate-400" />
            </button>

            {profileOpen && (
              <div className="absolute right-0 mt-2.5 w-64 liquid-glass-panel p-2 z-50 content-in">
                <div className="px-3 py-2 border-b border-white/[0.08]">
                  <div className="text-xs font-semibold text-white truncate">{user?.full_name || 'Admin'}</div>
                  <div className="text-[11px] font-mono-code text-slate-400 truncate">{user?.email}</div>
                </div>
                <div className="py-1 space-y-0.5">
                  <a
                    href="https://auth.faizal.uk/account"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
                  >
                    <span className="inline-flex items-center gap-2">
                      <UserRound className="w-3.5 h-3.5 text-[#89ff00]" />
                      Account Center
                    </span>
                    <ExternalLink className="w-3 h-3 text-slate-500" />
                  </a>
                  <a
                    href="https://docs.faizal.uk/"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06]"
                  >
                    <span className="inline-flex items-center gap-2">
                      <BookOpen className="w-3.5 h-3.5 text-slate-400" />
                      Docs Hub
                    </span>
                    <ExternalLink className="w-3 h-3 text-slate-500" />
                  </a>
                  <button
                    type="button"
                    onClick={() => {
                      setProfileOpen(false);
                      fetchAll();
                    }}
                    className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-xs text-slate-200 hover:bg-white/[0.06] cursor-pointer"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 text-slate-400 ${refreshing ? 'animate-spin' : ''}`} />
                    Refresh all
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
                    onClick={handleAnimatedLogout}
                    className="w-full flex items-center gap-2 px-3 py-2 rounded-xl text-xs text-rose-300 hover:bg-rose-500/10 cursor-pointer"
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
            {notice.type === 'success' ? <Check className="w-3.5 h-3.5 shrink-0" /> : <ShieldAlert className="w-3.5 h-3.5 shrink-0" />}
            <span>{notice.text}</span>
            <button type="button" onClick={() => setNotice(null)} className="opacity-70 hover:opacity-100 cursor-pointer">
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* Main Content */}
      <main key={tab} className={`relative z-10 flex-1 max-w-5xl w-full mx-auto px-4 sm:px-6 py-6 space-y-5 ${dashExiting ? 'animate-dashboard-exit' : 'animate-dashboard-enter'}`}>
        {tab === 'overview' && (
          <OverviewPage
            quorum={quorum}
            fleetNodes={fleetNodes}
            services={services}
            messages={messages}
            reportErrors={reportErrors}
            advanced={advanced}
            onNavigate={navigateTab}
            onRefresh={fetchAll}
            onOpenReportPreview={openReportPreview}
            refreshing={refreshing}
          />
        )}
        {tab === 'cluster' && (
          <ClusterPage
            quorum={quorum}
            fleetNodes={fleetNodes}
            storeApps={storeApps}
            ociStatus={ociStatus}
            query={query}
            busyAction={busyAction}
            onRefresh={fetchAll}
            refreshing={refreshing}
            onNodeCommand={(nodeId, action, args = []) =>
              runAction(
                `node-${nodeId}-${action}`,
                async () => {
                  const result = await nexusAuth.request(
                    `/api/fleet/nodes/${encodeURIComponent(nodeId)}/command`,
                    {
                      method: 'POST',
                      body: JSON.stringify({ action, args }),
                    }
                  );
                  if (result?.success === false) {
                    throw new Error(result.stderr || `${action} failed on ${nodeId}.`);
                  }
                  return result;
                },
                (result) =>
                  result?.stdout?.trim()
                    ? `${action} completed on ${nodeId}: ${result.stdout.trim().slice(0, 120)}`
                    : `${action} completed on ${nodeId}.`
              )
            }
            onNodeFeatures={(nodeId, features, pollIntervalSecs) =>
              runAction(
                `node-${nodeId}-config`,
                () =>
                  nexusAuth.request(`/api/fleet/nodes/${encodeURIComponent(nodeId)}/features`, {
                    method: 'POST',
                    body: JSON.stringify({ features, poll_interval_secs: pollIntervalSecs }),
                  }),
                `Feature configuration sent to ${nodeId}.`
              )
            }
            onCreateNode={(node) =>
              runAction(
                'fleet-node-create',
                () =>
                  nexusAuth.request('/api/fleet/nodes', {
                    method: 'POST',
                    body: JSON.stringify(node),
                  }),
                `Node ${node.node_id} registered; it will become live after an authenticated agent connects.`
              )
            }
            onUpdateNode={(nodeId, node) =>
              runAction(
                `fleet-node-edit-${nodeId}`,
                () =>
                  nexusAuth.request(`/api/fleet/nodes/${encodeURIComponent(nodeId)}`, {
                    method: 'PUT',
                    body: JSON.stringify(node),
                  }),
                `Node ${nodeId} updated.`
              )
            }
            onForgetNode={(nodeId) =>
              runAction(
                `fleet-node-forget-${nodeId}`,
                () =>
                  nexusAuth.request(`/api/fleet/nodes/${encodeURIComponent(nodeId)}`, {
                    method: 'DELETE',
                  }),
                `Node ${nodeId} removed from the registry. A reconnecting agent will register again.`
              )
            }
            onStoreAction={(appId, action) =>
              runAction(
                `store-${appId}-${action}`,
                () =>
                  nexusAuth.request(`/api/store/apps/${encodeURIComponent(appId)}/${action === 'deploy' ? 'deploy' : 'action'}`, {
                    method: 'POST',
                    body: action === 'deploy' ? undefined : JSON.stringify({ action }),
                  }),
                `${action} sent for ${appId}.`
              )
            }
            onOciTrigger={() =>
              runAction(
                'oci-trigger',
                () => nexusAuth.request('/api/oci-allocator/trigger', { method: 'POST' }),
                'OCI capacity check triggered.'
              )
            }
            onOciTogglePause={(paused) =>
              runAction(
                'oci-control',
                () =>
                  nexusAuth.request('/api/oci-allocator/control', {
                    method: 'POST',
                    body: JSON.stringify({ paused }),
                  }),
                paused ? 'OCI allocator paused.' : 'OCI allocator resumed.'
              )
            }
            onOciSendDigest={() =>
              runAction(
                'oci-digest',
                () => nexusAuth.request('/api/oci-allocator/send-mail', { method: 'POST' }),
                'OCI status digest sent via Stalwart.'
              )
            }
            onPurgeDummy={() =>
              runAction(
                'purge-dummy',
                () => nexusAuth.request('/api/fleet/purge-dummy', { method: 'POST' }),
                'Dummy fleet records purged.'
              )
            }
          />
        )}
        {tab === 'store' && (
          <StorePage
            storeApps={storeApps}
            fleetNodes={fleetNodes}
            quorum={quorum}
            query={query}
            busyAction={busyAction}
            onRefresh={fetchAll}
            onNotify={notify}
          />
        )}
        {tab === 'services' && (
          <ServicesPage
            services={services}
            mailStatus={mailStatus}
            advanced={advanced}
            query={query}
            busyAction={busyAction}
            refreshing={refreshing}
            onRefresh={fetchAll}
            onServiceAction={(serviceId, action) =>
              runAction(
                `svc-${serviceId}-${action}`,
                () =>
                  nexusAuth.request(`/api/services/${encodeURIComponent(serviceId)}/action`, {
                    method: 'POST',
                    body: JSON.stringify({ action }),
                  }),
                `Sent ${action} to ${serviceId}.`
              )
            }
            onDrainMail={() =>
              runAction(
                'mail-drain',
                () => nexusAuth.request('/api/fleet/mail-relay/drain', { method: 'POST' }),
                'Mail spool drain triggered.'
              )
            }
          />
        )}
        {tab === 'mail' && (
          <MailPage
            onNotify={(type, text) => setNotice({ type, text })}
          />
        )}
        {tab === 'security' && (
          <SecurityPage
            bannedIps={bannedIps}
            accessLogs={accessLogs}
            reportErrors={reportErrors}
            query={query}
            busyAction={busyAction}
            onBanIp={(data) =>
              runAction(
                'ban-ip',
                () => nexusAuth.request('/api/ban-ip', { method: 'POST', body: JSON.stringify(data) }),
                `Banned ${data.ip}.`
              )
            }
            onUnbanIp={(ip) =>
              runAction(
                `unban-${ip}`,
                () => nexusAuth.request(`/api/ban-ip/${encodeURIComponent(ip)}`, { method: 'DELETE' }),
                `Unbanned ${ip}.`
              )
            }
            onOpenReportPreview={openReportPreview}
            onDispatchReport={() =>
              runAction(
                'send-report',
                () => nexusAuth.request('/api/health-report/send', { method: 'POST', body: JSON.stringify({}) }),
                'Health report dispatched.'
              )
            }
          />
        )}
        {tab === 'settings' && (
          <SettingsPage
            messages={messages}
            analytics={analytics}
            projects={projects}
            mailStatus={mailStatus}
            query={query}
            busyAction={busyAction}
            onDeleteMessage={(id) =>
              runAction(
                `del-msg-${id}`,
                () => nexusAuth.request(`/api/messages/${encodeURIComponent(id)}`, { method: 'DELETE' }),
                'Message deleted.'
              )
            }
            onAddProject={(data) =>
              runAction(
                'add-proj',
                () => nexusAuth.request('/api/projects', { method: 'POST', body: JSON.stringify(data) }),
                'Project added.'
              )
            }
            onDeleteProject={(id) =>
              runAction(
                `del-proj-${id}`,
                () => nexusAuth.request(`/api/projects/${encodeURIComponent(id)}`, { method: 'DELETE' }),
                'Project removed.'
              )
            }
            onSendTestEmail={(to) =>
              runAction(
                'test-email',
                () => nexusAuth.request('/api/test-email', { method: 'POST', body: JSON.stringify({ to }) }),
                `Probe sent to ${to}.`
              )
            }
            onSaveResendApiKey={(apiKey) =>
              runAction(
                'resend-api-key',
                () =>
                  nexusAuth.request('/api/resend-api-key', {
                    method: 'POST',
                    body: JSON.stringify({ api_key: apiKey }),
                  }),
                'Resend API key saved securely.'
              )
            }
            onLogout={handleAnimatedLogout}
          />
        )}
      </main>

      {/* Fixed Bottom Floating Glass Dock (exact match to Docs & Account) */}
      <div className="fixed bottom-5 left-1/2 z-50 -translate-x-1/2 px-3 max-w-full">
        <nav aria-label="Admin Navigation Dock" className="floating-dock flex items-center gap-1 rounded-full p-1.5">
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

      <ReportPreviewModal
        isOpen={reportModalOpen}
        onClose={() => setReportModalOpen(false)}
        html={reportHtml}
        loading={loadingPreview}
        onRefresh={openReportPreview}
        onSend={() =>
          runAction(
            'send-report-modal',
            () => nexusAuth.request('/api/health-report/send', { method: 'POST', body: JSON.stringify({}) }),
            'Health report dispatched.'
          )
        }
        sending={busyAction === 'send-report-modal'}
        recipient=""
      />
    </div>
  );
}
