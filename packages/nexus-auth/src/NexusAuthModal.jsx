import React, { useState, useEffect, useRef } from 'react';
import { motion, AnimatePresence, useReducedMotion } from 'framer-motion';
import { nexusAuth } from './nexus-auth.js';
import {
  fzMonogram,
  getMorphTargetRect,
  getTopDockLogoRect,
  MORPH_SKELETON_VARIANTS,
} from '@nexus/ui';

function MorphSkeleton({ target }) {
  const blocks = MORPH_SKELETON_VARIANTS[target] || MORPH_SKELETON_VARIANTS.account;
  return (
    <div className="nexus-auth-morph-skeleton" aria-hidden="true">
      {blocks.map((kind, i) => {
        if (kind === 'hero-row') {
          return <div key={i} className="nexus-morph-block h-28 w-full" />;
        }
        if (kind === 'stat-row-4') {
          return (
            <div key={i} className="grid grid-cols-2 sm:grid-cols-4 gap-4">
              <div className="nexus-morph-block h-24" />
              <div className="nexus-morph-block h-24" />
              <div className="nexus-morph-block h-24" />
              <div className="nexus-morph-block h-24" />
            </div>
          );
        }
        if (kind === 'grid-2') {
          return (
            <div key={i} className="grid grid-cols-1 sm:grid-cols-2 gap-4 flex-1 min-h-[120px]">
              <div className="nexus-morph-block h-full" />
              <div className="nexus-morph-block h-full" />
            </div>
          );
        }
        if (kind === 'list-header') {
          return <div key={i} className="nexus-morph-block h-12 w-full" />;
        }
        if (kind === 'list-rows') {
          return (
            <div key={i} className="space-y-3 flex-1">
              <div className="nexus-morph-block h-16 w-full" />
              <div className="nexus-morph-block h-16 w-full" />
              <div className="nexus-morph-block h-16 w-full" />
              <div className="nexus-morph-block h-16 w-full" />
            </div>
          );
        }
        if (kind === 'split-rail') {
          return (
            <div key={i} className="grid grid-cols-[240px_1fr] gap-4 flex-1 min-h-[260px]">
              <div className="nexus-morph-block h-full" />
              <div className="nexus-morph-block h-full" />
            </div>
          );
        }
        return <div key={i} className="nexus-morph-block h-20 w-full" />;
      })}
    </div>
  );
}

