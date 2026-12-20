import React, { useEffect, useRef, useState } from 'react';
import { DynamicHalftoneBackground } from './DynamicHalftoneBackground';

interface NexusAuthGateProps {
  productName?: string;
  onSuccess: () => void;
}

type AuthTab = 'password' | 'otp' | 'signup' | 'forgot';

export function NexusAuthGate({
  productName = 'Nexus Docs Hub',
  onSuccess,
}: NexusAuthGateProps) {
  const [activeTab, setActiveTab] = useState<AuthTab>('password');
  const [identifier, setIdentifier] = useState('');
  const [fullName, setFullName] = useState('');
  const [password, setPassword] = useState('');
  const [email, setEmail] = useState('');
  const [otpSent, setOtpSent] = useState(false);
  const [otpDigits, setOtpDigits] = useState(['', '', '', '', '', '']);
  const otpRefs = useRef<(HTMLInputElement | null)[]>([]);
  const [countdown, setCountdown] = useState(0);
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const [introReady, setIntroReady] = useState(() =>
    typeof window !== 'undefined' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );

  useEffect(() => {
    if (introReady) return undefined;
    const t = window.setTimeout(() => setIntroReady(true), 650);
    return () => window.clearTimeout(t);
  }, [introReady]);

  useEffect(() => {
    if (countdown <= 0) return undefined;
    const t = window.setTimeout(() => setCountdown((c) => c - 1), 1000);
    return () => window.clearTimeout(t);
  }, [countdown]);

  useEffect(() => {
    setErrorMsg(null);
    setSuccessMsg(null);
  }, [activeTab]);

  const finishLogin = (token?: string) => {
    if (token) {
      try {
        localStorage.setItem('nexus_auth_token', token);
      } catch {
        // ignore
      }
    }
    onSuccess();
  };

  const handlePasswordLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/auth/login', {
        method: 'POST',
        credentials: 'include',
        headers: {
          'Content-Type': 'application/json',
          'X-Nexus-Product': productName,
        },
        body: JSON.stringify({
          identifier: identifier.trim(),
          password,
          device_name: 'Web Browser',
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok || !data.success) {
        throw new Error(data.error || 'Invalid username/email or password.');
      }
      finishLogin(data.token);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Sign-in failed.');
    } finally {
      setLoading(false);
    }
  };

  const handleSignUp = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!fullName.trim() || !email.trim() || !email.includes('@')) {
      setErrorMsg('Please enter your name and a valid email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/auth/register', {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          email: email.trim(),
          full_name: fullName.trim(),
          password: password || null,
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok || !data.success) {
        throw new Error(data.error || 'Could not create Nexus account.');
      }
      finishLogin(data.token);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Sign-up failed.');
    } finally {
      setLoading(false);
    }
  };

  const handleSendOtp = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const cleanEmail = email.trim();
    if (!cleanEmail || !cleanEmail.includes('@')) {
      setErrorMsg('Enter a valid email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/auth/otp/send', {
        method: 'POST',
        credentials: 'include',
        headers: {
          'Content-Type': 'application/json',
          'X-Nexus-Product': productName,
        },
        body: JSON.stringify({ email: cleanEmail, allow_create: false }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok || !data.success) {
        throw new Error(data.error || 'Could not send verification code.');
      }
      setOtpSent(true);
      setCountdown(60);
      setSuccessMsg('6-digit code sent to your email.');
      window.setTimeout(() => otpRefs.current[0]?.focus(), 120);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Could not send code.');
    } finally {
      setLoading(false);
    }
  };

  const verifyOtpCode = async (code: string) => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/auth/otp/verify', {
        method: 'POST',
        credentials: 'include',
        headers: {
          'Content-Type': 'application/json',
          'X-Nexus-Product': productName,
        },
        body: JSON.stringify({
          email: email.trim(),
          code,
          device_name: 'Web Browser',
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok || !data.success) {
        throw new Error(data.error || 'Invalid or expired code.');
      }
      finishLogin(data.token);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Verification failed.');
      setOtpDigits(['', '', '', '', '', '']);
      otpRefs.current[0]?.focus();
    } finally {
      setLoading(false);
    }
  };

  const handleOtpChange = (index: number, raw: string) => {
    const clean = raw.replace(/\D/g, '');
    if (clean.length > 1) {
      const digits = clean.slice(0, 6).split('');
      const next = [...otpDigits];
      digits.forEach((d, i) => {
        if (i < 6) next[i] = d;
      });
      setOtpDigits(next);
      if (digits.length === 6) void verifyOtpCode(next.join(''));
      return;
    }
    const next = [...otpDigits];
    next[index] = clean;
    setOtpDigits(next);
    if (clean && index < 5) otpRefs.current[index + 1]?.focus();
    if (next.every((d) => d !== '')) void verifyOtpCode(next.join(''));
  };

  const handleRequestReset = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/auth/password-reset/request', {
        method: 'POST',
        credentials: 'include',
        headers: {
          'Content-Type': 'application/json',
          'X-Nexus-Product': productName,
        },
        body: JSON.stringify({ email: email.trim() }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok || !data.success) {
        throw new Error(data.error || 'Failed to send reset link.');
      }
      setSuccessMsg('Password reset link sent to your email.');
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Request failed.');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="relative min-h-screen flex items-center justify-center p-4 sm:p-6">
      <DynamicHalftoneBackground />
      <div
        className={`relative z-10 w-full max-w-[440px] squircle-surface rounded-[24px] p-6 sm:p-7 overflow-hidden transition-all duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] ${
          introReady ? 'space-y-5' : 'min-h-[270px] flex flex-col items-center justify-center'
        }`}
      >
        <div
          className={`flex flex-col items-center gap-1.5 transition-all duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] ${
            introReady ? 'pb-1' : 'py-10'
          }`}
        >
          <img
            src="/favicon.svg?v=fz"
            alt="FZ monogram"
            className={`h-auto drop-shadow-[0_0_14px_rgba(137,255,0,0.28)] transition-all duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] ${
              introReady ? 'w-24 scale-100' : 'w-[150px] scale-105'
            }`}
          />
          {introReady && (
            <span className="text-[10px] font-bold tracking-[0.2em] text-slate-500 content-in">
              NEXUS
            </span>
          )}
        </div>

        {introReady && (
          <div className="space-y-5 content-in w-full">

        <div className="flex items-center justify-between">
          <h1 className="text-lg font-bold tracking-tight text-white">
            {activeTab === 'otp'
              ? 'Email OTP'
              : activeTab === 'signup'
              ? 'Create account'
              : activeTab === 'forgot'
              ? 'Reset password'
              : 'Sign in'}
          </h1>
          {activeTab !== 'password' && (
            <button
              type="button"
              onClick={() => setActiveTab('password')}
              className="text-xs text-slate-400 hover:text-white cursor-pointer"
            >
              Back to Sign in
            </button>
          )}
        </div>

        {errorMsg && (
          <div className="rounded-xl border border-rose-500/35 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-300">
            {errorMsg}
          </div>
        )}
        {successMsg && (
          <div className="rounded-xl border border-[#89ff00]/30 bg-[#89ff00]/10 px-3.5 py-2.5 text-xs text-[#89ff00]">
            {successMsg}
          </div>
        )}

        {activeTab === 'password' && (
          <form onSubmit={handlePasswordLogin} className="space-y-4">
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Username or Email</span>
              <input
                type="text"
                required
                value={identifier}
                onChange={(e) => setIdentifier(e.target.value)}
                placeholder="Email or username"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <div className="flex items-center justify-between">
                <span>Password</span>
                <button
                  type="button"
                  onClick={() => {
                    if (identifier.includes('@')) setEmail(identifier.trim());
                    setActiveTab('forgot');
                  }}
                  className="text-slate-400 hover:text-white hover:underline cursor-pointer"
                >
                  Forgot Password?
                </button>
              </div>
              <input
                type="password"
                required
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="••••••••••••"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full min-h-[42px] py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#080b05] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Signing in…' : 'Sign In →'}
            </button>

            <div className="flex items-center gap-3 pt-0.5">
              <div className="h-px flex-1 bg-white/10" />
              <span className="text-[11px] uppercase tracking-wider text-slate-500">or</span>
              <div className="h-px flex-1 bg-white/10" />
            </div>

            <button
              type="button"
              onClick={() => {
                if (identifier.includes('@')) setEmail(identifier.trim());
                setOtpSent(false);
                setActiveTab('otp');
              }}
              className="w-full py-2.5 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/10 text-sm font-medium text-white transition cursor-pointer"
            >
              Use Email OTP instead
            </button>

            <div className="text-center pt-0.5">
              <button
                type="button"
                onClick={() => {
                  if (identifier.includes('@')) setEmail(identifier.trim());
                  setActiveTab('signup');
                }}
                className="text-xs text-slate-400 hover:text-white transition cursor-pointer"
              >
                New here?{' '}
                <span className="text-[#89ff00] font-semibold">Create an account</span>
              </button>
            </div>
          </form>
        )}

        {activeTab === 'signup' && (
          <form onSubmit={handleSignUp} className="space-y-3.5">
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Full Name</span>
              <input
                type="text"
                required
                value={fullName}
                onChange={(e) => setFullName(e.target.value)}
                placeholder="Full Name"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Email Address</span>
              <input
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email address"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Password (Optional)</span>
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="At least 8 characters"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full min-h-[42px] py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#080b05] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Creating Account…' : 'Create Nexus Account →'}
            </button>
          </form>
        )}

        {activeTab === 'otp' && !otpSent && (
          <form onSubmit={handleSendOtp} className="space-y-3.5">
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Email Address</span>
              <input
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email address"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full min-h-[42px] py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#080b05] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Sending code…' : 'Send Verification Code →'}
            </button>
          </form>
        )}

        {activeTab === 'otp' && otpSent && (
          <div className="space-y-4 text-center">
            <p className="text-xs text-slate-400">
              Enter the 6-digit code sent to <strong className="text-white">{email}</strong>
            </p>
            <div className="flex justify-center gap-2">
              {otpDigits.map((digit, i) => (
                <input
                  key={i}
                  ref={(el) => {
                    otpRefs.current[i] = el;
                  }}
                  type="text"
                  inputMode="numeric"
                  maxLength={1}
                  value={digit}
                  onChange={(e) => handleOtpChange(i, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Backspace' && !otpDigits[i] && i > 0) {
                      otpRefs.current[i - 1]?.focus();
                    }
                  }}
                  className="w-10 h-11 text-center text-lg font-bold rounded-xl bg-black/40 border border-white/15 text-[#89ff00] focus:border-[#89ff00] focus:outline-none"
                />
              ))}
            </div>
            <div className="flex justify-between items-center text-xs text-slate-400">
              <button
                type="button"
                onClick={() => setOtpSent(false)}
                className="hover:text-white cursor-pointer"
              >
                Change email
              </button>
              <button
                type="button"
                disabled={countdown > 0 || loading}
                onClick={() => void handleSendOtp()}
                className="text-[#89ff00] hover:underline disabled:opacity-40 cursor-pointer"
              >
                {countdown > 0 ? `Resend in ${countdown}s` : 'Resend code'}
              </button>
            </div>
          </div>
        )}

        {activeTab === 'forgot' && (
          <form onSubmit={handleRequestReset} className="space-y-3.5">
            <label className="block space-y-1.5 text-xs font-medium text-slate-300">
              <span>Account Email</span>
              <input
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email address"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/65"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full min-h-[42px] py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#080b05] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Sending link…' : 'Send Reset Link →'}
            </button>
          </form>
        )}

        {/* Social Provider Buttons (matching Account login modal) */}
        <div className="pt-4 border-t border-white/10 space-y-3">
          <p className="text-[10px] font-semibold uppercase tracking-wider text-slate-500 text-center">
            Or continue with
          </p>
          <div className="grid grid-cols-2 gap-3">
            <button
              type="button"
              onClick={() => setErrorMsg('Google sign-in is unavailable here.')}
              className="flex items-center justify-center gap-2 py-2.5 px-3 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/10 text-xs font-medium text-white transition cursor-pointer"
            >
              <svg className="w-4 h-4 shrink-0" viewBox="0 0 24 24" aria-hidden="true">
                <path fill="#4285F4" d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z" />
                <path fill="#34A853" d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z" />
                <path fill="#FBBC05" d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.06H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.94l2.85-2.22.81-.63z" />
                <path fill="#EA4335" d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.06l3.66 2.84c.87-2.6 3.3-4.52 6.16-4.52z" />
              </svg>
              <span>Google</span>
            </button>
            <button
              type="button"
              onClick={() => setErrorMsg('Meta sign-in is unavailable here.')}
              className="flex items-center justify-center gap-2 py-2.5 px-3 rounded-xl bg-white/[0.04] hover:bg-white/[0.08] border border-white/10 text-xs font-medium text-white transition cursor-pointer"
            >
              <svg className="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  fill="#0081FB"
                  d="M6.915 4.03c-1.968 0-3.683 1.28-4.871 3.113C.704 9.208 0 11.883 0 14.449c0 .706.07 1.369.21 1.973a6.624 6.624 0 0 0 .265.86 5.297 5.297 0 0 0 .371.761c.696 1.159 1.818 1.927 3.593 1.927 1.497 0 2.633-.671 3.965-2.444.76-1.012 1.144-1.626 2.663-4.32l.756-1.339.186-.325c.061.1.121.196.183.3l2.152 3.595c.724 1.21 1.665 2.556 2.47 3.314 1.046.987 1.992 1.22 3.06 1.22 1.075 0 1.876-.355 2.455-.843a3.743 3.743 0 0 0 .81-.973c.542-.939.861-2.127.861-3.745 0-2.72-.681-5.357-2.084-7.45-1.282-1.912-2.957-2.93-4.716-2.93-1.047 0-2.088.467-3.053 1.308-.652.57-1.257 1.29-1.82 2.05-.69-.875-1.335-1.547-1.958-2.056-1.182-.966-2.315-1.303-3.454-1.303zm10.16 2.053c1.147 0 2.188.758 2.992 1.999 1.132 1.748 1.647 4.195 1.647 6.4 0 1.548-.368 2.9-1.839 2.9-.58 0-1.027-.23-1.664-1.004-.496-.601-1.343-1.878-2.832-4.358l-.617-1.028a44.908 44.908 0 0 0-1.255-1.98c.07-.109.141-.224.211-.327 1.12-1.667 2.118-2.602 3.358-2.602zm-10.201.553c1.265 0 2.058.791 2.675 1.446.307.327.737.871 1.234 1.579l-1.02 1.566c-.757 1.163-1.882 3.017-2.837 4.338-1.191 1.649-1.81 1.817-2.486 1.817-.524 0-1.038-.237-1.383-.794-.263-.426-.464-1.13-.464-2.046 0-2.221.63-4.535 1.66-6.088.454-.687.964-1.226 1.533-1.533a2.264 2.264 0 0 1 1.088-.285z"
                />
              </svg>
              <span>Meta</span>
            </button>
          </div>
        </div>
          </div>
        )}
      </div>
    </div>
  );
}
