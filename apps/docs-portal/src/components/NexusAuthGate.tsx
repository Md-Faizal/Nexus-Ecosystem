import React, { useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion, useReducedMotion } from 'framer-motion';
import { DynamicHalftoneBackground } from './DynamicHalftoneBackground';
import { NexusAuthLoader } from './NexusAuthLoader';
import '../nexus-auth.css';

interface NexusAuthGateProps {
  productName?: string;
  onSuccess: () => void;
}

type AuthTab = 'password' | 'otp' | 'signup' | 'forgot';

export function NexusAuthGate({
  productName = 'Nexus Docs Hub',
  onSuccess,
}: NexusAuthGateProps) {
  const reduceMotion = useReducedMotion();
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
  const [introReady, setIntroReady] = useState(Boolean(reduceMotion));
  const [authComplete, setAuthComplete] = useState(false);
  const pendingTokenRef = useRef<string | undefined>(undefined);

  useEffect(() => {
    if (countdown <= 0) return undefined;
    const t = window.setTimeout(() => setCountdown((c) => c - 1), 1000);
    return () => window.clearTimeout(t);
  }, [countdown]);

  useEffect(() => {
    setErrorMsg(null);
    setSuccessMsg(null);
    setLoading(false);
    setAuthComplete(false);
  }, [activeTab]);

  useEffect(() => {
    setIntroReady(Boolean(reduceMotion));
    if (reduceMotion) return undefined;
    const timer = window.setTimeout(() => setIntroReady(true), 850);
    return () => window.clearTimeout(timer);
  }, [reduceMotion]);

  const handleAuthSuccess = (token?: string) => {
    pendingTokenRef.current = token;
    setAuthComplete(true);
  };

  const finishAuthTransition = () => {
    const token = pendingTokenRef.current;
    pendingTokenRef.current = undefined;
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
    if (!identifier.trim() || !password) {
      setErrorMsg('Please enter your email/username and password.');
      return;
    }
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
      handleAuthSuccess(data.token);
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
      handleAuthSuccess(data.token);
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
      setErrorMsg('Please enter a valid email address.');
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
        throw new Error(data.error || 'Failed to send verification code.');
      }
      setOtpSent(true);
      setCountdown(60);
      setSuccessMsg('6-digit code dispatched to your email.');
      window.setTimeout(() => otpRefs.current[0]?.focus(), 200);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Failed to send verification code.');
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
        throw new Error(data.error || 'Invalid or expired verification code.');
      }
      handleAuthSuccess(data.token);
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
    if (raw.length > 1) {
      const pasteDigits = clean.slice(0, 6).split('');
      const next = [...otpDigits];
      pasteDigits.forEach((d, i) => {
        if (i < 6) next[i] = d;
      });
      setOtpDigits(next);
      if (pasteDigits.length === 6) void verifyOtpCode(next.join(''));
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
    if (!email.trim() || !email.includes('@')) {
      setErrorMsg('Please enter your account email address.');
      return;
    }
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
        throw new Error(data.error || 'Failed to send password reset link.');
      }
      setSuccessMsg('Password reset link sent! Check your email to set a new password.');
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Request failed.');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="relative min-h-screen">
      <DynamicHalftoneBackground />
      <AnimatePresence>
        <motion.div
          key="nexus-auth-surface"
          className="nexus-auth-surface nexus-auth-surface--page"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reduceMotion ? 0 : 0.3 }}
        >
          <motion.div
            layout={!reduceMotion}
            initial={{ opacity: 0, scale: 0.97, y: 12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.98, y: 8 }}
            transition={{
              layout: { duration: reduceMotion ? 0 : 0.65, ease: [0.16, 1, 0.3, 1] },
              duration: reduceMotion ? 0 : 0.3,
            }}
            className={`nexus-auth-dialog nexus-auth-dialog--page${!introReady ? ' is-intro' : ''}`}
          >
            <motion.div
              layout={!reduceMotion}
              className={`nexus-auth-brand${!introReady ? ' nexus-auth-brand--intro' : ''}`}
              transition={{
                layout: { duration: reduceMotion ? 0 : 0.65, ease: [0.16, 1, 0.3, 1] },
              }}
            >
              <motion.img layout={!reduceMotion} src="/favicon.svg?v=fz" alt="FZ monogram" />
              {introReady && (
                <motion.span initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
                  NEXUS
                </motion.span>
              )}
            </motion.div>

            {introReady && (
              <motion.div
                className="nexus-auth-form"
                initial={!reduceMotion ? { opacity: 0, y: 16 } : false}
                animate={{ opacity: 1, y: 0 }}
                transition={{
                  duration: reduceMotion ? 0 : 0.35,
                  delay: !reduceMotion ? 0.08 : 0,
                }}
              >
                <div className="flex items-center justify-between mb-6">
                  <div className="flex items-center gap-3">
                    <h2 className="text-lg font-bold tracking-tight text-white">
                      {activeTab === 'otp'
                        ? 'Email OTP'
                        : activeTab === 'signup'
                        ? 'Create account'
                        : activeTab === 'forgot'
                        ? 'Reset password'
                        : 'Sign in'}
                    </h2>
                  </div>
                  {activeTab !== 'password' && (
                    <button
                      type="button"
                      onClick={() => setActiveTab('password')}
                      className="text-xs text-neutral-500 hover:text-white cursor-pointer"
                    >
                      Back to Sign In
                    </button>
                  )}
                </div>

                {errorMsg && (
                  <div className="mb-4 p-3 bg-red-950/50 border border-red-500/40 rounded-xl text-xs text-red-200">
                    {errorMsg}
                  </div>
                )}
                {successMsg && (
                  <div className="mb-4 p-3 bg-emerald-950/50 border border-emerald-500/40 rounded-xl text-xs text-emerald-200">
                    {successMsg}
                  </div>
                )}

                {activeTab === 'otp' && (
                  <div>
                    {!otpSent ? (
                      <form onSubmit={handleSendOtp} className="space-y-4">
                        <p className="text-xs text-neutral-400 leading-relaxed">
                          Enter your email to receive a 6-digit code.
                        </p>
                        <div>
                          <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                            Email Address
                          </label>
                          <input
                            type="email"
                            value={email}
                            onChange={(e) => setEmail(e.target.value)}
                            placeholder="Email address"
                            required
                            className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00] transition-colors"
                          />
                        </div>
                        <button type="submit" disabled={loading} className="nexus-auth-submit w-full">
                          {loading ? 'Dispatching Code...' : 'Send Verification Code →'}
                        </button>
                      </form>
                    ) : (
                      <div className="space-y-5 text-center">
                        <p className="text-xs text-neutral-400">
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
                              className="w-11 h-12 text-center text-xl font-bold bg-neutral-900 border border-white/15 rounded-xl text-[#89ff00] focus:border-[#89ff00] focus:outline-none transition-all"
                            />
                          ))}
                        </div>
                        <div className="flex justify-between items-center text-xs text-neutral-500 pt-2">
                          <button
                            type="button"
                            onClick={() => setOtpSent(false)}
                            className="hover:text-white transition-colors cursor-pointer"
                          >
                            Change Email
                          </button>
                          <button
                            type="button"
                            disabled={countdown > 0 || loading}
                            onClick={() => void handleSendOtp()}
                            className="text-[#89ff00] hover:underline disabled:opacity-40 cursor-pointer"
                          >
                            {countdown > 0 ? `Resend in ${countdown}s` : 'Resend Code'}
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                )}

                {activeTab === 'password' && (
                  <form onSubmit={handlePasswordLogin} className="space-y-4">
                    <div>
                      <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                        Username or Email
                      </label>
                      <input
                        type="text"
                        value={identifier}
                        onChange={(e) => setIdentifier(e.target.value)}
                        placeholder="Email or username"
                        required
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-white transition-colors"
                      />
                    </div>
                    <div>
                      <div className="flex justify-between items-center mb-1.5">
                        <label className="text-xs font-medium text-neutral-300">Password</label>
                        <button
                          type="button"
                          onClick={() => {
                            if (identifier.includes('@')) setEmail(identifier.trim());
                            setActiveTab('forgot');
                          }}
                          className="text-xs text-neutral-400 hover:text-white hover:underline cursor-pointer"
                        >
                          Forgot Password?
                        </button>
                      </div>
                      <input
                        type="password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        placeholder="••••••••••••"
                        required
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-white transition-colors"
                      />
                    </div>
                    <button type="submit" disabled={loading} className="nexus-auth-submit w-full">
                      {loading ? 'Signing in...' : 'Sign In →'}
                    </button>

                    <div className="flex items-center gap-3 pt-1">
                      <div className="h-px flex-1 bg-white/10" />
                      <span className="text-[11px] uppercase tracking-wider text-neutral-500">or</span>
                      <div className="h-px flex-1 bg-white/10" />
                    </div>

                    <button
                      type="button"
                      onClick={() => {
                        if (identifier.includes('@')) setEmail(identifier.trim());
                        setOtpSent(false);
                        setActiveTab('otp');
                      }}
                      className="w-full py-2.5 bg-white/5 hover:bg-white/10 border border-white/10 text-white font-medium text-sm rounded-xl transition-all cursor-pointer"
                    >
                      Use Email OTP instead
                    </button>

                    <div className="text-center pt-1">
                      <button
                        type="button"
                        onClick={() => {
                          if (identifier.includes('@')) setEmail(identifier.trim());
                          setActiveTab('signup');
                        }}
                        className="text-xs text-neutral-400 hover:text-white transition-colors cursor-pointer"
                      >
                        New here? <span className="text-[#55ff00] font-semibold">Create an account</span>
                      </button>
                    </div>
                  </form>
                )}

                {activeTab === 'signup' && (
                  <form onSubmit={handleSignUp} className="space-y-4">
                    <div>
                      <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                        Full Name
                      </label>
                      <input
                        type="text"
                        value={fullName}
                        onChange={(e) => setFullName(e.target.value)}
                        placeholder="Full Name"
                        required
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00]"
                      />
                    </div>
                    <div>
                      <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                        Email Address
                      </label>
                      <input
                        type="email"
                        value={email}
                        onChange={(e) => setEmail(e.target.value)}
                        placeholder="Email address"
                        required
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00]"
                      />
                    </div>
                    <div>
                      <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                        Password (Optional for Passwordless)
                      </label>
                      <input
                        type="password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        placeholder="At least 8 characters"
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00]"
                      />
                    </div>
                    <button type="submit" disabled={loading} className="nexus-auth-submit w-full">
                      {loading ? 'Creating Account...' : 'Create Nexus Account →'}
                    </button>
                  </form>
                )}

                {activeTab === 'forgot' && (
                  <form onSubmit={handleRequestReset} className="space-y-4">
                    <p className="text-xs text-neutral-400 leading-relaxed">
                      We'll email you a password reset link.
                    </p>
                    <div>
                      <label className="block text-xs font-medium text-neutral-300 mb-1.5">
                        Account Email
                      </label>
                      <input
                        type="email"
                        value={email}
                        onChange={(e) => setEmail(e.target.value)}
                        placeholder="Email address"
                        required
                        className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#00e5ff]"
                      />
                    </div>
                    <button type="submit" disabled={loading} className="nexus-auth-submit w-full">
                      {loading ? 'Sending Reset Link...' : 'Send Password Reset Link →'}
                    </button>
                  </form>
                )}

                {/* Social Provider Buttons */}
                <div className="mt-6 pt-5 border-t border-white/10">
                  <p className="text-[10px] font-semibold uppercase tracking-wider text-neutral-500 text-center mb-3">
                    Or continue with
                  </p>
                  <div className="grid grid-cols-2 gap-3">
                    <button
                      type="button"
                      onClick={() => setErrorMsg('Google sign-in is unavailable here.')}
                      className="nexus-auth-social-btn"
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
                      className="nexus-auth-social-btn"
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
              </motion.div>
            )}
          </motion.div>
        </motion.div>
      </AnimatePresence>
      {loading && !authComplete && <NexusAuthLoader mode="loading" />}
      {authComplete && <NexusAuthLoader mode="complete" onComplete={finishAuthTransition} />}
    </div>
  );
}
