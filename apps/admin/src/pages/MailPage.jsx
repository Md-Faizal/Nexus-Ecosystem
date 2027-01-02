import React, { useCallback, useEffect, useState } from 'react';
import {
  CheckCircle2,
  Eye,
  Mail,
  RefreshCw,
  Save,
  Send,
  Shield,
  Trash2,
} from 'lucide-react';
import { nexusAuth } from '@nexus/auth';
import { ConfirmButton, EmptyState, SubNavPills, formatDate } from '../components/ui';

const SUB_TABS = [
  { id: 'composer', label: 'Acknowledgment' },
  { id: 'filters', label: 'Rules & Filters' },
  { id: 'logs', label: 'Logs & Cooldowns' },
];

const EMPTY_CONFIG = {
  enabled: 'true',
  cooldown_days: '7',
  suppress_self: 'true',
  suppress_bulk: 'true',
  whitelist: '',
  blacklist: '',
  from_name: '',
  from_email: '',
  reply_to: '',
  hero_banner_url: '',
  headline: '',
  salutation: '',
  body_paragraph: '',
  response_window: '',
  callout_message: '',
  closing_paragraph: '',
  cta_primary_text: '',
  cta_primary_url: '',
  cta_secondary_text: '',
  cta_secondary_url: '',
  footer_note: '',
};

