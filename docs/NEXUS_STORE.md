# Nexus Store — Architecture, Operations & Reference

The **Nexus Store** is the distributed Docker + SQLite workload distribution, lifecycle, and failover system across the Nexus Fleet (`my-mac`, `cos`, `pro`, and connected edge/workstation nodes).

---

## 1. Catalog & Seeded Workloads

Seeded in [db.rs](file:///e:/Workspaces/core/nexus-fleet/services/core-hub/src/db.rs#L863-L1020) (`seed_store_apps`):

| App ID | Name | Category | Version | Image | Core-3 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `personal-site-rust` | Personal Site & Nexus Core Hub | `core` | `0.1.0` | `ghcr.io/md-faizal/personal-site-rust:latest` | Yes |
| `macos-server` | macOS Business Suite | `core` | `1.0.0` | `ghcr.io/fazztronic/macos-server:latest` | Yes |
| `stalwart-mail` | Stalwart Mail Server | `core` | `latest` | `stalwartlabs/stalwart:latest` | Yes |
| `threater-app` | Threater Virtual Cinema | — | `1.0.0` | — | No |
| `mc-manager` | Minecraft Server Manager | — | `1.21.4` | — | No |
| `cs-panel` | CS Panel | — | `1.6.0` | — | No |
| `bloomberg-terminal` | Bloomberg Terminal | — | `1.0.0` | — | No |

---

## 2. Control Plane & API (`services/core-hub`)

Implemented in [store_api.rs](file:///e:/Workspaces/core/nexus-fleet/services/core-hub/src/routes/store_api.rs) and [quorum.rs](file:///e:/Workspaces/core/nexus-fleet/services/core-hub/src/quorum.rs):

- **`GET /api/store/apps`** — Returns all Store apps, per-node installation states (`node_installed_apps`), and current `OverflowThresholds`.
- **`POST /api/store/apps/:app_id/deploy`** — Deploys an app to `node_id` (or runs `elect_leader_for_scope` if `node_id` is omitted).
  - Delivers scoped secrets (`get_app_secrets_map`), plus `JWT_SECRET` and `RESEND_API_KEY` automatically for authenticated Core-3 nodes.
  - **Cross-Hub Forwarding**: If the target node's WebSocket is connected to a peer `core-hub` (e.g. `cos` vs `my-mac`), the receiving hub forwards the deploy over `state.config.peer_endpoints` with `x-nexus-forwarded: 1`.
  - If the target node is offline across all hubs, records `pending_upgrade_version` in `node_installed_apps` for install on reconnect.
- **`POST /api/store/apps/:app_id/action`** — Executes `install`, `start`, `stop`, `restart`, `uninstall`, `sync`/`sync_state`, `upgrade`/`update`, or `failover` (also cross-hub forwarded via `peer_endpoints`).
- **`POST /api/store/apps/:app_id/rollout`** — Updates version/image in `store_apps` and dispatches upgrades across all nodes where the app is installed.

### Quorum Eligibility Rules (`crates/nexus-protocol/src/quorum.rs`)
Implemented in `select_best_candidate` ([quorum.rs](file:///e:/Workspaces/core/nexus-fleet/crates/nexus-protocol/src/quorum.rs#L329-L371)):
- Excludes offline nodes and `MobileAmbient` witnesses.
- Normalizes architectures (`amd64` / `x86_64` / `x64` → `x86_64`; `arm64` / `aarch64` → `aarch64`).
- For `is_core_three` apps (`personal-site-rust`, `macos-server`, `stalwart-mail`), non-cloud edge nodes are only eligible when `survivor_opt_in == true` **and** either all cloud nodes are offline or `overflow_active == true`.
- Note: Store app deployments (`app_id.is_some()`) require a live `nexus-agent` WebSocket session on the target node (`quorum.rs` line 250).

---

## 3. Agent Execution & Local Layout (`apps/desktop`)

Implemented in [store_runner.rs](file:///e:/Workspaces/core/nexus-fleet/apps/desktop/src/modules/store_runner.rs) and [client.rs](file:///e:/Workspaces/core/nexus-fleet/apps/desktop/src/mesh/client.rs#L340-L359):

### Local Storage Paths
- **Windows**: `%USERPROFILE%\.nexus\apps\<app_id>\`
- **Linux / macOS**: `$HOME/.nexus/apps/<app_id>/`
- **Registry**: `<apps_root_dir>/installed.json`
- Inside each `<app_id>/`:
  - `.env` (`0600` on Unix)
  - `docker-compose.yml`
  - `data/` (SQLite DBs pulled from `/api/snapshot/:app_id/:db_name` with SHA-256 verification)

### Lifecycle Mechanics
1. **Install (`execute_app_install`)**:
   - Validates host architecture against `supported_arches`.
   - Writes `.env` and pulls SQLite snapshots.
   - Generates `docker-compose.yml`.
   - Runs `check_docker_prerequisites()`. If Docker & Compose v2 are ready, runs `docker compose pull`, `docker compose up -d --remove-orphans`, and `docker image prune -f`; otherwise stages files offline and reports the prerequisite gap.
2. **Blue/Green Upgrade (`AppLifecycleAction::Upgrade`)**:
   - Pulls the new image first while the active container keeps serving.
   - Spins up a temporary standby container (`nexus-<app_id>-green` on `host_port + 1000`) and verifies TCP readiness before swapping the primary container.
3. **Uninstall (`uninstall_local_app`)**:
   - Stops & removes containers (`docker compose down`).
   - Preserves `data/*.db` by default; deletes the entire app folder only when `purge` is enabled.

---

## 4. Docker Prerequisite Detection & Auto-Install

Implemented in [store_runner.rs](file:///e:/Workspaces/core/nexus-fleet/apps/desktop/src/modules/store_runner.rs#L1078-L1200):
- **`check_docker_prerequisites()`** checks `docker --version`, `docker compose version`, `docker info`, `git --version`, and `ssh -V`.
- **`install_docker_prerequisites()`**:
  - **Windows**: Installs `Docker.DockerDesktop` via `winget` or launches `Docker Desktop.exe`.
  - **Linux**: Runs `curl -fsSL https://get.docker.com | sudo sh && sudo systemctl enable --now docker`.
  - **macOS**: Installs via `brew install --cask docker` and launches `Docker.app`.

---

## 5. User Interfaces (GUI, CLI, Web Admin)

### Desktop GUI (`apps/desktop/src/gui/views/store.rs`)
- **Defaults to Current Device (`This PC`)** ([native_app.rs](file:///e:/Workspaces/core/nexus-fleet/apps/desktop/src/gui/native_app.rs#L106-L147)).
- **Google Play-Style `INSTALL ON DEVICE` Selector**: Lists `This PC` and all registered nodes with `ONLINE`/`OFFLINE`, `COMPATIBLE`/`INCOMPATIBLE`, and `INSTALLED`/`NOT INSTALLED` badges (plus `Auto (Quorum)`).
- **Prerequisite Check Banner**: Shows `Install / Start Docker` and `Re-check` buttons whenever Docker/Compose is missing or stopped.

### CLI (`apps/desktop/src/main.rs`)
```powershell
nexus store list
nexus store install <app_id> [--node <node_id>] [--no-start]
nexus store start|stop|restart|failover <app_id> [--node <node_id>]
nexus store uninstall <app_id> [--node <node_id>] [--purge]
nexus store logs <app_id> [--tail 100]
nexus store test <app_id>
nexus store open|launch <app_id>
nexus doctor [--fix]
nexus provision <user@host> [-i <key>] [--password <pass>] [--cf-token <token>]
```

### Web Admin (`apps/web/src/admin/components/StoreQuorumSection.jsx`)
- Displays the Store catalog, Quorum governance controls, node software/version inventory matrix (`fleetNodes`), and secret management.

---

## 6. Registered Cloud Nodes & Workloads

All 3 cloud VMs run `nexus-agent.service` (`ws://127.0.0.1:3002/api/mesh/ws`) and have their workloads registered in `node_installed_apps`:

| Cloud VM | Node ID | Registered Apps / Games |
| :--- | :--- | :--- |
| `my-mac` | `linux-macos-d5f7ea7a` | `personal-site-rust` (`0.1.0`), `macos-server` (`1.0.0`), `stalwart-mail` (`latest`) |
| `cos` | `linux-container-of-souls-8aba82b4` | `personal-site-rust` (`0.1.0`), `macos-server` (`1.0.0`), `threater-app` (`1.0.0`) |
| `pro` | `linux-prometheus-21727930` | `personal-site-rust` (`0.1.0`), `mc-manager` (`1.21.4`) |
