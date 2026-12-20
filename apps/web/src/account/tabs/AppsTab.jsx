import React from 'react';
import { Check, ExternalLink, Globe, Layers3, Plus, Trash2 } from 'lucide-react';
import {
  ConfirmButton,
  EmptyState,
  SectionError,
  formatDate,
  parseScopes,
  safeOriginFromUri,
} from '../components/ui';

export function AppsTab({ grants, apps, errors, advanced, busyAction, onRetry, onGrant, onRevoke }) {
  const firstPartyApps = apps.filter((a) => a.is_first_party);
  const thirdPartyApps = apps.filter((a) => !a.is_first_party);
  const grantedIds = new Set(grants.map((g) => g.app_id));
  const appById = new Map(apps.map((a) => [a.id, a]));

  return (
    <div className="space-y-5">
      {/* Connected Grants */}
      <section className="squircle-surface p-3 sm:p-4 space-y-2">
        <div className="flex items-center justify-between px-2 pb-2 border-b border-white/[0.06]">
          <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
            Authorized apps ({grants.length})
          </h2>
        </div>

        <SectionError message={errors.grants} onRetry={onRetry} />

        {!errors.grants && grants.length === 0 ? (
          <EmptyState
            icon={Layers3}
            title="No connected apps yet"
            description="Authorize any enabled Nexus ecosystem app below, or sign in to an app with Nexus SSO."
          />
        ) : (
          <div className="divide-y divide-white/[0.06]">
            {grants.map((grant) => {
              const scopes = parseScopes(grant.granted_scopes);
              const registered = appById.get(grant.app_id);
              const launchUrl = (registered?.allowed_redirect_uris || [])
                .map((uri) => safeOriginFromUri(uri))
                .find(Boolean);
              return (
                <article
                  key={grant.id}
                  className="px-2 py-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
                >
                  <div className="flex items-start gap-3 min-w-0">
                    <span className="h-9 w-9 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-[#89ff00]">
                      <Layers3 className="w-4 h-4" />
                    </span>
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-sm font-semibold text-white truncate">
                          {grant.app_name}
                        </span>
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-mono-code shrink-0 border ${
                            grant.is_first_party
                              ? 'bg-[#89ff00]/10 border-[#89ff00]/30 text-[#89ff00]'
                              : 'bg-sky-500/10 border-sky-500/25 text-sky-300'
                          }`}
                        >
                          {grant.is_first_party ? 'FIRST-PARTY' : 'THIRD-PARTY'}
                        </span>
                      </div>
                      <p className="text-xs text-slate-400 truncate">
                        {grant.description || grant.app_slug}
                      </p>
                      <div className="flex flex-wrap items-center gap-1.5 pt-1">
                        {scopes.map((scope) => (
                          <span
                            key={scope}
                            className="px-2 py-0.5 rounded-md text-[10px] font-mono-code bg-white/[0.04] border border-white/[0.07] text-slate-300"
                          >
                            {scope}
                          </span>
                        ))}
                        <span className="text-[11px] font-mono-code text-slate-500 ml-1">
                          Last used {formatDate(grant.last_used_at)}
                        </span>
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    {launchUrl && (
                      <a
                        href={launchUrl}
                        target="_blank"
                        rel="noreferrer"
                        aria-label={`Open ${grant.app_name}`}
                        className="liquid-glass-pill inline-flex items-center gap-1 px-3 py-1.5 rounded-full text-xs font-medium text-slate-200"
                      >
                        Open
                        <ExternalLink className="w-3 h-3 text-slate-400" />
                      </a>
                    )}
                    <ConfirmButton
                      label="Revoke"
                      confirmLabel="Remove access"
                      icon={Trash2}
                      disabled={Boolean(busyAction)}
                      onConfirm={() => onRevoke(grant)}
                    />
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      {/* Registered Ecosystem Apps */}
      {(firstPartyApps.length > 0 || thirdPartyApps.length > 0 || errors.apps) && (
        <section className="squircle-surface p-3 sm:p-4 space-y-3">
          <div className="px-2 pb-2 border-b border-white/[0.06] flex items-center justify-between">
            <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
              Nexus ecosystem apps ({apps.length})
            </h2>
          </div>

          <SectionError message={errors.apps} onRetry={onRetry} />

          {[
            { id: 'first', label: 'First-party', items: firstPartyApps },
            { id: 'third', label: 'Third-party', items: thirdPartyApps },
          ].map((group) => {
            if (group.items.length === 0) return null;
            return (
              <div key={group.id} className="space-y-1">
                <div className="px-2 text-[10px] font-mono-code uppercase tracking-wider text-slate-500">
                  {group.label}
                </div>
                <div className="divide-y divide-white/[0.05]">
                  {group.items.map((app) => {
                    const launchUrl = (app.allowed_redirect_uris || [])
                      .map((uri) => safeOriginFromUri(uri))
                      .find(Boolean);
                    const isAuthorized = grantedIds.has(app.id);
                    const isGranting = busyAction === `grant-add:${app.id}`;
                    return (
                      <div
                        key={app.id}
                        className="px-2 py-2.5 flex flex-wrap sm:flex-nowrap items-center justify-between gap-3"
                      >
                        <div className="flex items-center gap-3 min-w-0 flex-1">
                          <span className="h-8 w-8 rounded-xl bg-white/[0.04] border border-white/[0.08] flex items-center justify-center shrink-0 text-slate-300 overflow-hidden">
                            {app.icon_url ? (
                              <img src={app.icon_url} alt="" className="w-full h-full object-cover" />
                            ) : (
                              <Globe className="w-4 h-4" />
                            )}
                          </span>
                          <div className="min-w-0">
                            <div className="flex items-center gap-2 flex-wrap">
                              <span className="text-sm font-medium text-white truncate">
                                {app.name}
                              </span>
                              <span
                                className={`px-1.5 py-0.5 rounded-full text-[9px] font-mono-code border inline-flex items-center gap-1 ${
                                  isAuthorized
                                    ? 'bg-[#89ff00]/12 border-[#89ff00]/30 text-[#89ff00]'
                                    : app.is_enabled
                                    ? 'bg-white/[0.04] border-white/[0.09] text-slate-400'
                                    : 'bg-white/[0.03] border-white/[0.07] text-slate-500'
                                }`}
                              >
                                {isAuthorized && <Check className="w-2.5 h-2.5" />}
                                {isAuthorized ? 'AUTHORIZED' : app.is_enabled ? 'AVAILABLE' : 'PAUSED'}
                              </span>
                            </div>
                            <div className="text-xs text-slate-500 truncate">
                              {app.description || app.slug}
                              {advanced && launchUrl && (
                                <span className="font-mono-code text-slate-600"> · {launchUrl}</span>
                              )}
                            </div>
                          </div>
                        </div>

                        <div className="flex items-center gap-2 shrink-0">
                          {app.is_enabled && !isAuthorized && (
                            <button
                              type="button"
                              disabled={Boolean(busyAction)}
                              onClick={() => onGrant(app)}
                              className="inline-flex items-center gap-1 px-3 py-1 rounded-full text-[11px] font-semibold bg-[#89ff00] hover:bg-[#9eff2c] text-[#06080b] transition cursor-pointer disabled:opacity-50"
                            >
                              <Plus className="w-3 h-3" />
                              {isGranting ? 'Authorizing…' : 'Authorize'}
                            </button>
                          )}
                          {launchUrl && (
                            <a
                              href={launchUrl}
                              target="_blank"
                              rel="noreferrer"
                              aria-label={`Open ${app.name}`}
                              className="liquid-glass-pill inline-flex items-center gap-1 px-3 py-1 rounded-full text-[11px] font-medium text-slate-200 shrink-0"
                            >
                              Open
                              <ExternalLink className="w-3 h-3 text-slate-400" />
                            </a>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </section>
      )}
    </div>
  );
}
