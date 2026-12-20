import React, { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { LazyMotion, domAnimation } from 'framer-motion';
import { DynamicHalftoneBackground } from '@nexus/ui';
import '@nexus/ui/tokens.css';
import '@nexus/ui/nexus-auth.css';
import { NexusAuthModal } from '@nexus/auth';

// Strictly validate ?next= and unwrap any nested auth.faizal.uk/?next= links
function resolveSafeNext() {
  const defaultDest = 'https://auth.faizal.uk/account';
  let current = new URLSearchParams(window.location.search).get('next') || '';

  for (let depth = 0; depth < 3; depth += 1) {
    if (!current) return defaultDest;
    if (current.startsWith('/') && !current.startsWith('//')) {
      return `https://faizal.uk${current}`;
    }
    try {
      const parsed = new URL(current);
      const host = parsed.hostname.toLowerCase();
      if (parsed.protocol !== 'https:' || (host !== 'faizal.uk' && !host.endsWith('.faizal.uk'))) {
        return defaultDest;
      }
      if (host === 'auth.faizal.uk' && parsed.pathname === '/' && parsed.searchParams.has('next')) {
        current = parsed.searchParams.get('next') || '';
        continue;
      }
      return parsed.toString();
    } catch {
      return defaultDest;
    }
  }
  return defaultDest;
}

function resolveProductName(nextUrl) {
  const explicit = new URLSearchParams(window.location.search).get('product')?.trim();
  if (explicit) return explicit;
  try {
    const u = new URL(nextUrl, window.location.origin);
    if (u.hostname === 'docs.faizal.uk') return 'Nexus Docs Hub';
    if (u.hostname === 'mail.faizal.uk') return 'Stalwart Mail';
    if (u.hostname === 'admin.faizal.uk' || u.pathname.startsWith('/admin')) return 'Nexus Admin Console';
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

function withFromAuth(urlString) {
  try {
    const u = new URL(urlString);
    u.searchParams.set('from_auth', '1');
    return u.toString();
  } catch {
    return urlString;
  }
}

function AuthHostApp() {
  const nextUrl = resolveSafeNext();
  const productName = resolveProductName(nextUrl);
  const justLoggedOut = new URLSearchParams(window.location.search).get('logged_out') === '1';
  const [checked, setChecked] = useState(false);

  useEffect(() => {
    let active = true;

    fetch('/api/auth/me', { credentials: 'include' })
      .then((res) => {
        if (!active) return;
        if (res.ok) {
          window.location.replace(withFromAuth(nextUrl));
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
    try {
      sessionStorage.setItem('nexus_ripple_done', '1');
    } catch {
      // ignore
    }
    window.location.replace(withFromAuth(nextUrl));
  };

  return (
    <div className="relative min-h-screen" style={{ backgroundColor: 'var(--nexus-bg)', color: 'var(--nexus-text)' }}>
      <DynamicHalftoneBackground drawFromBottom />
      {checked && (
        <NexusAuthModal
          isOpen
          fullPage
          productName={productName}
          justLoggedOut={justLoggedOut}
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
