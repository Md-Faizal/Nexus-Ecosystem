import React, { useEffect, useRef, useState } from 'react';
import { DynamicHalftoneBackground } from './DynamicHalftoneBackground';

interface NexusAuthGateProps {
  productName?: string;
  onSuccess: () => void;
}

type AuthTab = 'password' | 'otp' | 'forgot';

export function NexusAuthGate({
  productName = 'Nexus Docs Hub',
  onSuccess,
}: NexusAuthGateProps) {
  const [activeTab, setActiveTab] = useState<AuthTab>('password');
  const [identifier, setIdentifier] = useState('');
  const [password, setPassword] = useState('');
  const [email, setEmail] = useState('');
  const [otpSent, setOtpSent] = useState(false);
  const [otpDigits, setOtpDigits] = useState(['', '', '', '', '', '']);
  const otpRefs = useRef<(HTMLInputElement | null)[]>([]);
  const [countdown, setCountdown] = useState(0);
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);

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
      <div className="relative z-10 w-full max-w-[420px] squircle-surface p-6 sm:p-7 space-y-5 page-in">
        <div className="flex flex-col items-center gap-2">
          <img
            src="/favicon.svg?v=fz"
            alt="FZ"
            className="h-10 w-auto drop-shadow-[0_0_14px_rgba(137,255,0,0.3)]"
          />
          <span className="text-[10px] font-mono-code font-bold tracking-[0.22em] text-slate-400">
            NEXUS
          </span>
        </div>

        <div className="flex items-center justify-between">
          <h1 className="text-lg font-bold tracking-tight text-white">
            {activeTab === 'otp'
              ? 'Email OTP'
              : activeTab === 'forgot'
              ? 'Reset password'
              : 'Sign in'}
          </h1>
          <span className="text-[10px] font-mono-code uppercase px-2 py-0.5 rounded-full bg-[#89ff00]/12 border border-[#89ff00]/25 text-[#89ff00]">
            Docs SSO
          </span>
        </div>

        {errorMsg && (
          <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-300">
            {errorMsg}
          </div>
        )}
        {successMsg && (
          <div className="rounded-xl border border-[#89ff00]/30 bg-[#89ff00]/10 px-3.5 py-2.5 text-xs text-[#89ff00]">
            {successMsg}
          </div>
        )}

        {activeTab === 'password' && (
          <form onSubmit={handlePasswordLogin} className="space-y-3.5">
            <label className="block space-y-1.5 text-xs text-slate-300">
              <span>Username or Email</span>
              <input
                type="text"
                required
                value={identifier}
                onChange={(e) => setIdentifier(e.target.value)}
                placeholder="Email or username"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/60"
              />
            </label>
            <label className="block space-y-1.5 text-xs text-slate-300">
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
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/60"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Signing in…' : 'Sign In →'}
            </button>
            <button
              type="button"
              onClick={() => {
                if (identifier.includes('@')) setEmail(identifier.trim());
                setOtpSent(false);
                setActiveTab('otp');
              }}
              className="liquid-glass-pill w-full py-2.5 rounded-xl text-xs font-medium text-slate-200 cursor-pointer"
            >
              Use Email OTP instead
            </button>
          </form>
        )}

        {activeTab === 'otp' && !otpSent && (
          <form onSubmit={handleSendOtp} className="space-y-3.5">
            <label className="block space-y-1.5 text-xs text-slate-300">
              <span>Email Address</span>
              <input
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email address"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/60"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Sending code…' : 'Send Verification Code →'}
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('password')}
              className="w-full text-center text-xs text-slate-400 hover:text-white cursor-pointer"
            >
              Use Password instead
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
            <label className="block space-y-1.5 text-xs text-slate-300">
              <span>Account Email</span>
              <input
                type="email"
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="Email address"
                className="w-full px-3.5 py-2.5 rounded-xl bg-black/40 border border-white/10 text-sm text-white placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/60"
              />
            </label>
            <button
              type="submit"
              disabled={loading}
              className="w-full py-2.5 rounded-xl bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] text-sm font-bold transition cursor-pointer disabled:opacity-55"
            >
              {loading ? 'Sending link…' : 'Send Reset Link →'}
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('password')}
              className="w-full text-center text-xs text-slate-400 hover:text-white cursor-pointer"
            >
              Back to Sign in
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
