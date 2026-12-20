import React, { useState } from 'react';
import { FileText, Mail, ShieldAlert, Trash2 } from 'lucide-react';
import { ConfirmButton, EmptyState, SubNavPills, formatDate } from '../components/ui';

const SUB_TABS = [
  { id: 'firewall', label: 'Firewall' },
  { id: 'logs', label: 'Access Logs' },
  { id: 'reports', label: 'Health Reports' },
];

export function SecurityPage({
  bannedIps,
  accessLogs,
  reportErrors,
  query,
  busyAction,
  onBanIp,
  onUnbanIp,
  onOpenReportPreview,
  onDispatchReport,
}) {
  const [sub, setSub] = useState('firewall');
  const [ipInput, setIpInput] = useState('');
  const [reasonInput, setReasonInput] = useState('');
  const q = (query || '').trim().toLowerCase();

  const submitBan = (e) => {
    e.preventDefault();
    const ip = ipInput.trim();
    if (!ip) return;
    onBanIp({ ip, reason: reasonInput.trim() || 'Manual admin ban' });
    setIpInput('');
    setReasonInput('');
  };

  const filteredBans = bannedIps.filter(
    (b) => !q || `${b.ip || ''} ${b.reason || ''}`.toLowerCase().includes(q)
  );
  const filteredLogs = accessLogs.filter(
    (l) => !q || `${l.ip || ''} ${l.status || ''}`.toLowerCase().includes(q)
  );

  return (
    <div className="space-y-4">
      <SubNavPills options={SUB_TABS} value={sub} onChange={setSub} />

      {sub === 'firewall' && (
        <div className="space-y-4">
          <form onSubmit={submitBan} className="squircle-surface p-4 sm:p-5 flex flex-col sm:flex-row gap-2">
            <input
              required
              value={ipInput}
              onChange={(e) => setIpInput(e.target.value)}
              placeholder="IP address to ban"
              className="liquid-glass-pill px-4 py-2 rounded-full text-xs font-mono-code text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50 sm:w-48"
            />
            <input
              value={reasonInput}
              onChange={(e) => setReasonInput(e.target.value)}
              placeholder="Reason (optional)"
              className="liquid-glass-pill flex-1 px-4 py-2 rounded-full text-xs text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-[#89ff00]/50"
            />
            <button
              type="submit"
              disabled={Boolean(busyAction)}
              className="px-4 py-2 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50 shrink-0"
            >
              Ban IP
            </button>
          </form>

          <section className="squircle-surface p-3 sm:p-4">
            <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
              Banned IPs ({filteredBans.length})
            </div>
            {filteredBans.length === 0 ? (
              <EmptyState
                icon={ShieldAlert}
                title="No banned IPs"
                description="Manually or automatically blocked IP addresses appear here."
              />
            ) : (
              <div className="divide-y divide-white/[0.06]">
                {filteredBans.map((b) => (
                  <div key={b.ip} className="px-2 py-3 flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <div className="text-sm font-mono-code font-medium text-white">{b.ip}</div>
                      <div className="text-xs text-slate-400 truncate">
                        {b.reason || 'Blocked'} · {formatDate(b.timestamp)}
                      </div>
                    </div>
                    <ConfirmButton
                      label="Unban"
                      confirmLabel="Remove"
                      icon={Trash2}
                      disabled={Boolean(busyAction)}
                      onConfirm={() => onUnbanIp(b.ip)}
                    />
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      )}

      {sub === 'logs' && (
        <section className="squircle-surface p-3 sm:p-4">
          <div className="px-2 pb-2 border-b border-white/[0.06] text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Access Logs ({filteredLogs.length})
          </div>
          {filteredLogs.length === 0 ? (
            <EmptyState
              icon={ShieldAlert}
              title="No access logs"
              description="Authentication and firewall events appear here."
            />
          ) : (
            <div className="divide-y divide-white/[0.05]">
              {filteredLogs.slice(0, 100).map((log, i) => (
                <div key={log.id || `${log.ip}-${i}`} className="px-2 py-2.5 flex items-center justify-between gap-3 text-xs">
                  <div className="min-w-0 flex items-center gap-3">
                    <span className="font-mono-code text-white">{log.ip}</span>
                    <span className="text-slate-400 truncate">{log.status}</span>
                  </div>
                  <time className="font-mono-code text-[11px] text-slate-500 shrink-0">
                    {formatDate(log.timestamp)}
                  </time>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {sub === 'reports' && (
        <section className="squircle-surface p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <FileText className="w-4 h-4 text-[#89ff00]" />
              <h2 className="text-sm font-semibold text-white">Daily Health Reports</h2>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onOpenReportPreview}
                className="liquid-glass-pill px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-200 cursor-pointer"
              >
                Preview
              </button>
              <button
                type="button"
                disabled={Boolean(busyAction)}
                onClick={onDispatchReport}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-xs font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
              >
                <Mail className="w-3.5 h-3.5" />
                Send now
              </button>
            </div>
          </div>
          <div className="divide-y divide-white/[0.06] text-xs">
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Total errors</span>
              <span className="font-mono-code text-white">{reportErrors?.total_error_count || 0}</span>
            </div>
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">SSH auth failures</span>
              <span className="font-mono-code text-white">{reportErrors?.ssh_auth_failures || 0}</span>
            </div>
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Systemd issues</span>
              <span className="font-mono-code text-white">{reportErrors?.systemd?.length || 0}</span>
            </div>
            <div className="py-2.5 flex items-center justify-between">
              <span className="text-slate-400">Nginx issues</span>
              <span className="font-mono-code text-white">{reportErrors?.nginx?.length || 0}</span>
            </div>
          </div>
        </section>
      )}
    </div>
  );
}
