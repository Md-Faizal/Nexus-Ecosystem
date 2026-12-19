# Nexus Agent CLI — Mini-Swarm & Immutable Registry Roadmap

> **Status:** Design & gap audit (source-verified on 2026-12-19)  
> **Scope:** `Md-Faizal/Nexus-Ecosystem` (`crates/nexus-protocol`, `apps/desktop`, `services/core-hub`) + CI/CD workflows across ecosystem repos.

---

## 1. Goal & Context

### Why this exists
During multi-VM production updates (`my-mac` and `cos`), **file-based rsync deploys over SSH** repeatedly caused drift:
- `cos` silently stayed on old builds when `SSH_HOST_VM2` was unset or direct SSH failed.
- `public/admin.html` drifted from `frontend/dist/assets/*` when `HOPSYNC` missed `public/`, causing HTTP `404` on hashed Vite bundles behind Cloudflare Tunnel.
- Stale asset hashes and missing directories broke `uca.faizal.uk` and `docs.faizal.uk` during refactors.

### Hardware constraint
Production VMs are **954 MB RAM** Oracle Ubuntu nodes running Docker, host Nginx, `cloudflared`, and SQLite/LiteFS.
- **Kubernetes / K3s:** Too heavy (control plane alone consumes ~350–500 MB RAM).
- **Recommended direction:** Build on top of the existing **Nexus Store / Rollout / Quorum** Rust stack so it acts as a lightweight **Docker Swarm + GHCR** equivalent with near-zero RAM overhead.

---

## 2. What Already Exists (~65% Complete)

The skeleton of a mini-Swarm + registry rollout engine is already implemented in Rust:

- **`crates/nexus-protocol/src/store.rs`** — `StoreAppSpec`, `NodeAppState`, `AppLifecycleAction` (`Install`, `Start`, `Stop`, `Restart`, `Uninstall`, `SyncState`, `Upgrade`), `AppInstallPayload`, `AppActionPayload`, `AppStatusReportPayload`, `DbSyncNoticePayload`.
- **`apps/desktop/src/modules/store_runner.rs`** — Local app registry (`~/.nexus/apps/installed.json`), atomic SQLite snapshot download (`PRAGMA quick_check` + backup pruning), atomic online SQLite backup upload, Docker Compose generation, `execute_app_install`, `execute_app_action`, `probe_app_health`, `run_disk_hygiene_pass`, Docker prereq checks/installer.
- **`services/core-hub/src/routes/control_plane/store_api.rs`** — `list_store_catalog`, `deploy_store_app`, `rollout_store_app` (`POST /api/store/apps/:id/rollout`), `dispatch_install_to_node`, `control_store_app`, secrets endpoints, quorum status/election/policy/litefs-promote, `download_app_snapshot`, `upload_app_snapshot`.

---

## 3. Source-Verified Gaps & Bugs

### Gap 1 — No Image Digest Pinning (Highest Impact)
- **Evidence:** `crates/nexus-protocol/src/store.rs:49` stores only `docker_image: String` (tag-based, e.g. `:latest`). `store_runner.rs:505-516` rewrites `image: base:target_ver` via string replace.
- **Problem:** Tags are mutable; two nodes pulling `:latest` or a re-pushed tag can still run different bytes.
- **Fix:**
  - Add `image_digest: Option<String>` (`sha256:...`) to `StoreAppSpec` and `RolloutPayload`.
  - Pull and pin `image@sha256:...` when a digest is provided.
  - Record the exact running digest in `InstalledAppRecord` and `AppStatusReportPayload`.

### Gap 2 — Non-Atomic / Broken Rollback in `Upgrade`
- **Evidence:** `apps/desktop/src/modules/store_runner.rs:505-518` overwrites `docker-compose.yml` **before** pulling or health-checking the new image.
- **Problem:** If `docker compose pull` (lines 526–533) or the standby probe (lines 570–573) fails, `docker-compose.yml` on disk remains pointing at the broken version. Any subsequent restart or `SyncState` runs the broken tag.
- **Fix:**
  - Write the candidate manifest to `docker-compose.yml.new` and preserve `docker-compose.yml.prev`.
  - Only atomically swap `.new` → `docker-compose.yml` **after** pull + health check + `up -d` succeed.
  - On failure, restore `.prev` and keep the old container running.

### Gap 3 — Shallow Blue/Green Readiness Probe
- **Evidence:** `apps/desktop/src/modules/store_runner.rs:548-575`:
  - Launches the standby container using bare `docker run -d -p 127.0.0.1:<port+1000>:<container_port> <img>` with **no env vars, no volumes, and no Docker network**.
  - Probes readiness via raw **`TcpStream::connect`** (line 563) instead of HTTP `/health` or Docker's native `HEALTHCHECK`.
- **Problem:** Real apps (`macos-server`, `personal-site-rust`) need env/DB mounts to boot cleanly, and a server returning HTTP `500` still passes a TCP connect check.
- **Fix:**
  - Add `health_path: Option<String>` (e.g. `"/health"` or `"/health/suite"`) and `health_timeout_secs: Option<u64>` to `StoreAppSpec`.
  - Pass the real env file / volumes (or a read-only probe compose overlay) to the standby container.
  - Verify HTTP 2xx on `health_path` (or `docker inspect` healthy state) before swapping.

