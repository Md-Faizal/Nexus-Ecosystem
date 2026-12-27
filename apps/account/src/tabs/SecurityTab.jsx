import React, { useEffect, useState } from 'react';
import {
  Check,
  Copy,
  Eye,
  EyeOff,
  Fingerprint,
  KeyRound,
  Lock,
  Mail,
  Shield,
  Trash2,
  X,
} from 'lucide-react';
import { nexusAuth } from '@nexus/auth';
import {
  ConfirmButton,
  EmptyState,
  SectionError,
  StatusPill,
  formatDate,
  parseScopes,
} from '../components/ui';

const AVAILABLE_SCOPES = [
  { id: '*', label: 'Full access (*)' },
  { id: 'profile:read', label: 'Profile read' },
  { id: 'apps:read', label: 'Apps read' },
  { id: 'sessions:read', label: 'Sessions read' },
];

export function SecurityTab({
  user,
  tokens,
  error,
  advanced,
  busyAction,
  requestJson,
  onNotify,
  onReload,
  onCopy,
  onRevokeToken,
}) {
  // Password reset
  const [sendingReset, setSendingReset] = useState(false);

  // PIN management
  const [showPinForm, setShowPinForm] = useState(false);
  const [pinMode, setPinMode] = useState('set'); // 'set' | 'remove'
  const [pinValue, setPinValue] = useState('');
  const [pinVerifyMethod, setPinVerifyMethod] = useState('password'); // 'password' | 'security_answer' | 'otp_code'
  const [pinVerifySecret, setPinVerifySecret] = useState('');
  const [sendingOtp, setSendingOtp] = useState(false);
  const [savingPin, setSavingPin] = useState(false);

  // Security question
  const [showQuestionForm, setShowQuestionForm] = useState(false);
  const [questions, setQuestions] = useState([]);
  const [questionKey, setQuestionKey] = useState('');
  const [questionAnswer, setQuestionAnswer] = useState('');
  const [savingQuestion, setSavingQuestion] = useState(false);

  // Personal access tokens
  const [showTokenForm, setShowTokenForm] = useState(false);
  const [tokenName, setTokenName] = useState('');
  const [tokenExpiry, setTokenExpiry] = useState('90');
  const [tokenScopes, setTokenScopes] = useState(['*']);
  const [createdToken, setCreatedToken] = useState(null);
  const [creatingToken, setCreatingToken] = useState(false);
  const [revealedTokens, setRevealedTokens] = useState({});
  const [revealingId, setRevealingId] = useState('');

  // Passkeys (WebAuthn)
  const [passkeys, setPasskeys] = useState([]);
  const [passkeysLoading, setPasskeysLoading] = useState(false);
  const [showPasskeyForm, setShowPasskeyForm] = useState(false);
  const [passkeyName, setPasskeyName] = useState('');
  const [addingPasskey, setAddingPasskey] = useState(false);

  const loadPasskeys = async () => {
    setPasskeysLoading(true);
    try {
      const res = await nexusAuth.listPasskeys();
      if (res.success) setPasskeys(res.credentials || []);
    } catch {
      // silent if unavailable
    } finally {
      setPasskeysLoading(false);
    }
  };

  useEffect(() => {
    loadPasskeys();
  }, []);

  const handleAddPasskey = async (e) => {
    e.preventDefault();
    setAddingPasskey(true);
    try {
      await nexusAuth.registerPasskey(passkeyName.trim() || 'Passkey');
      setPasskeyName('');
      setShowPasskeyForm(false);
      onNotify('success', 'Passkey registered.');
      await loadPasskeys();
    } catch (err) {
      onNotify('error', err.message || 'Passkey registration failed.');
    } finally {
      setAddingPasskey(false);
    }
  };

  const handleRemovePasskey = async (cred) => {
    try {
      await nexusAuth.deletePasskey(cred.credential_id || cred.id);
      onNotify('success', `Removed passkey "${cred.device_name}".`);
      await loadPasskeys();
    } catch (err) {
      onNotify('error', err.message || 'Could not remove passkey.');
    }
  };

  const toggleRevealToken = async (tokenId) => {
    if (revealedTokens[tokenId]) {
      setRevealedTokens((prev) => {
        const next = { ...prev };
        delete next[tokenId];
        return next;
      });
      return;
    }
    setRevealingId(tokenId);
    try {
      const res = await requestJson(`/api/auth/tokens/${encodeURIComponent(tokenId)}/reveal`);
      if (res.token) {
        setRevealedTokens((prev) => ({ ...prev, [tokenId]: res.token }));
      }
    } catch (err) {
      onNotify('error', err.message || 'Could not reveal token.');
    } finally {
      setRevealingId('');
    }
  };

  useEffect(() => {
    if (!showQuestionForm || questions.length > 0) return;
    requestJson('/api/auth/security-questions')
      .then((res) => {
        const list = (res.questions || []).map((q) =>
          typeof q === 'string'
            ? { key: q, label: q }
            : { key: q.key || q.id || '', label: q.label || q.question || q.text || q.key }
        );
        setQuestions(list);
        if (list[0]?.key) setQuestionKey(list[0].key);
      })
      .catch((err) => onNotify('error', err.message || 'Unable to load security questions.'));
  }, [showQuestionForm, questions.length, requestJson, onNotify]);

  const sendPasswordReset = async () => {
    if (!user?.email) return;
    setSendingReset(true);
    try {
      await requestJson('/api/auth/password-reset/request', {
        method: 'POST',
        body: JSON.stringify({ email: user.email }),
      });
      onNotify('success', `Password reset link sent to ${user.email}.`);
    } catch (err) {
      onNotify('error', err.message || 'Could not send reset link.');
    } finally {
      setSendingReset(false);
    }
  };

  const sendOtpForPin = async () => {
    if (!user?.email) return;
    setSendingOtp(true);
    try {
      await requestJson('/api/auth/otp/send', {
        method: 'POST',
        body: JSON.stringify({ email: user.email }),
      });
      onNotify('success', `Verification code sent to ${user.email}.`);
    } catch (err) {
      onNotify('error', err.message || 'Could not send verification code.');
    } finally {
      setSendingOtp(false);
    }
  };

  const submitPin = async (e) => {
    e.preventDefault();
    if (pinMode === 'set' && !/^\d{4}$/.test(pinValue.trim())) {
      onNotify('error', 'PIN must be exactly 4 digits.');
      return;
    }
    setSavingPin(true);
    try {
      if (!user.has_pin) {
        await requestJson('/api/auth/pin/setup', {
          method: 'POST',
          body: JSON.stringify({ pin: pinValue.trim() }),
        });
      } else {
        const body =
          pinMode === 'remove'
            ? { remove: true }
            : { new_pin: pinValue.trim() };
        if (pinVerifySecret.trim()) {
          body[pinVerifyMethod] = pinVerifySecret.trim();
        }
        await requestJson('/api/auth/pin/update', {
          method: 'POST',
          body: JSON.stringify(body),
        });
      }
      setPinValue('');
      setPinVerifySecret('');
      setShowPinForm(false);
      onNotify(
        'success',
        pinMode === 'remove'
          ? 'Security PIN removed.'
          : user.has_pin
          ? 'Security PIN updated.'
          : 'Security PIN enabled.'
      );
      await onReload();
    } catch (err) {
      onNotify('error', err.message || 'PIN update failed.');
    } finally {
      setSavingPin(false);
    }
  };

  const submitQuestion = async (e) => {
    e.preventDefault();
    if (!questionKey || questionAnswer.trim().length < 2) {
      onNotify('error', 'Select a question and enter an answer.');
      return;
    }
    setSavingQuestion(true);
    try {
      await requestJson('/api/auth/security-questions/setup', {
        method: 'POST',
        body: JSON.stringify({ question_key: questionKey, answer: questionAnswer.trim() }),
      });
      setQuestionAnswer('');
      setShowQuestionForm(false);
      onNotify('success', 'Recovery question saved.');
      await onReload();
    } catch (err) {
      onNotify('error', err.message || 'Could not save recovery question.');
    } finally {
      setSavingQuestion(false);
    }
  };

  const toggleScope = (scopeId) => {
    if (scopeId === '*') {
      setTokenScopes(['*']);
      return;
    }
    setTokenScopes((prev) => {
      const cleaned = prev.filter((s) => s !== '*');
      return cleaned.includes(scopeId)
        ? cleaned.filter((s) => s !== scopeId)
        : [...cleaned, scopeId];
    });
  };

  const createToken = async (e) => {
    e.preventDefault();
    const name = tokenName.trim();
    if (!name) {
      onNotify('error', 'Enter a name for this token.');
      return;
    }
    setCreatingToken(true);
    try {
      const res = await requestJson('/api/auth/tokens', {
        method: 'POST',
        body: JSON.stringify({
          name,
          scopes: tokenScopes.length > 0 ? tokenScopes : ['*'],
          ...(tokenExpiry ? { expires_in_days: Number(tokenExpiry) } : {}),
        }),
      });
      setCreatedToken(res);
      setTokenName('');
      setShowTokenForm(false);
      onNotify(
        'success',
        res.message || 'Token created. Copy it now.'
      );
      await onReload({ silent: true });
    } catch (err) {
      onNotify('error', err.message || 'Token creation failed.');
    } finally {
      setCreatingToken(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Sign-in & Recovery */}
      <section className="squircle-surface p-3 sm:p-4">
        <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
          How you sign in &amp; recover access
        </div>

        <div className="divide-y divide-white/[0.06]">
          {/* Password */}
          <div className="px-2 py-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
            <div className="flex items-center gap-3 min-w-0">
              <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                <Lock className="w-4 h-4" />
              </span>
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="text-sm font-semibold text-white">Password</span>
                  <StatusPill enabled={user.has_password} onLabel="SET" offLabel="MISSING" />
                </div>
                <p className="text-xs text-slate-400">
                  {user.has_password
                    ? 'Password sign-in is active for this account.'
                    : 'Send a reset link to set your account password.'}
                </p>
              </div>
            </div>
            <button
              type="button"
              disabled={sendingReset}
              onClick={sendPasswordReset}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer shrink-0 disabled:opacity-50"
            >
              <Mail className="w-3.5 h-3.5 text-[#89ff00]" />
              {sendingReset ? 'Sending…' : 'Send reset link'}
            </button>
          </div>

          {/* 4-Digit Security PIN */}
          <div className="px-2 py-4 space-y-3">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                  <Fingerprint className="w-4 h-4" />
                </span>
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="text-sm font-semibold text-white">Security PIN</span>
                    <StatusPill enabled={user.has_pin} onLabel="ENABLED" offLabel="NOT SET" />
                  </div>
                  <p className="text-xs text-slate-400">
                    Synced 4-digit PIN for quick verification across Nexus apps.
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={() => {
                    setPinMode('set');
                    setShowPinForm((v) => !v || pinMode === 'remove');
                  }}
                  className="liquid-glass-pill px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
                >
                  {showPinForm && pinMode === 'set'
                    ? 'Cancel'
                    : user.has_pin
                    ? 'Change PIN'
                    : 'Set PIN'}
                </button>
                {user.has_pin && (
                  <button
                    type="button"
                    onClick={() => {
                      setPinMode('remove');
                      setShowPinForm((v) => !v || pinMode === 'set');
                    }}
                    className="px-3 py-1.5 rounded-full text-xs font-medium border border-rose-500/25 text-rose-300 hover:bg-rose-500/10 transition cursor-pointer"
                  >
                    {showPinForm && pinMode === 'remove' ? 'Cancel' : 'Remove'}
                  </button>
                )}
              </div>
            </div>

            {showPinForm && (
              <form
                onSubmit={submitPin}
                className="rounded-2xl bg-black/35 border border-white/[0.07] p-4 grid grid-cols-1 sm:grid-cols-2 gap-3"
              >
                {pinMode === 'set' && (
                  <label className="space-y-1 text-xs text-slate-400">
                    <span>{user.has_pin ? 'New 4-digit PIN' : '4-digit PIN'}</span>
                    <input
                      type="password"
                      inputMode="numeric"
                      maxLength={4}
                      required
                      value={pinValue}
                      onChange={(e) => setPinValue(e.target.value.replace(/\D/g, '').slice(0, 4))}
                      placeholder="••••"
                      className="w-full px-3 py-2 rounded-xl bg-black/40 border border-white/[0.1] text-sm text-white focus:outline-none focus:border-[#89ff00]/50"
                    />
                  </label>
                )}

                {user.has_pin && (
                  <>
                    <label className="space-y-1 text-xs text-slate-400">
                      <span>Verify identity with</span>
                      <select
                        value={pinVerifyMethod}
                        onChange={(e) => {
                          setPinVerifyMethod(e.target.value);
                          setPinVerifySecret('');
                        }}
                        className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-white/[0.1] text-xs text-white focus:outline-none focus:border-[#89ff00]/50"
                      >
                        <option value="password">Account password</option>
                        <option value="security_answer">Recovery answer</option>
                        <option value="otp_code">Email OTP code</option>
                      </select>
                    </label>
                    <label className="space-y-1 text-xs text-slate-400 sm:col-span-2">
                      <span>
                        {pinVerifyMethod === 'password'
                          ? 'Password'
                          : pinVerifyMethod === 'security_answer'
                          ? 'Recovery question answer'
                          : '6-digit email OTP code'}
                      </span>
                      <div className="flex gap-2">
                        <input
                          type={pinVerifyMethod === 'password' ? 'password' : 'text'}
                          required
                          value={pinVerifySecret}
                          onChange={(e) => setPinVerifySecret(e.target.value)}
                          placeholder={
                            pinVerifyMethod === 'otp_code' ? 'Enter code from email' : 'Enter value'
                          }
                          className="flex-1 px-3 py-2 rounded-xl bg-black/40 border border-white/[0.1] text-sm text-white focus:outline-none focus:border-[#89ff00]/50"
                        />
                        {pinVerifyMethod === 'otp_code' && (
                          <button
                            type="button"
                            disabled={sendingOtp}
                            onClick={sendOtpForPin}
                            className="liquid-glass-pill px-3.5 py-2 rounded-xl text-xs font-medium text-slate-200 cursor-pointer shrink-0 disabled:opacity-50"
                          >
                            {sendingOtp ? 'Sending…' : 'Send code'}
                          </button>
                        )}
                      </div>
                    </label>
                  </>
                )}

                <div className="sm:col-span-2">
                  <button
                    type="submit"
                    disabled={savingPin}
                    className={`px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer disabled:opacity-50 ${
                      pinMode === 'remove'
                        ? 'bg-rose-500 text-white hover:bg-rose-600'
                        : 'bg-[#89ff00] text-[#06080b] hover:bg-[#9eff2c]'
                    }`}
                  >
                    {savingPin
                      ? 'Saving…'
                      : pinMode === 'remove'
                      ? 'Remove PIN'
                      : 'Save PIN'}
                  </button>
                </div>
              </form>
            )}
          </div>

          {/* Recovery Question */}
          <div className="px-2 py-4 space-y-3">
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
              <div className="flex items-center gap-3 min-w-0">
                <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                  <Shield className="w-4 h-4" />
                </span>
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="text-sm font-semibold text-white">Recovery question</span>
                    <StatusPill
                      enabled={user.has_security_question}
                      onLabel="SET"
                      offLabel="NOT SET"
                    />
                  </div>
                  <p className="text-xs text-slate-400">
                    Used to verify identity during account recovery or PIN changes.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setShowQuestionForm((v) => !v)}
                className="liquid-glass-pill px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer shrink-0"
              >
                {showQuestionForm
                  ? 'Cancel'
                  : user.has_security_question
                  ? 'Update'
                  : 'Set up'}
              </button>
            </div>

            {showQuestionForm && (
              <form
                onSubmit={submitQuestion}
                className="rounded-2xl bg-black/35 border border-white/[0.07] p-4 grid grid-cols-1 sm:grid-cols-2 gap-3"
              >
                <label className="space-y-1 text-xs text-slate-400">
                  <span>Question</span>
                  <select
                    required
                    value={questionKey}
                    onChange={(e) => setQuestionKey(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-white/[0.1] text-xs text-white focus:outline-none focus:border-[#89ff00]/50"
                  >
                    {questions.length === 0 && <option value="">Loading…</option>}
                    {questions.map((q) => (
                      <option key={q.key} value={q.key}>
                        {q.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="space-y-1 text-xs text-slate-400">
                  <span>Answer</span>
                  <input
                    required
                    minLength={2}
                    value={questionAnswer}
                    onChange={(e) => setQuestionAnswer(e.target.value)}
                    placeholder="Your answer"
                    className="w-full px-3 py-2 rounded-xl bg-black/40 border border-white/[0.1] text-sm text-white focus:outline-none focus:border-[#89ff00]/50"
                  />
                </label>
                <div className="sm:col-span-2">
                  <button
                    type="submit"
                    disabled={savingQuestion || !questionKey}
                    className="px-4 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
                  >
                    {savingQuestion ? 'Saving…' : 'Save question'}
                  </button>
                </div>
              </form>
            )}
          </div>
        </div>
      </section>

      {/* Personal Access Tokens */}
      <section className="squircle-surface p-3 sm:p-4 space-y-3">
        <div className="flex items-center justify-between gap-2 px-2 pb-2 border-b border-white/[0.06]">
          <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Personal access tokens ({tokens.length})
          </h2>
          <button
            type="button"
            onClick={() => setShowTokenForm((v) => !v)}
            className="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer"
          >
            {showTokenForm ? 'Cancel' : 'New token'}
          </button>
        </div>

        {showTokenForm && (
          <form
            onSubmit={createToken}
            className="rounded-2xl bg-black/35 border border-white/[0.07] p-4 grid grid-cols-1 sm:grid-cols-2 gap-3"
          >
            <label className="space-y-1 text-xs text-slate-400">
              <span>Token name</span>
              <input
                required
                maxLength={80}
                value={tokenName}
                onChange={(e) => setTokenName(e.target.value)}
                placeholder="CLI, automation, or script"
                className="w-full px-3 py-2 rounded-xl bg-black/40 border border-white/[0.1] text-sm text-white focus:outline-none focus:border-[#89ff00]/50"
              />
            </label>
            <label className="space-y-1 text-xs text-slate-400">
              <span>Expiration</span>
              <select
                value={tokenExpiry}
                onChange={(e) => setTokenExpiry(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-white/[0.1] text-xs text-white focus:outline-none focus:border-[#89ff00]/50"
              >
                <option value="30">30 days</option>
                <option value="90">90 days</option>
                <option value="365">1 year</option>
                <option value="">No expiration</option>
              </select>
            </label>
            <div className="sm:col-span-2 space-y-1.5">
              <span className="text-xs text-slate-400">Scopes</span>
              <div className="flex flex-wrap gap-1.5">
                {AVAILABLE_SCOPES.map((sc) => {
                  const selected = tokenScopes.includes(sc.id);
                  return (
                    <button
                      key={sc.id}
                      type="button"
                      onClick={() => toggleScope(sc.id)}
                      className={`inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-[11px] font-mono-code border transition cursor-pointer ${
                        selected
                          ? 'bg-[#89ff00]/15 border-[#89ff00]/35 text-[#89ff00]'
                          : 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:text-white'
                      }`}
                    >
                      {selected && <Check className="w-3 h-3" />}
                      {sc.label}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="sm:col-span-2">
              <button
                type="submit"
                disabled={creatingToken}
                className="px-4 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
              >
                {creatingToken ? 'Creating…' : 'Create token'}
              </button>
            </div>
          </form>
        )}

        {createdToken?.token && (
          <div className="rounded-2xl bg-black/40 border border-[#89ff00]/35 p-4 space-y-2.5">
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-white">Copy your new token now</h3>
                <p className="text-xs text-slate-400">This secret is shown only once.</p>
              </div>
              <button
                type="button"
                onClick={() => setCreatedToken(null)}
                aria-label="Dismiss token"
                className="liquid-glass-circle h-8 w-8 text-slate-300 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
            <code className="block w-full p-3 rounded-xl bg-black/50 border border-white/[0.08] text-xs font-mono-code text-[#89ff00] break-all">
              {createdToken.token}
            </code>
            <button
              type="button"
              onClick={() => onCopy(createdToken.token, 'Access token copied')}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5 text-[#89ff00]" />
              Copy token
            </button>
          </div>
        )}

        <SectionError message={error} onRetry={onReload} />

        {!error && tokens.length === 0 ? (
          <EmptyState
            icon={KeyRound}
            title="No personal access tokens"
            description="Create a scoped token for CLIs, scripts, or CI workflows."
          />
        ) : (
          <div className="divide-y divide-white/[0.06]">
            {tokens.map((token) => (
              <article
                key={token.id}
                className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
              >
                <div className="flex items-start gap-3 min-w-0">
                  <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                    <KeyRound className="w-4 h-4" />
                  </span>
                  <div className="min-w-0 space-y-0.5">
                    <div className="text-sm font-semibold text-white truncate">{token.name}</div>
                    {revealedTokens[token.id] ? (
                      <div className="flex flex-wrap items-center gap-2 pt-0.5">
                        <code className="px-2 py-1 rounded-lg bg-black/50 border border-[#89ff00]/35 text-[11px] font-mono-code text-[#89ff00] break-all">
                          {revealedTokens[token.id]}
                        </code>
                        <button
                          type="button"
                          onClick={() => onCopy(revealedTokens[token.id], 'Access token copied')}
                          className="liquid-glass-pill inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-[11px] font-medium text-slate-200 cursor-pointer"
                        >
                          <Copy className="w-3 h-3 text-[#89ff00]" />
                          Copy
                        </button>
                      </div>
                    ) : (
                      <div className="text-xs font-mono-code text-slate-400 truncate">
                        {token.prefix}•••••• · {parseScopes(token.scopes).join(', ')}
                      </div>
                    )}
                    <div className="flex flex-wrap items-center gap-x-3 text-[11px] font-mono-code text-slate-500">
                      <span>Created {formatDate(token.created_at)}</span>
                      <span>
                        {token.last_used_at
                          ? `Last used ${formatDate(token.last_used_at)}`
                          : 'Never used'}
                      </span>
                      {token.expires_at && <span>Expires {formatDate(token.expires_at)}</span>}
                      {advanced && <span className="text-slate-600">{token.id}</span>}
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-2 shrink-0">
                  {token.can_reveal && (
                    <button
                      type="button"
                      disabled={revealingId === token.id}
                      onClick={() => toggleRevealToken(token.id)}
                      title={revealedTokens[token.id] ? 'Hide token' : 'View token'}
                      aria-label={revealedTokens[token.id] ? 'Hide token' : 'View token'}
                      className="liquid-glass-circle h-8 w-8 text-slate-300 hover:text-[#89ff00] cursor-pointer disabled:opacity-50"
                    >
                      {revealedTokens[token.id] ? (
                        <EyeOff className="w-3.5 h-3.5" />
                      ) : (
                        <Eye className="w-3.5 h-3.5" />
                      )}
                    </button>
                  )}
                  <ConfirmButton
                    label="Revoke"
                    confirmLabel="Revoke"
                    icon={Trash2}
                    disabled={Boolean(busyAction)}
                    onConfirm={() => onRevokeToken(token)}
                  />
                </div>
              </article>
            ))}
          </div>
        )}
      </section>

      {/* Passkeys (WebAuthn) */}
      <section className="squircle-surface p-3 sm:p-4 space-y-3">
        <div className="flex items-center justify-between gap-2 px-2 pb-2 border-b border-white/[0.06]">
          <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Passkeys / WebAuthn ({passkeys.length})
          </h2>
          <button
            type="button"
            disabled={!nexusAuth.supportsPasskeys()}
            onClick={() => setShowPasskeyForm((v) => !v)}
            className="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-40"
          >
            {showPasskeyForm ? 'Cancel' : 'Add passkey'}
          </button>
        </div>

        {showPasskeyForm && (
          <form
            onSubmit={handleAddPasskey}
            className="rounded-2xl bg-black/35 border border-white/[0.07] p-4 flex flex-col sm:flex-row sm:items-end gap-3"
          >
            <label className="space-y-1 text-xs text-slate-400 flex-1">
              <span>Passkey label</span>
              <input
                maxLength={64}
                value={passkeyName}
                onChange={(e) => setPasskeyName(e.target.value)}
                placeholder="MacBook Touch ID, Windows Hello, YubiKey"
                className="w-full px-3 py-2 rounded-xl bg-black/40 border border-white/[0.1] text-sm text-white focus:outline-none focus:border-[#89ff00]/50"
              />
            </label>
            <button
              type="submit"
              disabled={addingPasskey}
              className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50 shrink-0"
            >
              {addingPasskey ? 'Waiting for device…' : 'Register passkey'}
            </button>
          </form>
        )}

        {advanced && (
          <div className="rounded-2xl bg-black/35 border border-white/[0.07] p-3.5 text-[11px] font-mono-code text-slate-400 space-y-1">
            <div className="text-slate-300 font-semibold">Developer SDK (@nexus/auth)</div>
            <div className="break-all text-[#89ff00]/90">
              import &#123; nexusAuth &#125; from &apos;@nexus/auth&apos;; // registerPasskey(), loginWithPasskey(), listPasskeys()
            </div>
            <div>
              Endpoints: /api/auth/webauthn/registration-options · registration-verify · authentication-options · authentication-verify · credentials
            </div>
          </div>
        )}

        {!passkeysLoading && passkeys.length === 0 ? (
          <EmptyState
            icon={Fingerprint}
            title="No passkeys registered"
            description="Add a hardware key or biometric passkey (Touch ID, Windows Hello) for passwordless sign-in."
          />
        ) : (
          <div className="divide-y divide-white/[0.06]">
            {passkeys.map((cred) => (
              <article
                key={cred.id || cred.credential_id}
                className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
              >
                <div className="flex items-start gap-3 min-w-0">
                  <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                    <Fingerprint className="w-4 h-4" />
                  </span>
                  <div className="min-w-0 space-y-0.5">
                    <div className="text-sm font-semibold text-white truncate">
                      {cred.device_name || 'Passkey'}
                    </div>
                    <div className="flex flex-wrap items-center gap-x-3 text-[11px] font-mono-code text-slate-500">
                      <span>Added {formatDate(cred.created_at)}</span>
                      <span>
                        {cred.last_used_at
                          ? `Last used ${formatDate(cred.last_used_at)}`
                          : 'Never used'}
                      </span>
                    </div>
                  </div>
                </div>
                <ConfirmButton
                  label="Remove"
                  confirmLabel="Remove"
                  icon={Trash2}
                  disabled={Boolean(busyAction)}
                  onConfirm={() => handleRemovePasskey(cred)}
                />
              </article>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
