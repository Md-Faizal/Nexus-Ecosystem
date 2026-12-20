import React, { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { LazyMotion, domAnimation } from 'framer-motion';
import { DynamicHalftoneBackground } from '@nexus/ui';
import '@nexus/ui/tokens.css';
import '@nexus/ui/nexus-auth.css';
import NexusAuthModal from '../shared/NexusAuthModal.jsx';

// Strictly validate ?next= to prevent open redirects
function resolveSafeNext() {
  const raw = new URLSearchParams(window.location.search).get('next') || '';
  if (!raw) return 'https://auth.faizal.uk/account';
  if (raw.startsWith('/') && !raw.startsWith('//')) return `https://faizal.uk${raw}`;
  try {
    const parsed = new URL(raw);
    const host = parsed.hostname.toLowerCase();
    const isHttps = parsed.protocol === 'https:';
    const isAllowedHost = host === 'faizal.uk' || host.endsWith('.faizal.uk');
    if (isHttps && isAllowedHost) return parsed.toString();
  } catch {
    // ignore malformed URL
  }
  return 'https://auth.faizal.uk/account';
}

function resolveProductName(nextUrl) {
  const explicit = new URLSearchParams(window.location.search).get('product')?.trim();
  if (explicit) return explicit;
  try {
    const u = new URL(nextUrl, window.location.origin);
    if (u.hostname === 'docs.faizal.uk') return 'Nexus Docs Hub';
    if (u.hostname === 'mail.faizal.uk') return 'Stalwart Mail';
    if (u.pathname.startsWith('/admin')) return 'Nexus Admin Console';
    if (u.pathname.startsWith('/account')) return 'Nexus Account';
    if (u.hostname.endsWith('.faizal.uk')) return `Nexus ${u.hostname.split('.')[0]}`;
  } catch {
    // ignore
  }
  return 'Nexus Account';
}

// Apply saved theme (or ?theme= query param) before first paint
try {
  const paramTheme = new URLSearchParams(window.location.search).get('theme');
  const mode =
    paramTheme === 'light' || paramTheme === 'dark' || paramTheme === 'system'
      ? paramTheme
      : localStorage.getItem('nexus_account_theme') ||
        localStorage.getItem('nexus_theme_mode') ||
        'system';
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const isDark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', isDark);
} catch {
  // ignore
}

function AuthHostApp() {
  const nextUrl = resolveSafeNext();
  const productName = resolveProductName(nextUrl);
  const [checked, setChecked] = useState(false);

  useEffect(() => {
    let active = true;
    const token = (() => {
      try {
        return localStorage.getItem('nexus_auth_token');
      } catch {
        return null;
      }
    })();

    fetch('/api/auth/me', {
      credentials: 'include',
      headers: token ? { Authorization: `Bearer ${token}` } : undefined,
    })
      .then((res) => {
        if (!active) return;
        if (res.ok) {
          window.location.replace(nextUrl);
          return;
        }
        setChecked(true);
      })
      .catch(() => {
        if (active) setChecked(true);
      });

    return () => {
      active = false;
    };
  }, [nextUrl]);

  const handleSuccess = async (token) => {
    if (token) {
      try {
        localStorage.setItem('nexus_auth_token', token);
      } catch {
        // ignore
      }
      // Best-effort ensure .faizal.uk HttpOnly SSO cookie is synced for subdomains
      try {
        await fetch('/api/auth/sso-session', {
          method: 'POST',
          credentials: 'include',
          headers: { Authorization: `Bearer ${token}` },
        });
      } catch {
        // ignore
      }
    }
    window.location.replace(nextUrl);
  };

  return (
    <div className="relative min-h-screen" style={{ backgroundColor: 'var(--nexus-bg)', color: 'var(--nexus-text)' }}>
      <DynamicHalftoneBackground />
      {checked && (
        <NexusAuthModal
          isOpen
          fullPage
          productName={productName}
          onClose={() => window.location.assign(nextUrl)}
          onSuccess={handleSuccess}
        />
      )}
    </div>
  );
}

createRoot(document.getElementById('root')).render(
  <StrictMode>
    <LazyMotion features={domAnimation}>
      <AuthHostApp />
    </LazyMotion>
  </StrictMode>
);
