# Engineering Diary: Nexus Ecosystem Separation, Refactor & Unified Theme Playbook

> **Target:** Separate the monolithic `nexus-fleet` codebase into clean, single-responsibility services, packages, and directories, and enforce one unified design system across **Portfolio**, **Web Admin**, **Desktop CLI/GUI**, and **Android Mobile**.
>
> **Non-Negotiable Rules:**
> 1. **Zero Production Regression:** Refactor incrementally using clear boundaries; never break live `faizal.uk`, `mail.faizal.uk`, or active Quorum/Tailscale/LiteFS nodes.
> 2. **No Remote Compilation:** Never compile on cluster VMs (`my-mac`, `cos`, `pro`); build locally for verification and in GitHub Actions CI for releases.
> 3. **No Hardcoding:** Node names, IPs, ports, and secrets always come from configuration or dynamic discovery.
> 4. **Clean, Descriptive, Real-Time UIs:** Every surface uses real-time data, minimal chrome, responsive layouts, and shared design tokens.
>
> **Status:** Phase 1 Complete (Unified Design Tokens) — Ready for Phase 2  
> **Status:** Phase 4 Active (`apps/desktop` Headless Agent / GUI Split + `nexus-config` Wired)  
> **Initiated:** 2026-12-06  
> **Primary Tracking File:** `docs/NEXUS_ECOSYSTEM_REFACTOR_AND_THEME_DIARY.md`

---

## 1. Why This Refactor Is Needed

Currently, the repository mixes four distinct products inside overlapping folders and binaries:

1. **Public Portfolio & CMS** (`faizal.uk` Three.js site, projects, profile history, contact form, mail auto-responder)
2. **Identity Provider (IdP)** (OIDC/OAuth2, JWT/JWKS, device flow, magic links, PINs)
3. **Infrastructure Control Plane** (`core-hub` fleet WebSocket, score-weighted Quorum, Store catalog, 1-click VM provisioner, OCI allocator, health reports)
4. **Node Agent & Desktop GUI** (`apps/desktop` combining a headless daemon, CLI, `egui` GUI, LAN HTTP server, and Watchdog)

This coupling makes it hard to change one surface without risking the others, duplicates cluster UI logic across Web Admin and Desktop GUI, and scatters theme colors/fonts across four incompatible implementations.

---

## 2. Target Monorepo Directory Structure

```text
nexus-fleet/
├── crates/                          # Shared pure-Rust libraries
│   ├── nexus-protocol/              # Wire frames, Quorum math, Store specs
│   ├── nexus-theme/                 # Shared Rust color/spacing/typography tokens (egui + CLI ANSI)
│   └── nexus-config/                # Unified node config schema (~/.nexus/agent.json & /etc/nexus/agent.json)
│
├── packages/                        # Shared frontend/design assets
│   └── design-tokens/               # Single source of truth (tokens.json -> CSS vars, Kotlin, Rust)
│
├── services/                        # Backend & headless server services
│   ├── control-plane/               # (Extracted from core-hub) Fleet WS, Quorum, Store, Provisioner, LiteFS lease
│   ├── auth-idp/                    # OIDC/OAuth2/JWKS/Device-Flow/Magic-Link service (or crate)
│   └── portfolio-api/               # Public portfolio, projects, profile pics, contact & auto-responder
│
├── apps/
│   ├── portfolio-web/               # Public portfolio SPA (faizal.uk)
│   ├── admin-web/                   # Infrastructure Control Plane SPA (nexus.faizal.uk / /admin)
│   ├── nexus-agent/                 # Headless node daemon + CLI (Docker, Watchdog, Tailscale, LAN fallback, LiteFS)
│   ├── nexus-desktop/               # Minimal egui Desktop GUI (reads from local agent + control-plane API)
│   └── mobile/                      # Android Jetpack Compose app (aligned to packages/design-tokens)
│
├── infra/                           # Deployment, Tailscale, LiteFS, Nginx, and CI scripts
│   ├── config/                      # faizal.uk.conf, litefs.yml, watchdog.example.json
│   └── scripts/                     # tailscale-mesh-join.sh, seed-cluster-config.sh, failover drills
│
├── tools/                           # Developer & chaos testing utilities
│   └── nexus-hammer/                # Load & failover chaos generator
│
└── docs/                            # Architecture specs & engineering diaries
```

### Key Boundary Rules
* **Control Plane vs. Node Agent:** `services/control-plane` owns global cluster state, Quorum coordination, Store catalog, and OIDC auth. `apps/nexus-agent` owns local node execution (Watchdog Blue/Green switching, Docker, Tailscale/LAN bridge, LiteFS candidate health).
* **Desktop GUI (`apps/nexus-desktop`):** Focused strictly on local workstation operations (local AI chat, local Docker/Store status, Watchdog slot status, Tailscale peer check) and links to `admin-web` for fleet-wide CMS, Mail, Analytics, and Reports.
* **Portfolio Isolation:** `apps/portfolio-web` + `services/portfolio-api` can be restarted or redeployed without touching Quorum, Auth, or Fleet WebSockets.

