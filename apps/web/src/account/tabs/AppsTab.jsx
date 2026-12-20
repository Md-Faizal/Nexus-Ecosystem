import React from 'react';
import { Layers3, Trash2 } from 'lucide-react';
import {
  ConfirmActionButton,
  EmptyState,
  SectionError,
  formatDate,
  parseScopes,
} from '../accountHelpers';

export function AppsTab({ grants, error, busyAction, onRetry, onRevoke }) {
  return (
    <div className="space-y-4 content-in">
      <div className="flex items-center justify-between px-1">
        <div>
          <p className="text-[11px] font-mono uppercase tracking-[0.14em] text-slate-500 dark:text-slate-400">
            Connected apps ({grants.length})
          </p>
        </div>
      </div>

      <SectionError message={error} onRetry={onRetry} />

      {!error && grants.length === 0 ? (
        <EmptyState
          icon={Layers3}
          title="No connected apps"
          description="Apps you authorize with Nexus appear here with their scopes."
        />
      ) : (
        <div className="squircle-surface overflow-hidden divide-y divide-slate-900/[0.06] dark:divide-white/[0.06]">
          {grants.map((grant) => (
            <article key={grant.id} className="p-4 sm:p-5 flex flex-col sm:flex-row sm:items-center gap-3 sm:gap-4">
              <div className="w-10 h-10 rounded-full liquid-glass-circle text-[#3f7d00] dark:text-[#89ff00] shrink-0 pointer-events-none">
                <Layers3 className="w-4 h-4" />
              </div>

              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="text-sm font-semibold text-slate-900 dark:text-white truncate">
                    {grant.app_name}
                  </h3>
                  <span className="px-2 py-0.5 rounded-full text-[10px] font-mono uppercase bg-slate-900/[0.05] dark:bg-white/[0.06] text-slate-500 dark:text-slate-400">
                    {grant.is_first_party ? 'First-party' : 'Third-party'}
                  </span>
                </div>
                <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                  {grant.description || grant.app_slug}
                </p>
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1 mt-1.5 text-[11px] font-mono text-slate-500 dark:text-slate-400">
                  <span>Scopes: {parseScopes(grant.granted_scopes)}</span>
                  <span>Last used: {formatDate(grant.last_used_at)}</span>
                </div>
              </div>

              <ConfirmActionButton
                label="Revoke"
                confirmLabel="Remove access"
                icon={Trash2}
                disabled={Boolean(busyAction)}
                onConfirm={() => onRevoke(grant)}
              />
            </article>
          ))}
        </div>
      )}
    </div>
  );
}
