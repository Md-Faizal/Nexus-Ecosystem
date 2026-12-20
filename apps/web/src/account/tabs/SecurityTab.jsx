import React, { useEffect, useState } from 'react';
import {
  Check,
  Copy,
  Fingerprint,
  KeyRound,
  Lock,
  Mail,
  Shield,
  Trash2,
  X,
} from 'lucide-react';
import {
  ConfirmActionButton,
  EmptyState,
  SectionError,
  formatDate,
  parseScopes,
} from '../accountHelpers';

export function SecurityTab({
  user,
  tokens,
  error,
  busyAction,
  requestJson,
  onNotify,
  onReload,
  onCopy,
  onRevokeToken,
}) {
  // Token state
  const [showTokenForm, setShowTokenForm] = useState(false);
  const [tokenName, setTokenName] = useState('');
  const [tokenExpiry, setTokenExpiry] = useState('');
  const [createdToken, setCreatedToken] = useState(null);
  const [creatingToken, setCreatingToken] = useState(false);

  // PIN drawer
  const [showPinForm, setShowPinForm] = useState(false);
  const [pinValue, setPinValue] = useState('');
  const [pinPassword, setPinPassword] = useState('');
  const [savingPin, setSavingPin] = useState(false);

  // Security Question drawer
  const [showQuestionForm, setShowQuestionForm] = useState(false);
  const [questions, setQuestions] = useState([]);
  const [questionKey, setQuestionKey] = useState('');
  const [questionAnswer, setQuestionAnswer] = useState('');
  const [savingQuestion, setSavingQuestion] = useState(false);

  // Password reset
  const [sendingReset, setSendingReset] = useState(false);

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
      .catch((err) => onNotify('error', err.message || 'Unable to load questions.'));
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
      onNotify('error', err.message || 'Could not send reset email.');
    } finally {
      setSendingReset(false);
    }
  };

  const submitPin = async (e) => {
    e.preventDefault();
    const cleaned = pinValue.trim();
    if (!/^\d{4}$/.test(cleaned)) {
      onNotify('error', 'PIN must be exactly 4 digits.');
      return;
    }
    setSavingPin(true);
    try {
      if (user.has_pin) {
        await requestJson('/api/auth/pin/update', {
          method: 'POST',
          body: JSON.stringify({
            new_pin: cleaned,
            ...(pinPassword ? { password: pinPassword } : {}),
          }),
        });
      } else {
        await requestJson('/api/auth/pin/setup', {
          method: 'POST',
          body: JSON.stringify({ pin: cleaned }),
        });
      }
      setPinValue('');
      setPinPassword('');
      setShowPinForm(false);
      onNotify('success', user.has_pin ? 'Security PIN updated.' : 'Security PIN configured.');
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

  const createToken = async (e) => {
    e.preventDefault();
    const name = tokenName.trim();
    if (!name) {
      onNotify('error', 'Enter a name for this token.');
      return;
    }
    setCreatingToken(true);
    try {
      const response = await requestJson('/api/auth/tokens', {
        method: 'POST',
        body: JSON.stringify({
          name,
          ...(tokenExpiry ? { expires_in_days: Number(tokenExpiry) } : {}),
        }),
      });
      setCreatedToken(response);
      setTokenName('');
      setTokenExpiry('');
      setShowTokenForm(false);
      onNotify('success', 'Token created. Copy it now.');
      await onReload();
    } catch (err) {
      onNotify('error', err.message || 'Token creation failed.');
    } finally {
      setCreatingToken(false);
    }
  };

  return (
    <div className="space-y-5 content-in">
      {/* Sign-in & Recovery Controls */}
      <div className="space-y-2.5">
        <p className="text-[11px] font-mono uppercase tracking-[0.14em] text-slate-500 dark:text-slate-400 px-1">
          Sign-in &amp; recovery
        </p>
        <div className="squircle-surface overflow-hidden divide-y divide-slate-900/[0.06] dark:divide-white/[0.06]">
          {/* Password Row */}
          <div className="p-4 sm:p-5 flex flex-col sm:flex-row sm:items-center gap-3">
            <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
              <Lock className="w-4 h-4" />
            </div>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <h3 className="text-sm font-semibold text-slate-900 dark:text-white">Password</h3>
                <StatusBadge enabled={user.has_password} />
              </div>
              <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
                {user.has_password ? 'Password sign-in enabled.' : 'No password set.'}
              </p>
            </div>
            <button
              type="button"
              disabled={sendingReset}
              onClick={sendPasswordReset}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-2 rounded-full text-xs font-medium text-slate-700 dark:text-slate-200 cursor-pointer shrink-0 disabled:opacity-50"
            >
              <Mail className="w-3.5 h-3.5" />
              {sendingReset ? 'Sending…' : 'Send reset link'}
            </button>
          </div>

          {/* Security PIN Row */}
          <div className="p-4 sm:p-5 space-y-3">
            <div className="flex flex-col sm:flex-row sm:items-center gap-3">
              <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
                <Fingerprint className="w-4 h-4" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <h3 className="text-sm font-semibold text-slate-900 dark:text-white">Security PIN</h3>
                  <StatusBadge enabled={user.has_pin} />
                </div>
                <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
                  4-digit PIN for quick verification.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setShowPinForm((v) => !v)}
                className="liquid-glass-pill px-3.5 py-2 rounded-full text-xs font-medium text-slate-700 dark:text-slate-200 cursor-pointer shrink-0"
              >
                {showPinForm ? 'Cancel' : user.has_pin ? 'Change PIN' : 'Set up PIN'}
              </button>
            </div>

            {showPinForm && (
              <form onSubmit={submitPin} className="grid sm:grid-cols-2 gap-3 pt-2 border-t border-slate-900/[0.06] dark:border-white/[0.06]">
                <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
                  <span>{user.has_pin ? 'New 4-digit PIN' : '4-digit PIN'}</span>
                  <input
                    type="password"
                    inputMode="numeric"
                    maxLength={4}
                    required
                    value={pinValue}
                    onChange={(e) => setPinValue(e.target.value.replace(/\D/g, '').slice(0, 4))}
                    placeholder="••••"
                    className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-slate-900/[0.03] dark:bg-white/[0.04] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
                  />
                </label>
                {user.has_pin && (
                  <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
                    <span>Current password (if required)</span>
                    <input
                      type="password"
                      value={pinPassword}
                      onChange={(e) => setPinPassword(e.target.value)}
                      placeholder="Account password"
                      className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-slate-900/[0.03] dark:bg-white/[0.04] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
                    />
                  </label>
                )}
                <div className="sm:col-span-2">
                  <button
                    type="submit"
                    disabled={savingPin}
                    className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-[#06080b] hover:bg-[#7ae600] transition-colors cursor-pointer disabled:opacity-50"
                  >
                    {savingPin ? 'Saving…' : 'Save PIN'}
                  </button>
                </div>
              </form>
            )}
          </div>

          {/* Recovery Question Row */}
          <div className="p-4 sm:p-5 space-y-3">
            <div className="flex flex-col sm:flex-row sm:items-center gap-3">
              <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
                <Shield className="w-4 h-4" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
                    Recovery question
                  </h3>
                  <StatusBadge enabled={user.has_security_question} />
                </div>
                <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5">
                  Backup option for account recovery.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setShowQuestionForm((v) => !v)}
                className="liquid-glass-pill px-3.5 py-2 rounded-full text-xs font-medium text-slate-700 dark:text-slate-200 cursor-pointer shrink-0"
              >
                {showQuestionForm ? 'Cancel' : user.has_security_question ? 'Update' : 'Set up'}
              </button>
            </div>

            {showQuestionForm && (
              <form onSubmit={submitQuestion} className="grid sm:grid-cols-2 gap-3 pt-2 border-t border-slate-900/[0.06] dark:border-white/[0.06]">
                <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
                  <span>Question</span>
                  <select
                    required
                    value={questionKey}
                    onChange={(e) => setQuestionKey(e.target.value)}
                    className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-white dark:bg-[#101319] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
                  >
                    {questions.length === 0 && <option value="">Loading questions…</option>}
                    {questions.map((q) => (
                      <option key={q.key} value={q.key}>
                        {q.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
                  <span>Answer</span>
                  <input
                    type="text"
                    required
                    minLength={2}
                    value={questionAnswer}
                    onChange={(e) => setQuestionAnswer(e.target.value)}
                    placeholder="Your answer"
                    className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-slate-900/[0.03] dark:bg-white/[0.04] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
                  />
                </label>
                <div className="sm:col-span-2">
                  <button
                    type="submit"
                    disabled={savingQuestion || !questionKey}
                    className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-[#06080b] hover:bg-[#7ae600] transition-colors cursor-pointer disabled:opacity-50"
                  >
                    {savingQuestion ? 'Saving…' : 'Save question'}
                  </button>
                </div>
              </form>
            )}
          </div>
        </div>
      </div>

      {/* Personal Access Tokens */}
      <div className="space-y-3">
        <div className="flex items-center justify-between gap-3 px-1">
          <p className="text-[11px] font-mono uppercase tracking-[0.14em] text-slate-500 dark:text-slate-400">
            Personal access tokens ({tokens.length})
          </p>
          <button
            type="button"
            onClick={() => setShowTokenForm((v) => !v)}
            className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] text-[#06080b] hover:bg-[#7ae600] transition-colors cursor-pointer"
          >
            {showTokenForm ? 'Cancel' : 'New token'}
          </button>
        </div>

        {showTokenForm && (
          <form onSubmit={createToken} className="squircle-surface p-4 sm:p-5 grid sm:grid-cols-2 gap-3">
            <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
              <span>Token name</span>
              <input
                value={tokenName}
                onChange={(e) => setTokenName(e.target.value)}
                maxLength={80}
                required
                placeholder="CLI, script, or integration"
                className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-slate-900/[0.03] dark:bg-white/[0.04] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
              />
            </label>
            <label className="block space-y-1 text-xs text-slate-500 dark:text-slate-400">
              <span>Expiration</span>
              <select
                value={tokenExpiry}
                onChange={(e) => setTokenExpiry(e.target.value)}
                className="w-full px-3.5 py-2 rounded-xl border border-slate-900/10 dark:border-white/10 bg-white dark:bg-[#101319] text-sm text-slate-900 dark:text-white outline-none focus:border-[#89ff00]/60"
              >
                <option value="">No expiration</option>
                <option value="30">30 days</option>
                <option value="90">90 days</option>
                <option value="365">1 year</option>
              </select>
            </label>
            <p className="sm:col-span-2 flex items-center gap-2 text-xs text-amber-600 dark:text-amber-300">
              <Shield className="w-3.5 h-3.5 shrink-0" />
              Shown only once after creation.
            </p>
            <div className="sm:col-span-2">
              <button
                type="submit"
                disabled={creatingToken}
                className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-[#06080b] hover:bg-[#7ae600] transition-colors cursor-pointer disabled:opacity-50"
              >
                {creatingToken ? 'Creating…' : 'Create token'}
              </button>
            </div>
          </form>
        )}

        {createdToken?.token && (
          <div className="squircle-surface p-4 sm:p-5 border border-[#89ff00]/35 space-y-3">
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
                  Copy your new token now
                </h3>
                <p className="text-xs text-slate-500 dark:text-slate-400">
                  It will not be shown again.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setCreatedToken(null)}
                aria-label="Dismiss token"
                className="liquid-glass-circle w-8 h-8 text-slate-500 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
            <code className="block w-full p-3 rounded-xl bg-slate-900/[0.05] dark:bg-black/40 text-xs font-mono text-[#3f7d00] dark:text-[#89ff00] break-all">
              {createdToken.token}
            </code>
            <button
              type="button"
              onClick={() => onCopy(createdToken.token, 'Access token copied.')}
              className="liquid-glass-pill inline-flex items-center gap-1.5 px-3.5 py-2 rounded-full text-xs font-medium text-slate-700 dark:text-slate-200 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5" />
              Copy token
            </button>
          </div>
        )}

        <SectionError message={error} onRetry={onReload} />

        {!error && tokens.length === 0 ? (
          <EmptyState
            icon={KeyRound}
            title="No personal access tokens"
            description="Create a token when a CLI or script needs API access."
          />
        ) : (
          <div className="squircle-surface overflow-hidden divide-y divide-slate-900/[0.06] dark:divide-white/[0.06]">
            {tokens.map((token) => (
              <article
                key={token.id}
                className="p-4 sm:p-5 flex flex-col sm:flex-row sm:items-center gap-3 sm:gap-4"
              >
                <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
                  <KeyRound className="w-4 h-4" />
                </div>
                <div className="min-w-0 flex-1">
                  <h3 className="text-sm font-semibold text-slate-900 dark:text-white truncate">
                    {token.name}
                  </h3>
                  <p className="text-xs font-mono text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                    {token.prefix}•••••• · {parseScopes(token.scopes)}
                  </p>
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-1 mt-1 text-[11px] font-mono text-slate-500 dark:text-slate-400">
                    <span>Created: {formatDate(token.created_at)}</span>
                    <span>
                      {token.last_used_at
                        ? `Last used: ${formatDate(token.last_used_at)}`
                        : 'Not used yet'}
                    </span>
                    {token.expires_at && <span>Expires: {formatDate(token.expires_at)}</span>}
                  </div>
                </div>
                <ConfirmActionButton
                  label="Revoke"
                  confirmLabel="Revoke"
                  icon={Trash2}
                  disabled={Boolean(busyAction)}
                  onConfirm={() => onRevokeToken(token)}
                />
              </article>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function StatusBadge({ enabled }) {
  return (
    <span
      className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono uppercase ${
        enabled
          ? 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
          : 'bg-slate-900/[0.06] dark:bg-white/[0.06] text-slate-500 dark:text-slate-400'
      }`}
    >
      {enabled && <Check className="w-2.5 h-2.5" />}
      {enabled ? 'Enabled' : 'Not set'}
    </span>
  );
}