---

## 3. Unified Design System: "Nexus Obsidian"

All four surfaces (**Portfolio**, **Web Admin**, **Desktop CLI/GUI**, **Android Mobile**) currently use mismatched palettes (`#89FF00` in Web Admin, `#55FF00` in Android, `#10B981` without brand lime in Desktop GUI, and separate CSS in Portfolio).

From this point forward, **all four surfaces share one token table** anchored on `apps/mobile/DESIGN_LANGUAGE.md`:

### 3.1 Core Color Tokens

| Token Name | Dark (OLED Primary) | Light (Optional Web/Mobile) | Usage |
| :--- | :--- | :--- | :--- |
| `bg.void` | `#000000` | `#FFFFFF` | Root background across Android, Desktop, Web |
| `bg.rail` | `#07070A` | `#F8FAFC` | Sidebars, navigation rails |
| `bg.card` | `#121316` | `#F8FAFC` | Primary cards, auth sheets |
| `bg.elevated` | `#1A1C20` | `#FFFFFF` | Inputs, nested rows, active tiles |
| `bg.glass` | `rgba(20, 21, 25, 0.72)` | `rgba(248, 250, 252, 0.78)` | Floating nav bars, modals (with subtle backdrop blur) |
| `border.subtle` | `rgba(255, 255, 255, 0.08)` | `rgba(15, 23, 42, 0.08)` | Hairline dividers, resting borders |
| `border.strong` | `rgba(255, 255, 255, 0.16)` | `rgba(15, 23, 42, 0.16)` | Focused inputs, active cards |
| `text.primary` | `#FAFAFC` | `#0F172A` | Headings, primary metrics |
| `text.secondary` | `#A1A1AF` | `#475569` | Labels, descriptions |
| `text.muted` | `#5C5C6A` | `#94A3B8` | Timestamps, metadata, hints |
| `brand.lime` | `#55FF00` | `#3FD100` | FZ monogram, primary brand accent, active Quorum leader |
| `semantic.success` | `#22C55E` | `#16A34A` | Online nodes, healthy slots, passing checks |
| `semantic.info` | `#38BDF8` | `#0284C7` | Tailscale mesh, sync activity, info badges |
| `semantic.warning` | `#F59E0B` | `#D97706` | Standby/overflow, circuit breaker cooldown |
| `semantic.danger` | `#EF4444` | `#DC2626` | Offline nodes, failed probes, destructive actions |
| `semantic.ai` | `#A78BFA` | `#7C3AED` | Ollama/AI inference & VRAM indicators |

### 3.2 Layout, Typography & Motion Standards
* **Typography:** Clean geometric sans-serif (`Inter` / system UI) for labels + monospace (`JetBrains Mono` / system mono) for IPs, ports, terms, fitness scores, and logs.
* **Radius Scale:** `8px` (buttons/inputs), `12px` (nested rows), `16px` (cards), `9999px` (status pills & circular controls).
* **No Heavy Drop Shadows on Dark Chrome:** Use `1px` (`0.75dp` on Android) subtle borders instead of grey shadows on dark surfaces.
* **Responsive Breakpoints:**
  * Compact (`< 680px`): 1-column stack, compact badges.
  * Medium (`680px – 1039px`): 2-column grid.
  * Wide (`>= 1040px`): Multi-column mission-control layout.

---

## 4. Phased Execution Checklist

We will execute one phase at a time, testing and verifying after each phase:

### Phase 0: Baseline & Diary (Current)
- [x] Document target directory layout, unified theme tokens, and phased migration plan in `docs/NEXUS_ECOSYSTEM_REFACTOR_AND_THEME_DIARY.md`.

### Phase 1: Unified Design Tokens Across All 4 Surfaces
- [x] Create `packages/design-tokens/tokens.json` as the single source of truth.
- [x] Generate/sync CSS variables (`apps/web/src/shared/tokens.css`) and update Web Admin (`#89ff00` -> `#55ff00`, `#121316` / `#000000`) and Portfolio (`index.css`).
- [x] Create `crates/nexus-theme` and update `apps/desktop/src/gui/theme.rs` to consume the exact `Nexus Obsidian` palette (`#000000`, `#121316`, `#1A1C20`, `#55FF00`, `#22C55E`, `#38BDF8`, `#EF4444`).
- [x] Verify `apps/mobile` (`NexusTheme.kt`) matches 1:1 with `tokens.json`.

### Phase 2: Separate `apps/web` into `apps/portfolio-web` and `apps/admin-web`
- [ ] Split `apps/web/src/portfolio/` and `apps/web/src/admin/` into clean standalone build targets with shared `packages/design-tokens`.
- [ ] Remove duplicate/dead assets and legacy HTML prototypes from `apps/web` root.
- [ ] Verify both Vite builds (`portfolio` and `admin`) produce clean, minimal bundles.

