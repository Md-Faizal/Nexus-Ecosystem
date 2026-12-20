import React, { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { DynamicHalftoneBackground } from '@nexus/ui';
import AdminApp from './AdminApp';
import './admin.css';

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
    fetch('/api/auth/me', { credentials: 'include' })
      .then((res) => (res.ok ? res.json() : null))
      .then((data) => {
        if (!active) return;
        const u = data?.user || data?.data;
        if (data?.success && u && (u.role === 'owner' || u.role === 'admin' || u.is_admin)) {
          setUser(u);
          setChecked(true);
          return;
        }
        window.location.replace(`https://auth.faizal.uk/?next=${encodeURIComponent(window.location.href)}`);
      })
      .catch(() => {
        if (active) {
          window.location.replace(`https://auth.faizal.uk/?next=${encodeURIComponent(window.location.href)}`);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const handleLogout = () => {
    try {
      localStorage.removeItem('nexus_auth_token');
      localStorage.removeItem('nexus_auth_user');
      localStorage.removeItem('faizal_admin_pin');
    } catch {
      // ignore
    }
    window.location.replace(`/api/auth/sso-logout?next=${encodeURIComponent('https://admin.faizal.uk/')}`);
  };

  if (!checked || !user) {
    return (
      <div className="nexus-admin-root relative min-h-screen">
        <DynamicHalftoneBackground />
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
