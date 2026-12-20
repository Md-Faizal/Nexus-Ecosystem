import React, { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  ArrowLeft,
  Check,
  ChevronRight,
  Copy,
  Fingerprint,
  KeyRound,
  Laptop,
  Layers3,
  LogOut,
  RefreshCw,
  Shield,
  Smartphone,
  Trash2,
  UserRound,
  X
} from 'lucide-react';
import { monogramComplete } from '../assets';
import { ThemeProvider } from '../portfolio/context/ThemeContext';
import { nexusAuth } from '../sdk/nexus-auth';
import NexusAuthModal from '../shared/NexusAuthModal';
import NexusAuthLoader from '../shared/NexusAuthLoader';
import DynamicHalftoneBackground from '../shared/DynamicHalftoneBackground';
import ThemeModeToggle from '../shared/ThemeModeToggle';
import './account-center.css';

const SECTIONS = [
  { id: 'overview', label: 'Overview', icon: UserRound },
  { id: 'apps', label: 'Connected apps', icon: Layers3 },
  { id: 'devices', label: 'Devices', icon: Laptop },
  { id: 'security', label: 'Security & access', icon: KeyRound },
  { id: 'activity', label: 'Recent activity', icon: Activity }
];

const EMPTY_DATA = {
  grants: [],
  sessions: [],
  tokens: [],
  activity: [],
  errors: {}
};

function formatDate(value) {
  if (!value) return 'Not recorded';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short'
  }).format(date);
}

function readableEvent(value) {
  return String(value || 'Account event')
    .replaceAll('_', ' ')
    .replace(/\b\w/g, (letter) => letter.toUpperCase());
}

function parseScopes(value) {
  if (Array.isArray(value)) return value.join(', ');
  if (typeof value !== 'string') return 'Scopes not reported';
  try {
    const parsed = JSON.parse(value);
    return Array.isArray(parsed) ? parsed.join(', ') : value;
  } catch {
    return value;
  }
}

function requestJson(path, options) {
  return nexusAuth.request(path, options).then((response) => {
    if (!response.success) {
      throw new Error(response.error || 'The request could not be completed.');
    }
    return response;
  });
}

