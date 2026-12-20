import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { LazyMotion, domAnimation } from 'framer-motion';
import AccountCenter from './AccountCenter.jsx';

// Apply saved theme before first paint to prevent flash
try {
  const mode =
    localStorage.getItem('nexus_account_theme') ||
    localStorage.getItem('nexus_theme_mode') ||
    'system';
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const isDark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', isDark);
} catch {
  // ignore storage errors
}

createRoot(document.getElementById('root')).render(
  <StrictMode>
    <LazyMotion features={domAnimation}>
      <AccountCenter />
    </LazyMotion>
  </StrictMode>
);
