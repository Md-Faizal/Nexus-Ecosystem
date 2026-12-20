import React, { useMemo, useState } from 'react';
import { Activity } from 'lucide-react';
import {
  EmptyState,
  SectionError,
  formatDate,
  formatRelativeTime,
  getDayBucket,
  readableEvent,
} from '../components/ui';

const FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'success', label: 'Success' },
  { id: 'alerts', label: 'Alerts' },
];

const BUCKET_ORDER = ['Today', 'Yesterday', 'Last 7 days', 'Earlier'];

export function ActivityTab({ activity, error, advanced, query, onRetry }) {
  const [filter, setFilter] = useState('all');
  const q = (query || '').trim().toLowerCase();

  const filtered = useMemo(() => {
    return activity.filter((item) => {
      if (filter === 'success' && item.status !== 'success') return false;
      if (filter === 'alerts' && item.status === 'success') return false;
      if (!q) return true;
      return `${readableEvent(item.event)} ${item.details || ''} ${item.status || ''}`
        .toLowerCase()
        .includes(q);
    });
  }, [activity, filter, q]);

  const grouped = useMemo(() => {
    const map = new Map();
    BUCKET_ORDER.forEach((b) => map.set(b, []));
    filtered.forEach((item) => {
      const bucket = getDayBucket(item.timestamp);
      if (!map.has(bucket)) map.set(bucket, []);
      map.get(bucket).push(item);
    });
    return BUCKET_ORDER.map((label) => ({ label, items: map.get(label) || [] })).filter(
      (g) => g.items.length > 0
    );
  }, [filtered]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2 px-1">
        <h2 className="text-xs font-mono-code uppercase tracking-wider text-slate-400">
          Security activity ({filtered.length})
        </h2>
        <div className="flex items-center gap-1.5">
          {FILTERS.map((f) => {
            const active = filter === f.id;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFilter(f.id)}
                className={`px-3 py-1 rounded-full text-xs font-medium transition cursor-pointer ${
                  active
                    ? 'bg-[#89ff00] text-[#06080b] font-semibold'
                    : 'liquid-glass-pill text-slate-300'
                }`}
              >
                {f.label}
              </button>
            );
          })}
        </div>
      </div>

      <SectionError message={error} onRetry={onRetry} />

      {!error && grouped.length === 0 ? (
        <EmptyState
          icon={Activity}
          title="No matching activity"
          description="Sign-ins, password resets, and token events appear here automatically."
        />
      ) : (
        <div className="space-y-4">
          {grouped.map((group) => (
            <section key={group.label} className="squircle-surface p-3 sm:p-4">
              <div className="px-2 pb-2 border-b border-white/[0.06] text-[11px] font-mono-code uppercase tracking-wider text-slate-500">
                {group.label}
              </div>
              <div className="divide-y divide-white/[0.05]">
                {group.items.map((item) => {
                  const ok = item.status === 'success';
                  return (
                    <article
                      key={item.id}
                      className="px-2 py-3 flex items-start justify-between gap-3"
                    >
                      <div className="flex items-start gap-3 min-w-0">
                        <span
                          className={`mt-1.5 h-2 w-2 rounded-full shrink-0 ${
                            ok ? 'bg-[#89ff00]' : 'bg-amber-400'
                          }`}
                        />
                        <div className="min-w-0">
                          <div className="text-sm font-medium text-white">
                            {readableEvent(item.event)}
                          </div>
                          <div className="text-xs text-slate-400 break-words">
                            {item.details || 'Nexus account event'}
                          </div>
                          {advanced && (
                            <div className="text-[10px] font-mono-code text-slate-600 mt-0.5">
                              {item.event} · {item.status} · {formatDate(item.timestamp)}
                            </div>
                          )}
                        </div>
                      </div>
                      <time
                        dateTime={item.timestamp}
                        title={formatDate(item.timestamp)}
                        className="text-[11px] font-mono-code text-slate-500 whitespace-nowrap shrink-0"
                      >
                        {formatRelativeTime(item.timestamp)}
                      </time>
                    </article>
                  );
                })}
              </div>
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
