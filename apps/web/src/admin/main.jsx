import React, { useEffect, useState } from 'react';
import ReactDOM from 'react-dom/client';
import Admin from './Admin';
import PasscodeModal from '../shared/PasscodeModal';
import './admin.css';

function getSafeNextUrl() {
  try {
    const raw = new URLSearchParams(window.location.search).get('next');
    if (!raw) return null;
    const trimmed = raw.trim();
    if (trimmed.startsWith('/') && !trimmed.startsWith('//')) return trimmed;
    const parsed = new URL(trimmed);
    if (
      parsed.protocol === 'https:' &&
      (parsed.hostname === 'faizal.uk' || parsed.hostname.endsWith('.faizal.uk'))
    ) {
      return parsed.toString();
    }
  } catch {
    return null;
  }
  return null;
}

function isSignedNexusToken(t) {
  return typeof t === 'string' && (t.startsWith('eyJ') || t.startsWith('nex_live_'));
}

async function syncSsoCookieAndRedirect(nextUrl, explicitToken) {
  const candidate = explicitToken || localStorage.getItem('nexus_auth_token');
  if (!isSignedNexusToken(candidate)) return false;
  try {
    const res = await fetch('/api/auth/sso-session', {
      method: 'POST',
      headers: { Authorization: `Bearer ${candidate}` },
      credentials: 'include',
    });
    if (res.ok) {
      window.location.replace(nextUrl);
      return true;
    }
    if (res.status === 401 || res.status === 403) {
      localStorage.removeItem('nexus_auth_token');
      localStorage.removeItem('nexus_auth_user');
      return false;
    }
  } catch {
    return false;
  }
  return false;
}

function getProductNameForNext(nextUrl) {
  if (!nextUrl) return 'Nexus Admin Console';
  try {
    const parsed = nextUrl.startsWith('http') ? new URL(nextUrl) : null;
    const host = parsed ? parsed.hostname.toLowerCase() : '';
    const known = {
      'mail.faizal.uk': 'Stalwart Mail',
      'docs.faizal.uk': 'Nexus Docs Hub',
      'mac.faizal.uk': 'MacOS Business Suite',
      'erp.faizal.uk': 'Zentra ERP',
      'uca.faizal.uk': 'Customer Portal',
      'utkal.faizal.uk': 'Utkal Chemical',
      'cockpit.faizal.uk': 'Server Cockpit',
    };
    if (known[host]) return known[host];
    if (host.endsWith('.faizal.uk')) {
      const sub = host.slice(0, -'.faizal.uk'.length);
      const titled = sub
        .split(/[-_.]/)
        .filter(Boolean)
        .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
        .join(' ');
      if (titled) return `Nexus ${titled}`;
    }
  } catch {
    // ignore
  }
  return 'Nexus Admin Console';
}

function StandaloneAdminApp() {
  const nextUrl = getSafeNextUrl();
  const isLogout = new URLSearchParams(window.location.search).get('logout') === '1';

  // Enforce valid signed Nexus JWT or PAT (clear stale localStorage on explicit ?logout=1)
  const [authenticated, setAuthenticated] = useState(() => {
    if (isLogout) {
      localStorage.removeItem('nexus_auth_token');
      localStorage.removeItem('nexus_auth_user');
      localStorage.removeItem('faizal_admin_pin');
      // Strip ?logout=1 immediately so refreshing after re-login does not log the user back out
      const cleanParams = new URLSearchParams(window.location.search);
      cleanParams.delete('logout');
      const qs = cleanParams.toString();
      window.history.replaceState({}, '', `${window.location.pathname}${qs ? `?${qs}` : ''}`);
      return false;
    }
    const token = localStorage.getItem('nexus_auth_token');
    return Boolean(token && (token.startsWith('eyJ') || token.startsWith('nex_live_')));
  });

  const [checkingCookie, setCheckingCookie] = useState(() => {
    if (isLogout) return false;
    const token = localStorage.getItem('nexus_auth_token');
    return !Boolean(token && (token.startsWith('eyJ') || token.startsWith('nex_live_')));
  });

  useEffect(() => {
    if (authenticated || isLogout) return;
    let active = true;
    fetch('/api/auth/me', { credentials: 'include' })
      .then((res) => (res.ok ? res.json() : null))
      .then((data) => {
        if (!active) return;
        const user = data?.user || data?.data;
        if (data?.success && user && (user.role === 'owner' || user.role === 'admin' || user.is_admin)) {
          localStorage.setItem('nexus_auth_user', JSON.stringify(user));
          setAuthenticated(true);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (active) setCheckingCookie(false);
      });
    return () => {
      active = false;
    };
  }, [authenticated, isLogout]);

  useEffect(() => {
    if (authenticated && nextUrl) {
      syncSsoCookieAndRedirect(nextUrl).then((redirected) => {
        if (redirected === false) {
          setAuthenticated(false);
        }
      });
    }
  }, [authenticated, nextUrl]);

  const handleSuccess = async (passedToken) => {
    const cleanToken = isSignedNexusToken(passedToken) ? passedToken.trim() : null;
    if (cleanToken) {
      localStorage.setItem('nexus_auth_token', cleanToken);
    }
    if (nextUrl) {
      const ok = await syncSsoCookieAndRedirect(nextUrl, cleanToken || undefined);
      if (!ok) setAuthenticated(false);
      return;
    }
    setAuthenticated(Boolean(cleanToken || localStorage.getItem('faizal_admin_pin')));
  };

  const handleLogout = () => {
    localStorage.removeItem('nexus_auth_token');
    localStorage.removeItem('nexus_auth_user');
    localStorage.removeItem('faizal_admin_pin');
    window.location.replace('/api/auth/sso-logout?next=/admin');
  };

  if (checkingCookie && !authenticated) {
    return (
      <div className="min-h-screen bg-[#050507] text-slate-200 flex flex-col items-center justify-center p-6 font-sans">
        <div className="h-8 w-8 rounded-full border-2 border-[#89ff00]/30 border-t-[#89ff00] animate-spin" />
      </div>
    );
  }

  if (!authenticated) {
    return (
      <div className="min-h-screen bg-[#050507] text-white flex flex-col items-center justify-center p-4 relative overflow-hidden font-sans">
        <PasscodeModal
          isOpen={true}
          productName={getProductNameForNext(nextUrl)}
          onClose={() => {
            window.location.href = '/';
          }}
          onSuccess={handleSuccess}
        />
      </div>
    );
  }

  if (authenticated && nextUrl) {
    return (
      <div className="min-h-screen bg-[#050507] text-slate-200 flex flex-col items-center justify-center p-6 font-sans">
        <div className="flex flex-col items-center gap-3 text-center">
          <div className="h-8 w-8 rounded-full border-2 border-[#89ff00]/30 border-t-[#89ff00] animate-spin" />
          <p className="text-sm font-medium text-white">Redirecting to {getProductNameForNext(nextUrl)}…</p>
        </div>
      </div>
    );
  }

  return <Admin onExit={handleLogout} />;
}

ReactDOM.createRoot(document.getElementById('root')).render(
  <React.StrictMode>
    <StandaloneAdminApp />
  </React.StrictMode>
);