### Gap 4 — No Registry Auth for Private GHCR Images
- **Evidence:** `store_runner.rs` invokes raw `docker compose pull` with no registry login step.
- **Problem:** Private `ghcr.io` packages fail to pull on fresh or unauthenticated VMs.
- **Fix:**
  - Store a scoped, read-only GHCR token (`read:packages`) in `core-hub` secrets (or per-registry config).
  - Have the agent authenticate cleanly via `docker login ghcr.io -u <user> --password-stdin` (never passing secrets as CLI args or hardcoding tokens).

### Gap 5 — Push-Only Commands (No Desired-State Reconciler)
- **Evidence:** `store_api.rs` pushes imperative commands (`Install`, `Upgrade`, `Start`) on rollout webhook.
- **Problem:** If a node is offline, misses a WebSocket frame, or restarts mid-rollout, it silently drifts until manually synced.
- **Fix:**
  - Add a Hub endpoint returning each node's **desired state**: `{ app_id -> { version, docker_image, image_digest, env_hash, desired_state: "running"|"stopped" } }`.
  - Add a periodic **reconciler loop** (every 30–60s) in the agent that compares desired vs local reality and converges automatically.

### Gap 6 — Snapshot Replication Auth (`403 Forbidden`)
- **Evidence:**
  - Live logs showed repeated `403 Forbidden` on `GET https://faizal.uk/api/snapshot/{personal-site-rust,stalwart-mail,macos-server}/*.db` from both `macos` and `container-of-souls`.
  - `download_app_snapshot` (`store_api.rs:730`) has no `403` check itself; the rejection comes from `services/core-hub/src/middleware.rs:146` (`"Unauthorized. Valid Nexus session token or active admin credential required."`).
  - `store_runner.rs:110-112` sends the same token in both `Authorization: Bearer` and `x-admin-pin`.
- **Fix:**
  - Introduce a dedicated, rotatable **machine identity / node bearer token** (scoped strictly to cluster sync & `/api/snapshot/*`, separate from human `ADMIN_PIN`).
  - Ensure all node agents pull snapshots using that token.

### Gap 7 — CI Workflows Still Use SSH Rsync
- **Evidence:** `MacOS-Web-and-App` and `Nexus-Ecosystem` workflows still build and rsync loose files to VMs over SSH instead of pushing immutable images to `ghcr.io` and notifying `core-hub`.
- **Fix:** Migrate each repo's deploy workflow to:
  ```text
  GitHub Actions -> docker build -> docker push ghcr.io/md-faizal/<app>:<sha>@sha256:...
                 -> POST https://faizal.uk/api/store/apps/<id>/rollout
                    { "version": "<sha>", "docker_image": "...", "image_digest": "sha256:..." }
                 -> All cluster nodes reconcile & pull identical digest
  ```

---

## 4. Target Architecture

```mermaid
flowchart LR
    CI["GitHub Actions (Build Once)"] -->|"push immutable digest"| GHCR["ghcr.io (Container Registry)"]
    CI -->|"POST /api/store/apps/:id/rollout"| Hub["Nexus core-hub (Desired State)"]
    NodeA["Node Agent (VM A)"] -->|"reconcile every 60s"| Hub
    NodeB["Node Agent (VM B)"] -->|"reconcile every 60s"| Hub
    NodeA -->|"docker pull @sha256"| GHCR
    NodeB -->|"docker pull @sha256"| GHCR
    NodeA -->|"atomic .new/.prev swap + HTTP /health"| AppsA["Running Containers"]
    NodeB -->|"atomic .new/.prev swap + HTTP /health"| AppsB["Running Containers"]
```

---

## 5. Recommended Implementation Order

1. **Fix `Upgrade` safety (`store_runner.rs`)**
   - Atomic `docker-compose.yml.new` / `.prev` with automatic rollback on pull, probe, or `up -d` failure.
   - HTTP `/health` readiness check with real env/volume config (or Docker `HEALTHCHECK`).
2. **Add `image_digest` + `health_path` (`store.rs`, `store_api.rs`, `store_runner.rs`)**
   - Update `StoreAppSpec`, `RolloutPayload`, SQLite `store_apps` table, and pull logic to pin by `@sha256:...`.
3. **Add desired-state reconciler loop**
   - Hub endpoint: `GET /api/store/desired-state` (scoped per node).
   - Agent loop: every 30–60s reconcile missing apps, digest drift, env hash drift, and stopped-vs-running state.
4. **Fix node snapshot auth (`middleware.rs`, `store_runner.rs`)**
   - Dedicated node machine token for `/api/snapshot/*` and desired-state polling (kills the `403` errors).
5. **Migrate CI workflows**
   - Start with one app (e.g. `docs-portal` or `personal-site-rust`) as a tiny `nginx:alpine` / runtime image in GHCR, verify zero-drift rollout on both VMs, then migrate `macos-server` and remove brittle SSH rsync steps.

---

## 6. Policy Reminders (`GEMINI.md`)

- **Never compile on cluster VMs (`my-mac`, `cos`, `pro`)** — always build images and binaries in GitHub Actions CI.
- **Never hardcode node names, IPs, ports, credentials, or static primary/standby roles** — discover dynamically via Quorum/Mesh or read from config/env/DB.