export default function NexusAuthModal({
  isOpen,
  onClose,
  onSuccess,
  fullPage = false,
  productName = nexusAuth.clientProductName,
  morphTarget = 'account',
  justLoggedOut = false,
}) {
  const reduceMotion = useReducedMotion();
  const [activeTab, setActiveTab] = useState('password'); // 'password' | 'otp' | 'signup' | 'forgot' | 'recovery' | 'legacy_pin'
  const [email, setEmail] = useState('');
  const [fullName, setFullName] = useState('');
  const [password, setPassword] = useState('');
  const [identifier, setIdentifier] = useState('');
  const [needsAccountPrompt, setNeedsAccountPrompt] = useState(false);
  
  // OTP State
  const [otpSent, setOtpSent] = useState(false);
  const [otpDigits, setOtpDigits] = useState(['', '', '', '', '', '']);
  const otpRefs = [useRef(null), useRef(null), useRef(null), useRef(null), useRef(null), useRef(null)];

  // Legacy PIN State
  const [pinDigits, setPinDigits] = useState(['', '', '', '']);
  const pinRefs = [useRef(null), useRef(null), useRef(null), useRef(null)];

  // Recovery State
  const [recoveryIdentifier, setRecoveryIdentifier] = useState('');
  const [securityAnswer, setSecurityAnswer] = useState('');
  const [newPassword, setNewPassword] = useState('');

  // UI status
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState(null);
  const [successMsg, setSuccessMsg] = useState(null);
  const [countdown, setCountdown] = useState(0);
  const [introReady, setIntroReady] = useState(!fullPage || reduceMotion || justLoggedOut);
  const [authPhase, setAuthPhase] = useState(justLoggedOut ? 'locking' : 'idle'); // 'idle' | 'locking' | 'unlocking' | 'morphing'
  const [dialogBox, setDialogBox] = useState(null);
  const [isExpanded, setIsExpanded] = useState(false);
  const [flyingLogo, setFlyingLogo] = useState(null);
  const [flyingActive, setFlyingActive] = useState(false);
  const dialogRef = useRef(null);
  const brandImgRef = useRef(null);
  const pendingAuthRef = useRef(null);
  const morphTimerRef = useRef(null);

  useEffect(() => {
    if (countdown > 0) {
      const timer = setTimeout(() => setCountdown(countdown - 1), 1000);
      return () => clearTimeout(timer);
    }
  }, [countdown]);

  useEffect(() => {
    if (isOpen) {
      setErrorMsg(null);
      setSuccessMsg(null);
      setLoading(false);
      setAuthPhase(justLoggedOut ? 'locking' : 'idle');
      setDialogBox(null);
      setIsExpanded(false);
      setFlyingLogo(null);
      setFlyingActive(false);
    }
  }, [isOpen, activeTab, justLoggedOut]);

  useEffect(() => {
    if (!justLoggedOut || authPhase !== 'locking') return undefined;
    const timer = window.setTimeout(() => setAuthPhase('idle'), 1550);
    return () => window.clearTimeout(timer);
  }, [justLoggedOut, authPhase]);

  useEffect(() => {
    setIntroReady(!fullPage || reduceMotion || justLoggedOut);
    if (!isOpen || !fullPage || reduceMotion || justLoggedOut) return undefined;
    const timer = window.setTimeout(() => setIntroReady(true), 420);
    return () => window.clearTimeout(timer);
  }, [isOpen, fullPage, reduceMotion, justLoggedOut]);

  useEffect(() => {
    return () => {
      if (morphTimerRef.current) window.clearTimeout(morphTimerRef.current);
    };
  }, []);

  if (!isOpen) return null;

  const finishAuthTransition = () => {
    const authResult = pendingAuthRef.current;
    pendingAuthRef.current = null;
    if (onSuccess) onSuccess(authResult?.token, authResult?.user);
    else window.location.href = '/admin.html';
  };

  const handleAuthSuccess = (token, user) => {
    pendingAuthRef.current = { token, user };
    setErrorMsg(null);

    if (reduceMotion) {
      finishAuthTransition();
      return;
    }

    // Immediate green glow behind FZ monogram + form blur-out
    setAuthPhase('unlocking');

    // Measure current dialog & FZ logo rects for physical deformation + flight
    const startDialog = dialogRef.current?.getBoundingClientRect();
    const startLogo = brandImgRef.current?.getBoundingClientRect();

    if (fullPage && startDialog && startLogo) {
      const targetDialog = getMorphTargetRect(morphTarget);
      const targetLogo = getTopDockLogoRect();
      const targetScale = targetLogo.height / Math.max(1, startLogo.height);

      setDialogBox({
        start: {
          left: startDialog.left,
          top: startDialog.top,
          width: startDialog.width,
          height: startDialog.height,
          borderRadius: 24,
        },
        target: targetDialog,
      });

      setFlyingLogo({
        left: startLogo.left,
        top: startLogo.top,
        width: startLogo.width,
        dx: targetLogo.left - startLogo.left,
        dy: targetLogo.top - startLogo.top,
        scale: targetScale,
      });

      // Kick off overlapped card deformation & monogram flight on next paint
      window.setTimeout(() => {
        setAuthPhase('morphing');
        requestAnimationFrame(() => {
          requestAnimationFrame(() => {
            setIsExpanded(true);
            setFlyingActive(true);
          });
        });
      }, 110);

      // Total snappy transition ~660ms (green flash overlaps morph + flight)
      morphTimerRef.current = window.setTimeout(() => {
        finishAuthTransition();
      }, 660);
    } else {
      morphTimerRef.current = window.setTimeout(() => {
        finishAuthTransition();
      }, 360);
    }
  };

  const brandAuthState =
    authPhase === 'unlocking' || authPhase === 'morphing'
      ? 'unlocking'
      : authPhase === 'locking'
        ? 'locking'
        : errorMsg
          ? 'error'
          : 'idle';

  // ── OTP Handlers ────────────────────────────────────────────────────────────

  const handleSendOtp = async (e) => {
    e?.preventDefault();
    if (!email.trim() || !email.includes('@')) {
      setErrorMsg('Please enter a valid email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    setNeedsAccountPrompt(false);
    try {
      await nexusAuth.sendOtp(email.trim(), false, productName);
      setOtpSent(true);
      setCountdown(60);
      setSuccessMsg('6-digit code dispatched to your email.');
      setTimeout(() => otpRefs[0].current?.focus(), 200);
    } catch (err) {
      if (err.account_exists === false) {
        setNeedsAccountPrompt(true);
      }
      setErrorMsg(err.message || 'Failed to send verification code.');
    } finally {
      setLoading(false);
    }
  };

  const handleOtpChange = (index, val) => {
    const clean = val.replace(/\D/g, '');
    if (val.length > 1) {
      // Paste handling
      const pasteDigits = val.replace(/\D/g, '').slice(0, 6).split('');
      const next = [...otpDigits];
      pasteDigits.forEach((d, i) => { if (i < 6) next[i] = d; });
      setOtpDigits(next);
      if (pasteDigits.length === 6) verifyOtpCode(next.join(''));
      return;
    }

    const next = [...otpDigits];
    next[index] = clean;
    setOtpDigits(next);

    if (clean && index < 5) {
      otpRefs[index + 1].current?.focus();
    }
    if (next.every((d) => d !== '')) {
      verifyOtpCode(next.join(''));
    }
  };

  const handleOtpKeyDown = (index, e) => {
    if (e.key === 'Backspace' && !otpDigits[index] && index > 0) {
      otpRefs[index - 1].current?.focus();
    }
  };

  const verifyOtpCode = async (code) => {
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await nexusAuth.verifyOtp(email.trim(), code, 'Web Browser', productName);
      if (res.success && res.token) {
        handleAuthSuccess(res.token, res.user);
      }
    } catch (err) {
      setErrorMsg(err.message || 'Invalid or expired verification code.');
      setOtpDigits(['', '', '', '', '', '']);
      otpRefs[0].current?.focus();
    } finally {
      setLoading(false);
    }
  };

  // ── Magic Link Handler ──────────────────────────────────────────────────────

  const handleSendMagicLink = async (e) => {
    e.preventDefault();
    if (!email.trim() || !email.includes('@')) {
      setErrorMsg('Please enter a valid email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    setNeedsAccountPrompt(false);
    try {
      await nexusAuth.sendMagicLink(email.trim(), false, productName);
      setSuccessMsg('Magic link dispatched! Check your email inbox to sign in.');
      setCountdown(60);
    } catch (err) {
      if (err.account_exists === false) {
        setNeedsAccountPrompt(true);
      }
      setErrorMsg(err.message || 'Failed to dispatch magic link.');
    } finally {
      setLoading(false);
    }
  };

  // ── Password Login Handler ──────────────────────────────────────────────────

  const handlePasswordLogin = async (e) => {
    e.preventDefault();
    if (!identifier.trim() || !password) {
      setErrorMsg('Please enter your email/username and password.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await nexusAuth.login(identifier.trim(), password, 'Web Browser', productName);
      if (res.success && res.token) {
        handleAuthSuccess(res.token, res.user);
      }
    } catch (err) {
      setErrorMsg(err.message || 'Invalid username/email or password.');
    } finally {
      setLoading(false);
    }
  };

  const handleSignUp = async (e) => {
    e.preventDefault();
    if (!fullName.trim() || !email.trim() || !email.includes('@')) {
      setErrorMsg('Please enter your name and a valid email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await nexusAuth.register(email.trim(), fullName.trim(), password || null);
      if (res.success && res.token) {
        handleAuthSuccess(res.token, res.user);
      }
    } catch (err) {
      setErrorMsg(err.message || 'Could not create Nexus account.');
    } finally {
      setLoading(false);
    }
  };

  const handleRequestResetLink = async (e) => {
    e.preventDefault();
    if (!recoveryIdentifier.trim() || !recoveryIdentifier.includes('@')) {
      setErrorMsg('Please enter your account email address.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      await nexusAuth.requestPasswordReset(recoveryIdentifier.trim(), productName);
      setSuccessMsg('Password reset link sent! Check your email to set a new password.');
    } catch (err) {
      setErrorMsg(err.message || 'Failed to send password reset link.');
    } finally {
      setLoading(false);
    }
  };

  // ── Security Question Recovery ──────────────────────────────────────────────

  const handleSecurityRecovery = async (e) => {
    e.preventDefault();
    if (!recoveryIdentifier.trim() || !securityAnswer.trim()) {
      setErrorMsg('Please provide your username/email and answer.');
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const res = await nexusAuth.recoverWithSecurityQuestion(
        recoveryIdentifier.trim(),
        securityAnswer.trim(),
        newPassword.trim() || null
      );
      if (res.success && res.token) {
        handleAuthSuccess(res.token, res.user);
      }
    } catch (err) {
      setErrorMsg(err.message || 'Verification failed. Please check your answer.');
    } finally {
      setLoading(false);
    }
  };

  // ── Legacy PIN Fallback (During Migration) ───────────────────────────────────

  const handleLegacyPinChange = async (index, val) => {
    const clean = val.replace(/\D/g, '');
    const next = [...pinDigits];
    next[index] = clean;
    setPinDigits(next);

    if (clean && index < 3) {
      pinRefs[index + 1].current?.focus();
    }
    if (next.every((d) => d !== '')) {
      const pinCode = next.join('');
      setLoading(true);
      try {
        const res = await fetch('/api/verify-pin', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ pin: pinCode })
        });
        const data = await res.json();
        if (data && data.success) {
          localStorage.setItem('faizal_admin_pin', pinCode);
          handleAuthSuccess(data.token || null, { full_name: 'Administrator' });
        } else {
          setErrorMsg('Invalid legacy PIN.');
          setPinDigits(['', '', '', '']);
          pinRefs[0].current?.focus();
        }
      } catch (_) {
        setErrorMsg('Verification error.');
      } finally {
        setLoading(false);
      }
    }
  };

  return (
    <>
      <AnimatePresence>
        <motion.div
          key="nexus-auth-surface"
          className={`nexus-auth-surface nexus-auth-surface--${fullPage ? 'page' : 'dialog'}`}
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reduceMotion ? 0 : 0.3 }}
          onMouseDown={(event) => {
            if (!fullPage && event.target === event.currentTarget) onClose?.();
          }}
        >
          <motion.div
            ref={dialogRef}
            layout={!reduceMotion && authPhase !== 'morphing'}
            initial={{ opacity: 0, scale: 0.97, y: 12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.98, y: 8 }}
            transition={{ layout: { duration: reduceMotion ? 0 : 0.42, ease: [0.16, 1, 0.3, 1] }, duration: reduceMotion ? 0 : 0.28 }}
            style={
              authPhase === 'morphing' && dialogBox
                ? {
                    left: `${(isExpanded ? dialogBox.target : dialogBox.start).left}px`,
                    top: `${(isExpanded ? dialogBox.target : dialogBox.start).top}px`,
                    width: `${(isExpanded ? dialogBox.target : dialogBox.start).width}px`,
                    height: `${(isExpanded ? dialogBox.target : dialogBox.start).height}px`,
                    borderRadius: `${(isExpanded ? dialogBox.target : dialogBox.start).borderRadius}px`,
                  }
                : undefined
            }
            className={`nexus-auth-dialog${fullPage ? ' nexus-auth-dialog--page' : ''}${fullPage && !introReady ? ' is-intro' : ''}${authPhase === 'morphing' ? ' nexus-auth-dialog--morphing' : ''}${isExpanded ? ' is-expanded' : ''}`}
          >
            {authPhase === 'morphing' && fullPage && <MorphSkeleton target={morphTarget} />}

            <motion.div
              layout={!reduceMotion && authPhase !== 'morphing'}
              data-auth-state={brandAuthState}
              className={`nexus-auth-brand${fullPage && !introReady ? ' nexus-auth-brand--intro' : ''}${!fullPage ? ' nexus-auth-brand--dialog' : ''}${authPhase === 'morphing' ? ' opacity-0 pointer-events-none' : ''}`}
              transition={{ layout: { duration: reduceMotion ? 0 : 0.42, ease: [0.16, 1, 0.3, 1] } }}
            >
              <motion.img
                ref={brandImgRef}
                layout={!reduceMotion && authPhase !== 'morphing'}
                src={fzMonogram}
                alt="FZ monogram"
                className={flyingLogo ? 'is-flying-source' : undefined}
              />
              {introReady && authPhase !== 'morphing' && (
                <motion.span initial={{ opacity: 0 }} animate={{ opacity: 1 }}>
                  {authPhase === 'locking'
                    ? 'SIGNED OUT'
                    : authPhase === 'unlocking'
                      ? 'ACCESS GRANTED'
                      : 'NEXUS'}
                </motion.span>
              )}
            </motion.div>

            {(!fullPage || introReady) && (
              <motion.div
                className={`nexus-auth-form${authPhase === 'unlocking' || authPhase === 'morphing' ? ' animate-login-exit' : ''}`}
                initial={fullPage && !reduceMotion ? { opacity: 0, y: 16 } : false}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: reduceMotion ? 0 : 0.3, delay: fullPage && !reduceMotion ? 0.05 : 0 }}
              >
                <div className="flex items-center justify-between mb-6">
            <div className="flex items-center gap-3">
              <h2 className="text-lg font-bold tracking-tight text-white">
                {activeTab === 'otp'
                  ? 'Email OTP'
                  : activeTab === 'signup'
                    ? 'Create account'
                    : activeTab === 'forgot' || activeTab === 'recovery'
                      ? 'Reset password'
                      : 'Sign in'}
              </h2>
            </div>
            {!fullPage && (
              <button
                onClick={onClose}
                aria-label="Close sign-in"
                className="text-neutral-500 hover:text-white p-1 rounded-lg transition-colors text-sm"
              >
                ✕
              </button>
            )}
          </div>

          {/* Notifications */}
          {errorMsg && (
            <div className="mb-4 p-3 bg-red-950/50 border border-red-500/40 rounded-xl text-xs text-red-200 space-y-2">
              <div>{errorMsg}</div>
              {needsAccountPrompt && (
                <button
                  type="button"
                  onClick={() => {
                    setNeedsAccountPrompt(false);
                    setErrorMsg(null);
                    setActiveTab('signup');
                  }}
                  className="px-3 py-1.5 rounded-lg bg-[#89ff00] text-black font-semibold text-xs hover:bg-[#7ce600] transition-colors"
                >
                  Create Nexus Account →
                </button>
              )}
            </div>
          )}
          {successMsg && (
            <div className="mb-4 p-3 bg-emerald-950/50 border border-emerald-500/40 rounded-xl text-xs text-emerald-200">
              {successMsg}
            </div>
          )}

          {/* TAB 1: 6-DIGIT EMAIL OTP */}
          {activeTab === 'otp' && (
            <div>
              {!otpSent ? (
                <form onSubmit={handleSendOtp} className="space-y-4">
                  <p className="text-xs text-neutral-400 leading-relaxed">
                    Enter your email to receive a 6-digit code.
                  </p>
                  <div>
                    <label className="block text-xs font-medium text-neutral-300 mb-1.5">Email Address</label>
                    <input
                      type="email"
                      value={email}
                      onChange={(e) => setEmail(e.target.value)}
                      placeholder="Email address"
                      required
                      className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00] transition-colors"
                    />
                  </div>
                  <button
                    type="submit"
                    disabled={loading}
                    className="nexus-auth-submit w-full"
                  >
                    {loading ? 'Dispatching Code...' : 'Send Verification Code →'}
                  </button>
                  <button
                    type="button"
                    onClick={() => setActiveTab('password')}
                    className="w-full text-center text-xs text-neutral-400 hover:text-white pt-1"
                  >
                    Use Password instead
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
                        ref={otpRefs[i]}
                        type="text"
                        inputMode="numeric"
                        maxLength={1}
                        value={digit}
                        onChange={(e) => handleOtpChange(i, e.target.value)}
                        onKeyDown={(e) => handleOtpKeyDown(i, e)}
                        className="w-11 h-12 text-center text-xl font-bold bg-neutral-900 border border-white/15 rounded-xl text-[#89ff00] focus:border-[#89ff00] focus:outline-none transition-all"
                      />
                    ))}
                  </div>
                  <div className="flex justify-between items-center text-xs text-neutral-500 pt-2">
                    <button
                      type="button"
                      onClick={() => setOtpSent(false)}
                      className="hover:text-white transition-colors"
                    >
                      Change Email
                    </button>
                    <button
                      type="button"
                      disabled={countdown > 0 || loading}
                      onClick={handleSendOtp}
                      className="text-[#89ff00] hover:underline disabled:opacity-40"
                    >
                      {countdown > 0 ? `Resend in ${countdown}s` : 'Resend Code'}
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}

          {/* TAB 1: PASSWORD LOGIN (DEFAULT) */}
          {activeTab === 'password' && (
            <form onSubmit={handlePasswordLogin} className="space-y-4">
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Username or Email</label>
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
                      if (identifier.includes('@')) setRecoveryIdentifier(identifier.trim());
                      setActiveTab('forgot');
                    }}
                    className="text-xs text-neutral-400 hover:text-white hover:underline"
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
              <button
                type="submit"
                disabled={loading}
                className="nexus-auth-submit w-full"
              >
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
                className="w-full py-2.5 bg-white/5 hover:bg-white/10 border border-white/10 text-white font-medium text-sm rounded-xl transition-all"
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
                  className="text-xs text-neutral-400 hover:text-white transition-colors"
                >
                  New here? <span className="text-[#55ff00] font-semibold">Create an account</span>
                </button>
              </div>
            </form>
          )}

          {/* TAB 3B: CREATE ACCOUNT / ONBOARDING */}
          {activeTab === 'signup' && (
            <form onSubmit={handleSignUp} className="space-y-4">
              <div className="flex justify-between items-center">
                <h3 className="text-xs font-bold uppercase tracking-wider text-[#55ff00]">Create Account</h3>
                <button
                  type="button"
                  onClick={() => setActiveTab('password')}
                  className="text-xs text-neutral-500 hover:text-white"
                >
                  Back to Sign In
                </button>
              </div>
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Full Name</label>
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
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Email Address</label>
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
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Password (Optional for Passwordless)</label>
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="At least 8 characters"
                  className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#89ff00]"
                />
              </div>
              <button
                type="submit"
                disabled={loading}
                className="nexus-auth-submit w-full"
              >
                {loading ? 'Creating Account...' : 'Create Nexus Account →'}
              </button>
            </form>
          )}

          {/* TAB 4A: LINK-BASED PASSWORD RESET */}
          {activeTab === 'forgot' && (
            <form onSubmit={handleRequestResetLink} className="space-y-4">
              <div className="flex justify-between items-center">
                <h3 className="text-xs font-bold uppercase tracking-wider text-neutral-300">Reset Password via Email</h3>
                <button
                  type="button"
                  onClick={() => setActiveTab('password')}
                  className="text-xs text-neutral-500 hover:text-white"
                >
                  Back to Login
                </button>
              </div>
              <p className="text-xs text-neutral-400 leading-relaxed">
                We'll email you a password reset link.
              </p>
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Account Email</label>
                <input
                  type="email"
                  value={recoveryIdentifier}
                  onChange={(e) => setRecoveryIdentifier(e.target.value)}
                  placeholder="Email address"
                  required
                  className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-[#00e5ff]"
                />
              </div>
              <button
                type="submit"
                disabled={loading}
                className="nexus-auth-submit w-full"
              >
                {loading ? 'Sending Reset Link...' : 'Send Password Reset Link →'}
              </button>
              <button
                type="button"
                onClick={() => setActiveTab('recovery')}
                className="w-full text-center text-xs text-neutral-400 hover:text-white pt-1"
              >
                Use Security Question Instead
              </button>
            </form>
          )}

          {/* TAB 4B: RECOVERY VIA SECURITY QUESTION */}
          {activeTab === 'recovery' && (
            <form onSubmit={handleSecurityRecovery} className="space-y-4">
              <div className="flex justify-between items-center">
                <h3 className="text-xs font-bold uppercase tracking-wider text-neutral-300">Account Recovery</h3>
                <button
                  type="button"
                  onClick={() => setActiveTab('password')}
                  className="text-xs text-neutral-500 hover:text-white"
                >
                  Back to Login
                </button>
              </div>
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Username or Email</label>
                <input
                  type="text"
                  value={recoveryIdentifier}
                  onChange={(e) => setRecoveryIdentifier(e.target.value)}
                  placeholder="Email or username"
                  required
                  className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-purple-400"
                />
              </div>
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">Security Question Answer</label>
                <input
                  type="text"
                  value={securityAnswer}
                  onChange={(e) => setSecurityAnswer(e.target.value)}
                  placeholder="Your configured security answer"
                  required
                  className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-purple-400"
                />
              </div>
              <div>
                <label className="block text-xs font-medium text-neutral-300 mb-1.5">New Password (Optional)</label>
                <input
                  type="password"
                  value={newPassword}
                  onChange={(e) => setNewPassword(e.target.value)}
                  placeholder="At least 8 characters"
                  className="w-full px-3.5 py-2.5 bg-neutral-900 border border-white/10 rounded-xl text-sm text-white focus:outline-none focus:border-purple-400"
                />
              </div>
              <button
                type="submit"
                disabled={loading}
                className="nexus-auth-submit w-full"
              >
                {loading ? 'Verifying...' : 'Recover Account →'}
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
                onClick={() => {
                  setErrorMsg('Google sign-in is unavailable here.');
                }}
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
                onClick={() => {
                  setErrorMsg('Meta sign-in is unavailable here.');
                }}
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
      {flyingLogo && (
        <img
          src={fzMonogram}
          alt=""
          aria-hidden="true"
          className="nexus-auth-flying-logo"
          style={{
            left: `${flyingLogo.left}px`,
            top: `${flyingLogo.top}px`,
            width: `${flyingLogo.width}px`,
            transform: flyingActive
              ? `translate3d(${flyingLogo.dx}px, ${flyingLogo.dy}px, 0) scale(${flyingLogo.scale})`
              : 'translate3d(0, 0, 0) scale(1)',
          }}
        />
      )}
    </>
  );
}
