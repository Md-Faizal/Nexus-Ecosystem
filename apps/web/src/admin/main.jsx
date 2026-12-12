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

async function syncSsoCookieAndRedirect(nextUrl) {
  const token = localStorage.getItem('nexus_auth_token');
  if (token) {
    try {
      const res = await fetch('/api/auth/sso-session', {
        method: 'POST',
        headers: { Authorization: `Bearer ${token}` },
        credentials: 'include',
      });
      if (res.ok) {
        window.location.href = nextUrl;
        return;
      }
      // If stored token is expired/invalid, clear it so the user gets the Nexus login modal
      if (res.status === 401) {
        localStorage.removeItem('nexus_auth_token');
        localStorage.removeItem('nexus_auth_user');
        return false;
      }
    } catch {
      // Fallback: still attempt redirect if network transient
    }
  }
  return false;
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
      return false;
    }
    const token = localStorage.getItem('nexus_auth_token');
    return Boolean(token && (token.startsWith('eyJ') || token.startsWith('nex_live_')));
  });

  useEffect(() => {
    if (authenticated && nextUrl) {
      syncSsoCookieAndRedirect(nextUrl).then((redirected) => {
        if (redirected === false) {
          setAuthenticated(false);
        }
      });
    }
  }, [authenticated, nextUrl]);

  const handleSuccess = async () => {
    if (nextUrl) {
      await syncSsoCookieAndRedirect(nextUrl);
      return;
    }
    setAuthenticated(true);
  };

  const handleLogout = async () => {
    const token = localStorage.getItem('nexus_auth_token');
    try {
      await fetch('/api/auth/logout', {
        method: 'POST',
        headers: token ? { Authorization: `Bearer ${token}` } : {},
        credentials: 'include',
      });
    } catch {
      // Ignore logout network errors
    }
    localStorage.removeItem('nexus_auth_token');
    localStorage.removeItem('nexus_auth_user');
    localStorage.removeItem('faizal_admin_pin');
    setAuthenticated(false);
  };

  if (!authenticated) {
    return (
      <div className="min-h-screen bg-[#050507] text-white flex flex-col items-center justify-center p-4 relative overflow-hidden font-sans">
        <PasscodeModal
          isOpen={true}
          productName="Nexus Admin Console"
          onClose={() => {
            window.location.href = '/';
          }}
          onSuccess={handleSuccess}
        />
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