### Phase 3: Split `services/core-hub` Modules Cleanly
- [ ] Separate `services/core-hub/src/` into clear bounded modules/crates:
  * `crates/nexus-auth` (OIDC, JWT, device flow, magic links)
  * `services/portfolio-api` (projects, profile pics, contact messages, auto-responder)
  * `services/control-plane` (Fleet WS, Quorum, LiteFS promotion, Store, VM provisioner, health reports)
- [ ] Keep HTTP path compatibility (`/api/*`, `/oauth/*`, `/admin/*`) via Nginx or router composition so existing clients never break.

### Phase 4: Separate `apps/desktop` into `apps/nexus-agent` (Daemon/CLI) & `apps/nexus-desktop` (GUI)
- [ ] Extract `modules/` (Docker, Watchdog, Tailscale, mDNS fallback, LAN peer, Survivor, Store runner, Tunnel) into `apps/nexus-agent` (or shared library crate).
- [ ] Keep `apps/nexus-desktop` as a thin, fast `egui` UI that talks to the local `nexus-agent` + `control-plane` API.
- [ ] Consolidate `~/.nexus/watchdog.json`, `~/.nexus/survivor.json`, and `config.json` into a single `crates/nexus-config` schema.
### Phase 4: Separate `apps/desktop` into Headless Agent & Optional Desktop GUI
- [x] Gate `gui` behind an optional Cargo feature (`default = ["hub", "gui"]`, `gui = ["dep:eframe"]`) so cloud servers can build pure headless `nexus` binaries (`--no-default-features --features hub`).
- [x] Wire `crates/nexus-config` (`UnifiedNodeConfig`) into `AgentConfig::to_unified()` / `sync_unified_config()`.
- [ ] Physically split `apps/nexus-agent` and `apps/nexus-desktop` once CI workflows are updated.

### Phase 5: Clean & Minimal UI Polish Pass
- [ ] Audit every tab in `admin-web` (`ClusterTab`, `ServicesTab`, `SecurityTab`, `ReportsTab`, `AiStudioTab`, `SettingsTab`) for real-time data, consistent spacing, mobile responsiveness, and zero hardcoded node names/IPs.
- [ ] Audit every view in `nexus-desktop` (`overview`, `cluster`, `store`, `ai_studio`, `telemetry`, `diagnostics`) to match the unified theme and responsive layout tiers.

### Phase 6: End-to-End Live Production Verification
- [ ] Join `potato-pro` and all cloud VMs (`my-mac`, `cos`, `pro`) to Tailscale via `infra/scripts/tailscale-mesh-join.sh`.
- [ ] Deploy LiteFS + Unified Rust Watchdog (`nexus watchdog run`) on cloud nodes via GitHub Actions CI.
- [ ] Run live chaos drills:
  1. Single cloud VM power-off/reboot (`my-mac` down -> `cos` promotes LiteFS + Quorum + Nginx).
  2. Double cloud VM outage (`my-mac` + `cos` down -> `pro` or `potato-pro` Edge Survivor takes over).
  3. `nexus-hammer` load under `docker pause` / `docker kill` to verify zero split-brain and clean recovery.

---

## 5. Progress Log

| Date | Phase | Summary of Work |
| :--- | :--- | :--- |
| **2026-12-06** | Pre-Refactor | Implemented Tailscale discovery + auto-join, fail-closed LAN auth, unified Rust Watchdog (`nexus watchdog`), LiteFS config + `/quorum/litefs-promote`, fixed `potato-pro` Docker prerequisite detection, and added real-time Quorum/Tailscale/Watchdog UIs. |
| **2026-12-06** | Phase 0 | Created this engineering diary (`docs/NEXUS_ECOSYSTEM_REFACTOR_AND_THEME_DIARY.md`) with target monorepo structure, unified `Nexus Obsidian` design tokens, and 6-phase execution plan. |
| **2026-12-06** | Phase 1 | Created `packages/design-tokens/tokens.json`, `apps/web/src/shared/tokens.css`, and `crates/nexus-theme`; aligned `apps/desktop/src/gui/theme.rs`, `admin.css`, `portfolio/index.css`, and `ClusterTab.jsx` to Android's `Nexus Obsidian` palette (`#000000`, `#121316`, `#55FF00`). |
| **2026-12-06** | Phase 2–3 | Moved 10 scratch files from `apps/web/` to `archive/web-3d-scratch/`; extracted `crates/nexus-auth` and `crates/nexus-config`; split `services/core-hub/src/routes/` into `portfolio/`, `control_plane/`, and `admin/` submodules. |
| **2026-12-06** | Phase 4 | Split `apps/desktop` into optional `gui` Cargo feature (`--no-default-features --features hub` builds headless) and wired `crates/nexus-config` into `AgentConfig`. |
