import React, { useState } from 'react';
import { BarChart3, Globe, KeyRound, LogOut, Mail, Plus, Send, Trash2 } from 'lucide-react';
import { ConfirmButton, EmptyState, SubNavPills, formatDate } from '../components/ui';

const SUB_TABS = [
  { id: 'system', label: 'System' },
  { id: 'inbox', label: 'Inbox' },
  { id: 'analytics', label: 'Analytics' },
  { id: 'site', label: 'Site' },
];

export function SettingsPage({
  messages,
  analytics,
  projects,
  mailStatus,
  query,
  busyAction,
  onDeleteMessage,
  onAddProject,
  onDeleteProject,
  onSendTestEmail,
  onSaveResendApiKey,
  onLogout,
}) {
  const [sub, setSub] = useState('system');
  const [testTo, setTestTo] = useState('');
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [link, setLink] = useState('');
  const [resendApiKey, setResendApiKey] = useState('');
  const q = (query || '').trim().toLowerCase();

  const filteredMessages = messages.filter(
    (m) => !q || `${m.name || ''} ${m.email || ''} ${m.subject || ''} ${m.message || ''}`.toLowerCase().includes(q)
  );

  const submitProject = (e) => {
    e.preventDefault();
    if (!title.trim()) return;
    onAddProject({ title: title.trim(), description: description.trim(), link: link.trim() });
    setTitle('');
    setDescription('');
    setLink('');
  };

  const submitTestEmail = (e) => {
    e.preventDefault();
    if (!testTo.trim()) return;
    onSendTestEmail(testTo.trim());
    setTestTo('');
  };

  const submitResendApiKey = async (e) => {
    e.preventDefault();
    const apiKey = resendApiKey.trim();
    if (!apiKey) return;
    if (await onSaveResendApiKey(apiKey)) setResendApiKey('');
  };

  const resendStatus = mailStatus?.cloud_tier?.resend;

  return (
    <div className="space-y-4">
      <SubNavPills options={SUB_TABS} value={sub} onChange={setSub} />

      {sub === 'system' && (
        <div className="space-y-4">
          <section className="squircle-surface p-5 space-y-3">
            <h2 className="text-sm font-semibold text-white">Test mail relay</h2>
            <form onSubmit={submitTestEmail} className="flex flex-col sm:flex-row gap-2">
              <input
                type="email"
                required
                value={testTo}
                onChange={(e) => setTestTo(e.target.value)}
                placeholder="Recipient email"
                className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
              />
              <button
                type="submit"
                disabled={Boolean(busyAction)}
                className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
              >
                <Send className="w-3.5 h-3.5" />
                Send probe
              </button>
            </form>
          </section>

          <section className="squircle-surface p-5 space-y-3">
            <div className="flex items-start gap-3">
              <KeyRound className="w-4 h-4 mt-0.5 text-[#89ff00]" />
              <div>
                <h2 className="text-sm font-semibold text-white">Resend API key</h2>
                <p className="text-xs text-slate-400 mt-1">
                  Status: {resendStatus?.configured ? resendStatus.details : 'Not configured'}
                </p>
                <p className="text-xs text-slate-500 mt-1">
                  Write-only. The key is encrypted before storage and is never returned to this page.
                </p>
              </div>
            </div>
            <form onSubmit={submitResendApiKey} className="flex flex-col sm:flex-row gap-2">
              <input
                type="password"
                name="resend-api-key"
                autoComplete="new-password"
                autoCapitalize="none"
                spellCheck={false}
                required
                minLength={10}
                maxLength={512}
                value={resendApiKey}
                onChange={(e) => setResendApiKey(e.target.value)}
                placeholder="Enter a replacement Resend API key"
                aria-label="New Resend API key"
                className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
              />
              <button
                type="submit"
                disabled={Boolean(busyAction)}
                className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
              >
                Save key
              </button>
            </form>
          </section>

          <section className="squircle-surface p-5 flex items-center justify-between gap-3">
            <div>
              <div className="text-sm font-semibold text-white">Admin session</div>
              <div className="text-xs text-slate-400">Clear SSO session cookie across all Nexus apps.</div>
            </div>
            <button
              type="button"
              onClick={onLogout}
              className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-medium border border-rose-500/25 text-rose-300 hover:bg-rose-500/10 transition cursor-pointer"
            >
              <LogOut className="w-3.5 h-3.5" />
              Sign out
            </button>
          </section>
        </div>
      )}

      {sub === 'inbox' && (
        <section className="squircle-surface p-3 sm:p-4">
          <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Contact Messages ({filteredMessages.length})
          </div>
          {filteredMessages.length === 0 ? (
            <EmptyState
              icon={Mail}
              title="Inbox empty"
              description="Messages submitted on the portfolio contact form appear here."
            />
          ) : (
            <div className="divide-y divide-white/[0.06]">
              {filteredMessages.map((msg) => (
                <article key={msg.id} className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-start justify-between gap-3">
                  <div className="min-w-0 space-y-0.5">
                    <div className="text-sm font-semibold text-white">
                      {msg.subject || 'No subject'}
                    </div>
                    <div className="text-xs font-mono-code text-slate-400">
                      {msg.name} · {msg.email} · {formatDate(msg.created_at)}
                    </div>
                    <p className="text-xs text-slate-300 pt-1 whitespace-pre-wrap break-words">
                      {msg.message}
                    </p>
                  </div>
                  <ConfirmButton
                    label="Delete"
                    confirmLabel="Delete"
                    icon={Trash2}
                    disabled={Boolean(busyAction)}
                    onConfirm={() => onDeleteMessage(msg.id)}
                  />
                </article>
              ))}
            </div>
          )}
        </section>
      )}

      {sub === 'analytics' && (
        <div className="space-y-4">
          <section className="grid grid-cols-2 gap-3">
            <div className="squircle-surface p-5">
              <BarChart3 className="w-4 h-4 text-[#89ff00]" />
              <div className="text-2xl font-bold text-white mt-3">{analytics?.totalViews ?? 0}</div>
              <div className="text-xs text-slate-400 mt-0.5">Total views</div>
            </div>
            <div className="squircle-surface p-5">
              <Globe className="w-4 h-4 text-[#89ff00]" />
              <div className="text-2xl font-bold text-white mt-3">{analytics?.uniqueVisitors ?? 0}</div>
              <div className="text-xs text-slate-400 mt-0.5">Unique visitors</div>
            </div>
          </section>
          <section className="squircle-surface p-3 sm:p-4">
            <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
              Recent visitors
            </div>
            {(analytics?.recentVisitors || []).length === 0 ? (
              <div className="px-2 py-4 text-xs text-slate-500">No recent visitor entries.</div>
            ) : (
              <div className="divide-y divide-white/[0.05]">
                {(analytics.recentVisitors || []).slice(0, 25).map((v, i) => (
                  <div key={v.id || i} className="px-2 py-2.5 flex items-center justify-between gap-3 text-xs">
                    <span className="font-mono-code text-white truncate">{v.path || '/'}</span>
                    <span className="font-mono-code text-slate-500 shrink-0">{formatDate(v.timestamp)}</span>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      )}

      {sub === 'site' && (
        <div className="space-y-4">
          <form onSubmit={submitProject} className="squircle-surface p-4 sm:p-5 grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            <input
              required
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Project title"
              className="liquid-glass-pill px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
            />
            <input
              value={link}
              onChange={(e) => setLink(e.target.value)}
              placeholder="URL (https://...)"
              className="liquid-glass-pill px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
            />
            <input
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Short description"
              className="liquid-glass-pill px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50 sm:col-span-2"
            />
            <div className="sm:col-span-2">
              <button
                type="submit"
                disabled={Boolean(busyAction)}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
              >
                <Plus className="w-3.5 h-3.5" />
                Add project
              </button>
            </div>
          </form>

          <section className="squircle-surface p-3 sm:p-4">
            <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
              Portfolio Projects ({projects.length})
            </div>
            {projects.length === 0 ? (
              <EmptyState icon={Globe} title="No projects" description="Add a portfolio project above." />
            ) : (
              <div className="divide-y divide-white/[0.06]">
                {projects.map((p) => (
                  <div key={p.id} className="px-2 py-3 flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-sm font-semibold text-white truncate">{p.title}</div>
                      <div className="text-xs text-slate-400 truncate">{p.description || p.link}</div>
                    </div>
                    <ConfirmButton
                      label="Delete"
                      confirmLabel="Delete"
                      icon={Trash2}
                      disabled={Boolean(busyAction)}
                      onConfirm={() => onDeleteProject(p.id)}
                    />
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      )}
    </div>
  );
}
