# Nexus Fleet — Recorded Operational Issues

Last updated: 2026-12-26 (IST)

## 1. Single-Writer / Multiple-Readers DB Lock Under Severe Load — **MITIGATED**
- **Done:**
  - `db.rs`: `journal_mode=WAL`, `synchronous=NORMAL`, `busy_timeout=5000`, `temp_store=MEMORY`, `mmap_size=0` (prevents mmap bloat in `112m` containers), `wal_autocheckpoint=1000`.
  - Added `is_readonly_db_error()` and `retry_on_busy()` (3 jittered retries for transient `SQLITE_BUSY`/`SQLITE_LOCKED`).
  - Downgraded best-effort `track_visit` write errors on LiteFS read-only replicas (`cos`, `pro`) to `debug!`.
  - Hard Docker limits (`mem_limit == memswap_limit`) + Stalwart switched to SQLite (`~63–68 MiB`).
- **Inherent SQLite limit (remaining only if scale demands it):** Cross-VM writes still funnel through 1 primary. If real `SQLITE_BUSY` ever appears under heavy write load, move app DBs to Turso or managed Postgres.

## 2. No Promotion Escalation Matrix (Manual or Automatic) — **SOLVED (Manual)**
- **Done:**
  - Strict majority quorum, real `sysinfo` fitness scores, `expires_at_unix` lease expiry, `x-nexus-term` write fencing, 10s boot delay (`343451d`, `b5b5c0e`, `6aa3ea9`).
  - Full `Tier 0 → Tier 3` runbook documented in [PROMOTION_ESCALATION_MATRIX.md](file:///e:/Workspaces/core/nexus-fleet/docs/PROMOTION_ESCALATION_MATRIX.md).
- **Remaining before unattended auto-promotion:** Add an independent 3rd quorum voter outside Oracle Cloud + run one rehearsed failover/R2-restore game day.

## 3. Duplicate Infra Emails (3 at the Same Time) & Outdated Mail Content — **SOLVED**
- **Done:**
  - Leader-gated + atomic SQLite `singleton_jobs` claim (live on all 3 VMs, `b5b5c0e`).
  - Auto-responder leader-gated with exponential backoff (`6aa3ea9`).
  - Zero hardcoded emails/IPs/fake ratios (`REPORT_RECIPIENT_EMAIL=me@faizal.uk` pre-seeded on all 3 VMs).
  - Daily digest redesigned to exact `packages/nexus-ui` dark tokens (`#05070a`, `#0e1117`, `#89ff00`, `#232934`) with industrial-standard SRE Golden Signals, container table, service probes, real traffic/security counts, and backup/replication status.
- **Minor non-blocking item:** Re-create `me@faizal.uk` account/domain/DKIM on the fresh Stalwart SQLite DB on `my-mac`.
