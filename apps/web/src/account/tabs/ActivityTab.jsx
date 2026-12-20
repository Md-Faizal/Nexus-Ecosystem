import React, { useMemo, useState } from 'react';
import { Activity } from 'lucide-react';
import { EmptyState, SectionError, formatDate, readableEvent } from '../accountHelpers';

const FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'success', label: 'Success' },
  { id: 'warning', label: 'Alerts' },
];

export function ActivityTab({ activity, error, onRetry }) {
  const [filter, setFilter] = useState('all');

  const filtered = useMemo(() => {
    if (filter === 'all') return activity;
    if (filter === 'success') return activity.filter((item) => item.status === 'success');
    return activity.filter((item) => item.status !== 'success');
  }, [activity, filter]);

  return (
    <div className="space-y-4 content-in">
      <div className="flex flex-wrap items-center justify-between gap-2 px-1">
        <p className="text-[11px] font-mono uppercase tracking-[0.14em] text-slate-500 dark:text-slate-400">
          Recent activity ({filtered.length})
        </p>

        <div className="flex items-center gap-1.5">
          {FILTERS.map((f) => {
            const active = filter === f.id;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFilter(f.id)}
                className={`px-3 py-1 rounded-full text-xs font-medium transition-colors cursor-pointer ${
                  active
                    ? 'bg-[#89ff00] text-[#06080b] font-semibold'
                    : 'liquid-glass-pill text-slate-600 dark:text-slate-300'
                }`}
              >
                {f.label}
              </button>
            );
          })}
        </div>
      </div>

      <SectionError message={error} onRetry={onRetry} />

      {!error && filtered.length === 0 ? (
        <EmptyState
          icon={Activity}
          title="No matching activity"
          description="Sign-ins and security events appear here as Nexus records them."
        />
      ) : (
        <div className="squircle-surface overflow-hidden divide-y divide-slate-900/[0.06] dark:divide-white/[0.06]">
          {filtered.map((item) => {
            const ok = item.status === 'success';
            return (
              <article key={item.id} className="p-4 flex items-start gap-3">
                <span
                  className={`mt-1.5 w-2 h-2 rounded-full shrink-0 ${
                    ok ? 'bg-emerald-500' : 'bg-amber-500'
                  }`}
                />
                <div className="min-w-0 flex-1">
                  <h3 className="text-sm font-medium text-slate-900 dark:text-white">
                    {readableEvent(item.event)}
                  </h3>
                  <p className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 break-words">
                    {item.details || 'Nexus account event'}
                  </p>
                </div>
                <time
                  dateTime={item.timestamp}
                  className="text-[11px] font-mono text-slate-500 dark:text-slate-400 whitespace-nowrap shrink-0"
                >
                  {formatDate(item.timestamp)}
                </time>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