function AccountCenterContent() {
  const [user, setUser] = useState(null);
  const [data, setData] = useState(EMPTY_DATA);
  const [loading, setLoading] = useState(true);
  const [signedOut, setSignedOut] = useState(false);
  const [activeSection, setActiveSection] = useState('overview');
  const [notice, setNotice] = useState(null);
  const [busyAction, setBusyAction] = useState('');
  const [showTokenForm, setShowTokenForm] = useState(false);
  const [tokenName, setTokenName] = useState('');
  const [tokenExpiry, setTokenExpiry] = useState('');
  const [createdToken, setCreatedToken] = useState(null);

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
        ['activity', '/api/auth/activity', 'activity']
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
        setNotice({ type: 'error', text: error.message || 'Account data could not be loaded.' });
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadAccount();
  }, [loadAccount]);

  useEffect(() => {
    const syncSection = () => {
      const requested = window.location.hash.slice(1);
      if (SECTIONS.some((section) => section.id === requested)) {
        setActiveSection(requested);
      }
    };
    window.addEventListener('hashchange', syncSection);
    syncSection();
    return () => window.removeEventListener('hashchange', syncSection);
  }, []);

  useEffect(() => {
    if (!notice) return undefined;
    const timer = window.setTimeout(() => setNotice(null), 5000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const jumpToSection = (sectionId) => {
    setActiveSection(sectionId);
    window.history.replaceState(null, '', `/account#${sectionId}`);
    document.getElementById(sectionId)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  };

  const runAction = async (actionId, action, successText) => {
    setBusyAction(actionId);
    setNotice(null);
    try {
      await action();
      setNotice({ type: 'success', text: successText });
      await loadAccount();
    } catch (error) {
      setNotice({ type: 'error', text: error.message || 'The action could not be completed.' });
    } finally {
      setBusyAction('');
    }
  };

  const revokeGrant = (grant) => {
    if (!window.confirm(`Remove Nexus access for ${grant.app_name}?`)) return;
    runAction(
      `grant:${grant.app_id}`,
      () => requestJson(`/api/auth/grants/${encodeURIComponent(grant.app_id)}`, { method: 'DELETE' }),
      `Access for ${grant.app_name} was removed.`
    );
  };

  const revokeSession = (session) => {
    if (!window.confirm(`Sign out ${session.device_name || session.client_app}?`)) return;
    runAction(
      `session:${session.id}`,
      () => requestJson(`/api/auth/sessions/${encodeURIComponent(session.id)}`, { method: 'DELETE' }),
      'The selected device session was revoked.'
    );
  };

  const revokeToken = (token) => {
    if (!window.confirm(`Revoke the access token "${token.name}"? Apps using it will lose access.`)) return;
    runAction(
      `token:${token.id}`,
      () => requestJson(`/api/auth/tokens/${encodeURIComponent(token.id)}`, { method: 'DELETE' }),
      'The access token was revoked.'
    );
  };

  const createToken = async (event) => {
    event.preventDefault();
    const name = tokenName.trim();
    if (!name) {
      setNotice({ type: 'error', text: 'Enter a name to identify this token.' });
      return;
    }

    setBusyAction('create-token');
    setNotice(null);
    try {
      const response = await requestJson('/api/auth/tokens', {
        method: 'POST',
        body: JSON.stringify({
          name,
          ...(tokenExpiry ? { expires_in_days: Number(tokenExpiry) } : {})
        })
      });
      setCreatedToken(response);
      setTokenName('');
      setTokenExpiry('');
      setShowTokenForm(false);
      setNotice({ type: 'success', text: 'Token created. Copy it now; it will not be shown again.' });
      await loadAccount();
    } catch (error) {
      setNotice({ type: 'error', text: error.message || 'Token creation failed.' });
    } finally {
      setBusyAction('');
    }
  };

  const copyText = async (text, successText) => {
    try {
      await navigator.clipboard.writeText(text);
      setNotice({ type: 'success', text: successText });
    } catch {
      setNotice({ type: 'error', text: 'Clipboard access is unavailable in this browser.' });
    }
  };

  const signOut = async () => {
    setBusyAction('sign-out');
    try {
      await nexusAuth.logout();
      setUser(null);
      setSignedOut(true);
      setNotice({ type: 'success', text: 'You have signed out of your Nexus account.' });
    } finally {
      setBusyAction('');
    }
  };

  const accountUrl = new URL('/account', window.location.origin).toString();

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
    <main className="nexus-account">
      <DynamicHalftoneBackground />
      <div className="account-topbar-wrap">
        <header className="account-topbar floating-dock">
          <div className="account-brand-group">
            <a className="liquid-glass-circle account-back-btn" href="/" aria-label="Back to Nexus" title="Back to Nexus">
              <ArrowLeft size={16} />
            </a>
            <a className="account-brand" href="/" aria-label="Nexus home">
              <img src={monogramComplete} alt="" />
              <span>NEXUS <span>ACCOUNT</span></span>
            </a>
          </div>
          <div className="account-top-actions">
            <a className="account-dock-link liquid-glass-pill" href="https://docs.faizal.uk">Docs</a>
            <a className="account-dock-link liquid-glass-pill" href="/admin">Admin</a>
            <ThemeModeToggle />
            {user && (
              <button className="liquid-glass-circle account-signout-btn" type="button" onClick={signOut} disabled={busyAction === 'sign-out'} aria-label="Sign out" title="Sign out">
                <LogOut size={15} />
              </button>
            )}
          </div>
        </header>
      </div>

      <div className="account-layout">
        <aside className="account-sidebar">
          <div className="account-sidebar-label">YOUR ACCOUNT</div>
          <nav aria-label="Account sections">
            {SECTIONS.map(({ id, label, icon: Icon }) => (
              <a
                key={id}
                href={`/account#${id}`}
                className={`account-nav-link${activeSection === id ? ' is-active' : ''}`}
                onClick={(event) => {
                  event.preventDefault();
                  jumpToSection(id);
                }}
              >
                <Icon size={17} />
                <span>{label}</span>
                <ChevronRight className="account-nav-chevron" size={15} />
              </a>
            ))}
          </nav>
          {user && (
            <div className="account-sidebar-user">
              <div className="account-avatar">{user.full_name?.trim()?.[0]?.toUpperCase() || <UserRound size={18} />}</div>
              <div className="account-sidebar-user-text">
                <strong>{user.full_name}</strong>
                <span>{user.email}</span>
              </div>
            </div>
          )}
        </aside>

        <div className="account-main">
          <section className="account-welcome">
            <div className="account-eyebrow"><span /> ACCOUNT</div>
            <h1>Account</h1>
            <p>Profile, apps, devices, and access.</p>
            <div className="account-welcome-actions">
              <button type="button" className="account-secondary-button" onClick={() => copyText(accountUrl, 'Account link copied.')}>
                <Copy size={15} /> Copy account link
              </button>
            </div>
          </section>

          {notice && (
            <div className={`account-notice is-${notice.type}`} role="status">
              {notice.type === 'success' ? <Check size={16} /> : <Shield size={16} />}
              <span>{notice.text}</span>
              <button type="button" onClick={() => setNotice(null)} aria-label="Dismiss message"><X size={15} /></button>
            </div>
          )}

          {loading && !user ? (
            <div className="account-loading"><NexusAuthLoader mode="loading" /></div>
          ) : user ? (
            <>
              <section id="overview" className="account-section account-overview">
                <div className="account-section-heading">
                  <div><div className="account-section-kicker">ACCOUNT PROFILE</div><h2>Overview</h2></div>
                  <span className="account-status"><i /> {user.status || 'Status unavailable'}</span>
                </div>
                <div className="account-profile-card">
                  <div className="account-profile-avatar">
                    {user.avatar_url ? <img src={user.avatar_url} alt="" /> : user.full_name?.trim()?.[0]?.toUpperCase() || <UserRound size={28} />}
                  </div>
                  <div className="account-profile-info">
                    <h3>{user.full_name || 'Name not provided'}</h3>
                    <p>{user.email}</p>
                    <div className="account-profile-meta">
                      {user.username && <span>@{user.username}</span>}
                      {user.role && <span>{user.role}</span>}
                      <span>ID · {user.id}</span>
                    </div>
                  </div>
                  <button type="button" className="account-copy-id" onClick={() => copyText(accountUrl, 'Account link copied.')} aria-label="Copy account link">
                    <Copy size={16} />
                  </button>
                </div>
                <div className="account-stat-grid">
                  <SummaryCard icon={Layers3} label="Connected apps" value={data.grants.length} error={data.errors.grants} onClick={() => jumpToSection('apps')} />
                  <SummaryCard icon={Laptop} label="Devices" value={data.sessions.length} error={data.errors.sessions} onClick={() => jumpToSection('devices')} />
                  <SummaryCard icon={Activity} label="Activity records" value={data.activity.length} error={data.errors.activity} onClick={() => jumpToSection('activity')} />
                </div>
                <div className="account-link-row">
                  <div><span className="account-section-kicker">YOUR ACCOUNT URL</span><strong>{accountUrl}</strong></div>
                  <button type="button" className="account-secondary-button" onClick={() => copyText(accountUrl, 'Account link copied.')}><Copy size={15} /> Copy</button>
                </div>
              </section>

              <section id="apps" className="account-section">
                <SectionHeading kicker="CONNECTED SERVICES" title="Apps with account access" count={data.grants.length} />
                <SectionError message={data.errors.grants} onRetry={loadAccount} />
                {!data.errors.grants && data.grants.length === 0 ? (
                  <EmptyState title="No connected apps" description="Apps you authorize with Nexus will appear here with the access they were granted." />
                ) : (
                  <div className="account-list">
                    {data.grants.map((grant) => (
                      <article className="account-list-card" key={grant.id}>
                        <div className="account-item-icon"><Layers3 size={19} /></div>
                        <div className="account-item-copy">
                          <h3>{grant.app_name}</h3>
                          <p>{grant.description || grant.app_slug}</p>
                          <div className="account-item-meta">
                            <span>{grant.is_first_party ? 'Nexus service' : 'Third-party app'}</span>
                            <span>Last used {formatDate(grant.last_used_at)}</span>
                            <span>Access: {parseScopes(grant.granted_scopes)}</span>
                          </div>
                        </div>
                        <button type="button" className="account-danger-button" disabled={Boolean(busyAction)} onClick={() => revokeGrant(grant)}>
                          <Trash2 size={15} /><span>Revoke</span>
                        </button>
                      </article>
                    ))}
                  </div>
                )}
              </section>

              <section id="devices" className="account-section">
                <SectionHeading kicker="SIGNED-IN DEVICES" title="Devices and sessions" count={data.sessions.length} />
                <SectionError message={data.errors.sessions} onRetry={loadAccount} />
                {!data.errors.sessions && data.sessions.length === 0 ? (
                  <EmptyState title="No device sessions reported" description="Active Nexus sign-ins will appear here when the service records a device session." />
                ) : (
                  <div className="account-list">
                    {data.sessions.map((session) => {
                      const DeviceIcon = /mobile|android|iphone|ipad/i.test(`${session.device_type} ${session.device_name}`) ? Smartphone : Laptop;
                      return (
                        <article className="account-list-card" key={session.id}>
                          <div className="account-item-icon"><DeviceIcon size={19} /></div>
                          <div className="account-item-copy">
                            <h3>{session.device_name || session.client_app || 'Device'}</h3>
                            <p>{[session.device_type, session.client_app].filter(Boolean).join(' · ') || 'Device type not reported'}</p>
                            <div className="account-item-meta">
                              <span>{session.is_current ? 'This device' : `Last active ${formatDate(session.last_seen)}`}</span>
                              <span>Added {formatDate(session.created_at)}</span>
                              {session.ip_address && <span>{session.ip_address}</span>}
                            </div>
                          </div>
                          {session.is_current ? (
                            <span className="account-current-label"><Check size={14} /> Current</span>
                          ) : (
                            <button type="button" className="account-danger-button" disabled={Boolean(busyAction)} onClick={() => revokeSession(session)}>
                              <LogOut size={15} /><span>Sign out</span>
                            </button>
                          )}
                        </article>
                      );
                    })}
                  </div>
                )}
              </section>

              <section id="security" className="account-section">
                <SectionHeading kicker="ACCOUNT PROTECTION" title="Security and access" />
                <div className="account-security-grid">
                  <SecurityStatus label="Password" enabled={user.has_password} description={user.has_password ? 'A password is set for this account.' : 'This account uses passwordless or social sign-in.'} />
                  <SecurityStatus label="Security PIN" enabled={user.has_pin} description={user.has_pin ? 'A central Nexus PIN is configured.' : 'No Nexus PIN is configured.'} />
                  <SecurityStatus label="Recovery question" enabled={user.has_security_question} description={user.has_security_question ? 'A recovery question is configured.' : 'Add a recovery option in a supported Nexus client.'} />
                </div>
                <div className="account-token-heading">
                  <div><h3>Personal access tokens</h3><p>Tokens let apps and tools access Nexus APIs on your behalf.</p></div>
                  <button type="button" className="account-primary-button" onClick={() => setShowTokenForm((visible) => !visible)}>
                    {showTokenForm ? 'Cancel' : 'Create token'}
                  </button>
                </div>
                {showTokenForm && (
                  <form className="account-token-form" onSubmit={createToken}>
                    <label>Token name<input value={tokenName} onChange={(event) => setTokenName(event.target.value)} maxLength={80} required placeholder="A name you will recognize" /></label>
                    <label>Expiration
                      <select value={tokenExpiry} onChange={(event) => setTokenExpiry(event.target.value)}>
                        <option value="">No expiration</option>
                        <option value="30">30 days</option>
                        <option value="90">90 days</option>
                        <option value="365">1 year</option>
                      </select>
                    </label>
                    <p className="account-token-warning"><Shield size={15} /> The token receives the API defaults and is shown only once. Store it securely.</p>
                    <button className="account-primary-button" type="submit" disabled={busyAction === 'create-token'}>
                      {busyAction === 'create-token' ? 'Creating…' : 'Create access token'}
                    </button>
                  </form>
                )}
                {createdToken?.token && (
                  <div className="account-created-token">
                    <div><strong>Copy your new token now</strong><span>It will not be shown again after you leave this page.</span></div>
                    <code>{createdToken.token}</code>
                    <button type="button" className="account-secondary-button" onClick={() => copyText(createdToken.token, 'Access token copied.')}><Copy size={15} /> Copy token</button>
                    <button type="button" className="account-icon-button" onClick={() => setCreatedToken(null)} aria-label="Dismiss token"><X size={16} /></button>
                  </div>
                )}
                <SectionError message={data.errors.tokens} onRetry={loadAccount} />
                {!data.errors.tokens && data.tokens.length === 0 ? (
                  <EmptyState title="No personal access tokens" description="Create a token only when an API client or tool needs account access." />
                ) : (
                  <div className="account-list">
                    {data.tokens.map((token) => (
                      <article className="account-list-card" key={token.id}>
                        <div className="account-item-icon"><KeyRound size={18} /></div>
                        <div className="account-item-copy">
                          <h3>{token.name}</h3>
                          <p><code>{token.prefix}••••••</code> · {parseScopes(token.scopes)}</p>
                          <div className="account-item-meta">
                            <span>Created {formatDate(token.created_at)}</span>
                            <span>{token.last_used_at ? `Last used ${formatDate(token.last_used_at)}` : 'Not used yet'}</span>
                            {token.expires_at && <span>Expires {formatDate(token.expires_at)}</span>}
                          </div>
                        </div>
                        <button type="button" className="account-danger-button" disabled={Boolean(busyAction)} onClick={() => revokeToken(token)}>
                          <Trash2 size={15} /><span>Revoke</span>
                        </button>
                      </article>
                    ))}
                  </div>
                )}
              </section>

              <section id="activity" className="account-section">
                <SectionHeading kicker="SECURITY HISTORY" title="Recent account activity" count={data.activity.length} />
                <SectionError message={data.errors.activity} onRetry={loadAccount} />
                {!data.errors.activity && data.activity.length === 0 ? (
                  <EmptyState title="No activity recorded yet" description="New sign-ins and account access changes will appear here as Nexus records them." />
                ) : (
                  <div className="account-activity-list">
                    {data.activity.map((item) => (
                      <article className="account-activity-item" key={item.id}>
                        <span className={`account-activity-dot is-${item.status === 'success' ? 'success' : 'warning'}`} />
                        <div><h3>{readableEvent(item.event)}</h3><p>{item.details || 'Nexus account event'}</p></div>
                        <time dateTime={item.timestamp}>{formatDate(item.timestamp)}</time>
                      </article>
                    ))}
                  </div>
                )}
              </section>

              <footer className="account-footer">
                <span>Nexus Identity · Account controls</span>
                <button type="button" onClick={loadAccount} disabled={loading}><RefreshCw size={14} className={loading ? 'account-spin' : ''} /> Refresh data</button>
              </footer>
            </>
          ) : (
            <div className="account-loading">Account profile unavailable.</div>
          )}
        </div>
      </div>

    </main>
  );
}

function SummaryCard({ icon: Icon, label, value, error, onClick }) {
  return (
    <button type="button" className="account-summary-card" onClick={onClick}>
      <span className="account-summary-icon"><Icon size={17} /></span>
      <span className="account-summary-value">{error ? '—' : value}</span>
      <span className="account-summary-label">{label}</span>
      <ChevronRight size={15} />
    </button>
  );
}

function SectionHeading({ kicker, title, count }) {
  return (
    <div className="account-section-heading">
      <div><div className="account-section-kicker">{kicker}</div><h2>{title}</h2></div>
      {count !== undefined && <span className="account-count">{count}</span>}
    </div>
  );
}

function EmptyState({ title, description }) {
  return (
    <div className="account-empty-state">
      <div className="account-empty-icon"><Layers3 size={19} /></div>
      <div><h3>{title}</h3><p>{description}</p></div>
    </div>
  );
}

function SectionError({ message, onRetry }) {
  if (!message) return null;
  return (
    <div className="account-section-error" role="alert">
      <span>{message}</span>
      <button type="button" onClick={onRetry}>Retry</button>
    </div>
  );
}

function SecurityStatus({ label, enabled, description }) {
  return (
    <div className="account-security-card">
      <div className={`account-security-icon${enabled ? ' is-enabled' : ''}`}><Fingerprint size={19} /></div>
      <div><h3>{label}</h3><p>{description}</p></div>
      <span className={`account-security-badge${enabled ? ' is-enabled' : ''}`}>{enabled ? 'Enabled' : 'Not set'}</span>
    </div>
  );
}

export default function AccountCenter() {
  return (
    <ThemeProvider>
      <AccountCenterContent />
    </ThemeProvider>
  );
}
