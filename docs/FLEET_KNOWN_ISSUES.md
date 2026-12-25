# Nexus Fleet — Recorded Operational Issues

Recorded: 2026-12-25 (IST)

## 1. Single-Writer / Multiple-Readers DB Lock Under Severe Load
- **Problem:** SQLite allows only one active writer at a time per database file. Under heavy concurrent write load or stalls, other writers/requests can hit `SQLITE_BUSY` / DB lock contention and time out behind the single primary (`my-mac`).
- **Scope:** App SQLite DBs (`messages.db`, `cluster_hub.db`, `MacOS.db`) and `stalwart.db` (single writer on `my-mac`).
- **Follow-up options:**
  - Verify/tune SQLite `WAL` mode, `synchronous=NORMAL`, `busy_timeout=5000`, short write transactions, and hot-column indexes.
  - Evaluate native Turso (`tursodatabase/turso`) MVCC (`BEGIN CONCURRENT`) for local write concurrency, or a managed external DB (Turso Cloud / Neon / Supabase) for zero-touch multi-VM writes.

## 2. No Promotion Escalation Matrix (Manual or Automatic)
- **Problem:** There is no documented or enforced escalation matrix defining how and when a standby node (`cos` or `pro`) is promoted if `my-mac` goes down or degrades — neither a rehearsed manual runbook nor a fenced automatic failover policy.
- **Current gap:**
  - `my-mac` and `cos` are both in Oracle Cloud (losing Oracle leaves `pro` with 1/3 votes).
  - `POST /api/quorum/litefs-promote` exists, but lacks automatic lease/epoch fencing against a recovering old primary (split-brain risk).
- **Follow-up options:**
  - **Short-term:** Define & rehearse a manual promotion runbook (`cos` promotion + failback steps).
  - **Long-term:** Add an independent 3rd quorum voter outside Oracle, enforce monotonic epoch fencing, and gate traffic with L7 health checks before enabling full automatic promotion.

## 3. Duplicate Infra Emails (3 at the Same Time) & Outdated Mail Content
- **Problem:** All 3 VMs (`my-mac`, `cos`, `pro`) independently send the same scheduled infrastructure/health email at the same time, resulting in 3 duplicate emails per cycle.
- **Secondary issue:** The email template/content itself needs to be updated (reflecting the current GHCR + SQLite Stalwart + R2 backup + 3-VM fleet setup, removing stale references).
- **Follow-up options:**
  - Gate scheduled health-report emails to send **only from the elected primary/leader node** (e.g., `NODE_ROLE=primary` or Quorum leader check) so only **1** consolidated email is sent per cycle.
  - Refresh the HTML email template in `services/core-hub/src/health.rs` to match the current architecture and remove outdated labels.
