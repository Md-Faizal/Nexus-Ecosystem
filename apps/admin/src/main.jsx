import React, { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { DynamicHalftoneBackground, fzMonogram } from '@nexus/ui';
import { nexusAuth } from '@nexus/auth';
import AdminApp from './AdminApp';
import './admin.css';

// Configure SDK issuer dynamically from env when hosted on a different origin than the IdP.
const AUTH_ISSUER = import.meta.env.VITE_NEXUS_AUTH_ISSUER || 'https://auth.faizal.uk';
nexusAuth.issuer = AUTH_ISSUER.replace(/\/+$/, '');

// Apply saved theme before first paint to prevent flash
try {
  const mode =
    localStorage.getItem('nexus_admin_theme') ||
    localStorage.getItem('nexus_theme_mode') ||
    'system';
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const isDark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', isDark);
} catch {
  // ignore
}

function AdminRoot() {
  const [user, setUser] = useState(null);
  const [checked, setChecked] = useState(false);

  useEffect(() => {
    let active = true;
    nexusAuth
      .getProfile()
      .then((data) => {
        if (!active) return;
        const u = data?.user || data?.data;
        if (data?.success && u && (u.role === 'owner' || u.role === 'admin' || u.is_admin)) {
          setUser(u);
          setChecked(true);
          return;
        }
        nexusAuth.loginRedirect(window.location.href);
      })
      .catch((err) => {
        if (!active) return;
        console.error('[admin] Nexus Auth session verification failed:', err);
        nexusAuth.loginRedirect(window.location.href);
      });
    return () => {
      active = false;
    };
  }, []);

  const handleLogout = () => {
    try {
      nexusAuth.setSession(null, null);
      localStorage.removeItem('faizal_admin_pin');
      sessionStorage.removeItem('nexus_ripple_done');
    } catch (err) {
      console.error('[admin] Failed to clear local session state:', err);
    }
    nexusAuth.ssoLogoutRedirect(`${window.location.origin}/`);
  };

  useEffect(() => {
    const url = new URL(window.location.href);
    if (url.searchParams.has('from_auth')) {
      url.searchParams.delete('from_auth');
      window.history.replaceState(null, '', url.pathname + url.search + url.hash);
    }
  }, []);

  if (!checked || !user) {
    return (
      <div className="nexus-admin-root relative min-h-screen">
        <DynamicHalftoneBackground />
        <div className="fixed top-4 left-1/2 z-40 -translate-x-1/2 w-[calc(100%-24px)] max-w-4xl">
          <header className="floating-dock rounded-full px-2.5 sm:px-3.5 py-1.5 flex items-center justify-between gap-2 sm:gap-3">
            <div className="flex items-center gap-2.5 min-w-0 pl-1">
              <img
                src={fzMonogram}
                alt="FZ"
                className="h-6 w-auto shrink-0 drop-shadow-[0_0_12px_rgba(137,255,0,0.28)]"
              />
            </div>
          </header>
        </div>
      </div>
    );
  }

  return <AdminApp user={user} onLogout={handleLogout} />;
}

createRoot(document.getElementById('root')).render(
  <StrictMode>
    <AdminRoot />
  </StrictMode>
);