export function MailPage({ onNotify }) {
  const [sub, setSub] = useState('composer');
  const [config, setConfig] = useState(EMPTY_CONFIG);
  const [logs, setLogs] = useState([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [testTo, setTestTo] = useState('');
  const [previewHtml, setPreviewHtml] = useState('');
  const [previewLoading, setPreviewLoading] = useState(false);

  const loadConfig = useCallback(async () => {
    setLoading(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/config');
      if (res?.config) {
        setConfig((prev) => ({ ...prev, ...res.config }));
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load auto-responder config.');
    } finally {
      setLoading(false);
    }
  }, [onNotify]);

  const loadLogs = useCallback(async () => {
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/logs');
      setLogs(Array.isArray(res?.logs) ? res.logs : []);
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load auto-responder logs.');
    }
  }, [onNotify]);

  const loadPreview = useCallback(async () => {
    setPreviewLoading(true);
    try {
      const html = await nexusAuth.request(
        `/api/admin/auto-responder/preview-html?email=${encodeURIComponent(testTo.trim() || 'preview@example.com')}`,
        { responseType: 'text' }
      );
      if (typeof html === 'string') {
        setPreviewHtml(html);
      } else {
        onNotify?.('error', 'Unexpected preview response format.');
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to load preview.');
    } finally {
      setPreviewLoading(false);
    }
  }, [onNotify, testTo]);

  useEffect(() => {
    loadConfig();
    loadLogs();
    loadPreview();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const updateField = (key, value) => {
    setConfig((prev) => ({ ...prev, [key]: value }));
  };

  const handleSave = async (e) => {
    e?.preventDefault();
    setSaving(true);
    try {
      const settings = {};
      Object.entries(config).forEach(([k, v]) => {
        settings[`auto_responder_${k}`] = String(v ?? '');
      });
      await nexusAuth.request('/api/admin/auto-responder/config', {
        method: 'POST',
        body: JSON.stringify({ settings }),
      });
      onNotify?.('success', 'Auto-responder settings saved.');
      await loadPreview();
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to save auto-responder settings.');
    } finally {
      setSaving(false);
    }
  };

  const handleSendTest = async (e) => {
    e.preventDefault();
    const to = testTo.trim();
    if (!to) return;
    setTesting(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/test', {
        method: 'POST',
        body: JSON.stringify({ to }),
      });
      if (res?.success) {
        onNotify?.('success', res.message || `Test auto-reply sent to ${to}.`);
        await loadLogs();
      } else {
        onNotify?.('error', res?.error || 'Test auto-reply failed.');
      }
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to send test auto-reply.');
    } finally {
      setTesting(false);
    }
  };

  const handleClearCooldown = async (email = null) => {
    setClearing(true);
    try {
      const res = await nexusAuth.request('/api/admin/auto-responder/clear-cooldown', {
        method: 'POST',
        body: JSON.stringify(email ? { email } : {}),
      });
      onNotify?.('success', `Cleared ${res?.cleared ?? 0} cooldown record(s).`);
      await loadLogs();
    } catch (err) {
      onNotify?.('error', err.message || 'Failed to clear cooldown.');
    } finally {
      setClearing(false);
    }
  };

  const isEnabled = String(config.enabled).toLowerCase() === 'true';

  const inputClass =
    'w-full px-3.5 py-2 rounded-xl bg-white/[0.04] border border-white/10 text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50';
  const labelClass = 'block text-[11px] font-medium text-slate-400 mb-1';

  return (
    <div className="space-y-4">
      {/* Header status banner */}
      <section className="squircle-surface p-5 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div className="flex items-start gap-3">
          <div className="w-10 h-10 rounded-xl bg-[#89ff00]/10 border border-[#89ff00]/25 flex items-center justify-center shrink-0">
            <Mail className="w-5 h-5 text-[#89ff00]" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-semibold text-white">Auto Mail Acknowledgment</h2>
              <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[11px] font-medium bg-white/[0.05] border border-white/10 text-slate-200">
                <span
                  className={`w-2 h-2 rounded-full ${isEnabled ? 'bg-[#89ff00] shadow-[0_0_8px_#89ff00]' : 'bg-amber-400'}`}
                />
                {isEnabled ? 'Active' : 'Paused'}
              </span>
            </div>
            <p className="text-xs text-slate-400 mt-1">
              Automatically replies to incoming emails via Stalwart IMAP/SMTP with cooldown and bulk suppression.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => updateField('enabled', isEnabled ? 'false' : 'true')}
            className="liquid-glass-pill px-4 py-2 rounded-full text-xs font-medium text-slate-100 cursor-pointer"
          >
            {isEnabled ? 'Pause Responder' : 'Enable Responder'}
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={saving || loading}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] disabled:opacity-50 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? 'Saving…' : 'Save Changes'}
          </button>
        </div>
      </section>

      <SubNavPills options={SUB_TABS} value={sub} onChange={setSub} />

      {sub === 'composer' && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <form onSubmit={handleSave} className="squircle-surface p-5 space-y-4">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Sender & Template Copy
            </h3>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className={labelClass}>From name</label>
                <input
                  className={inputClass}
                  value={config.from_name}
                  onChange={(e) => updateField('from_name', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>From email</label>
                <input
                  className={inputClass}
                  value={config.from_email}
                  onChange={(e) => updateField('from_email', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Reply-To email</label>
                <input
                  className={inputClass}
                  value={config.reply_to}
                  onChange={(e) => updateField('reply_to', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Response window badge</label>
                <input
                  className={inputClass}
                  value={config.response_window}
                  onChange={(e) => updateField('response_window', e.target.value)}
                  placeholder="1–2 DAYS"
                />
              </div>
            </div>

            <div>
              <label className={labelClass}>Hero banner URL</label>
              <input
                className={inputClass}
                value={config.hero_banner_url}
                onChange={(e) => updateField('hero_banner_url', e.target.value)}
              />
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className={labelClass}>Headline</label>
                <input
                  className={inputClass}
                  value={config.headline}
                  onChange={(e) => updateField('headline', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Salutation</label>
                <input
                  className={inputClass}
                  value={config.salutation}
                  onChange={(e) => updateField('salutation', e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className={labelClass}>Body paragraph</label>
              <textarea
                rows={3}
                className={inputClass}
                value={config.body_paragraph}
                onChange={(e) => updateField('body_paragraph', e.target.value)}
              />
            </div>

            <div>
              <label className={labelClass}>Callout message</label>
              <textarea
                rows={2}
                className={inputClass}
                value={config.callout_message}
                onChange={(e) => updateField('callout_message', e.target.value)}
              />
            </div>

            <div>
              <label className={labelClass}>Closing paragraph</label>
              <textarea
                rows={2}
                className={inputClass}
                value={config.closing_paragraph}
                onChange={(e) => updateField('closing_paragraph', e.target.value)}
              />
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className={labelClass}>Primary CTA label</label>
                <input
                  className={inputClass}
                  value={config.cta_primary_text}
                  onChange={(e) => updateField('cta_primary_text', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Primary CTA URL</label>
                <input
                  className={inputClass}
                  value={config.cta_primary_url}
                  onChange={(e) => updateField('cta_primary_url', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Secondary CTA label</label>
                <input
                  className={inputClass}
                  value={config.cta_secondary_text}
                  onChange={(e) => updateField('cta_secondary_text', e.target.value)}
                />
              </div>
              <div>
                <label className={labelClass}>Secondary CTA URL</label>
                <input
                  className={inputClass}
                  value={config.cta_secondary_url}
                  onChange={(e) => updateField('cta_secondary_url', e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className={labelClass}>Footer note</label>
              <input
                className={inputClass}
                value={config.footer_note}
                onChange={(e) => updateField('footer_note', e.target.value)}
              />
            </div>
          </form>

          <div className="space-y-4">
            <section className="squircle-surface p-5 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Eye className="w-4 h-4 text-[#89ff00]" />
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                    Live Preview
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={loadPreview}
                  disabled={previewLoading}
                  className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] text-slate-200 cursor-pointer"
                >
                  <RefreshCw className={`w-3 h-3 ${previewLoading ? 'animate-spin' : ''}`} />
                  Refresh
                </button>
              </div>
              <div className="rounded-xl overflow-hidden border border-white/10 bg-[#0d0e12]">
                {previewHtml ? (
                  <iframe
                    title="Auto-reply preview"
                    sandbox="allow-popups allow-popups-to-escape-sandbox"
                    srcDoc={previewHtml}
                    className="w-full h-[460px] bg-white"
                  />
                ) : (
                  <div className="h-[460px] flex items-center justify-center text-xs text-slate-500">
                    Save changes and click Refresh to preview the rendered email.
                  </div>
                )}
              </div>
            </section>

            <section className="squircle-surface p-5 space-y-3">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Send Test Acknowledgment
              </h3>
              <form onSubmit={handleSendTest} className="flex flex-col sm:flex-row gap-2">
                <input
                  type="email"
                  required
                  value={testTo}
                  onChange={(e) => setTestTo(e.target.value)}
                  placeholder="recipient@example.com"
                  className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
                />
                <button
                  type="submit"
                  disabled={testing}
                  className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] text-black hover:bg-[#9eff2c] disabled:opacity-50 cursor-pointer"
                >
                  <Send className="w-3.5 h-3.5" />
                  {testing ? 'Sending…' : 'Send Test'}
                </button>
              </form>
            </section>
          </div>
        </div>
      )}

      {sub === 'filters' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex items-center gap-2">
            <Shield className="w-4 h-4 text-[#89ff00]" />
            <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
              Cooldown & Filtering Rules
            </h3>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className={labelClass}>Cooldown window (days)</label>
              <input
                type="number"
                min="0"
                max="365"
                className={inputClass}
                value={config.cooldown_days}
                onChange={(e) => updateField('cooldown_days', e.target.value)}
              />
            </div>
            <label className="flex items-center gap-2.5 p-3 rounded-xl bg-white/[0.03] border border-white/10 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={String(config.suppress_self).toLowerCase() === 'true'}
                onChange={(e) => updateField('suppress_self', e.target.checked ? 'true' : 'false')}
              />
              Suppress self-sent emails
            </label>
            <label className="flex items-center gap-2.5 p-3 rounded-xl bg-white/[0.03] border border-white/10 text-xs text-slate-200 cursor-pointer">
              <input
                type="checkbox"
                checked={String(config.suppress_bulk).toLowerCase() === 'true'}
                onChange={(e) => updateField('suppress_bulk', e.target.checked ? 'true' : 'false')}
              />
              Suppress bulk / automated lists
            </label>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className={labelClass}>Whitelist (one email or domain per line)</label>
              <textarea
                rows={5}
                className={inputClass}
                value={config.whitelist}
                onChange={(e) => updateField('whitelist', e.target.value)}
                placeholder="Leave empty to allow all non-excluded senders"
              />
            </div>
            <div>
              <label className={labelClass}>Blacklist / never reply (one email or domain per line)</label>
              <textarea
                rows={5}
                className={inputClass}
                value={config.blacklist}
                onChange={(e) => updateField('blacklist', e.target.value)}
                placeholder="noreply@example.com&#10;newsletter.example.com"
              />
            </div>
          </div>
        </section>
      )}

      {sub === 'logs' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
            <div className="flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 text-[#89ff00]" />
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Recent Auto-Responder Activity
              </h3>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={loadLogs}
                className="liquid-glass-pill inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs text-slate-200 cursor-pointer"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                Refresh
              </button>
              <ConfirmButton
                label="Clear All Cooldowns"
                confirmLabel="Confirm Clear"
                disabled={clearing}
                onConfirm={() => handleClearCooldown(null)}
              />
            </div>
          </div>

          {logs.length === 0 ? (
            <EmptyState
              icon={Mail}
              title="No auto-responder logs yet"
              description="Incoming messages processed by the Stalwart auto-responder will appear here."
            />
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-left border-collapse text-xs">
                <thead>
                  <tr className="border-b border-white/10 text-[11px] uppercase tracking-wider text-slate-500">
                    <th className="py-2 pr-3">Time</th>
                    <th className="py-2 pr-3">Sender</th>
                    <th className="py-2 pr-3">Subject</th>
                    <th className="py-2 pr-3">Action</th>
                    <th className="py-2 pr-3">Replies</th>
                    <th className="py-2 text-right">Cooldown</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-white/[0.06]">
                  {logs.map((row) => (
                    <tr key={row.id} className="text-slate-300">
                      <td className="py-2.5 pr-3 whitespace-nowrap text-slate-400">
                        {formatDate(row.created_at)}
                      </td>
                      <td className="py-2.5 pr-3 font-mono-code text-slate-100">
                        {row.sender_email}
                      </td>
                      <td className="py-2.5 pr-3 max-w-[260px] truncate">
                        {row.subject || '—'}
                      </td>
                      <td className="py-2.5 pr-3">
                        <span className="px-2 py-0.5 rounded-full bg-white/[0.06] border border-white/10 text-[11px]">
                          {row.action}
                        </span>
                      </td>
                      <td className="py-2.5 pr-3 text-slate-400">{row.reply_count ?? 0}</td>
                      <td className="py-2.5 text-right">
                        <button
                          type="button"
                          onClick={() => handleClearCooldown(row.sender_email)}
                          disabled={clearing}
                          title={`Clear cooldown for ${row.sender_email}`}
                          className="inline-flex items-center gap-1 px-2 py-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      )}
    </div>
  );
}
