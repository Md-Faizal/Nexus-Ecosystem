# Workspace Build & Compilation Policy

- **NEVER compile on the cluster VMs (`my-mac`, `cos`, `pro`)**: Under no circumstances run `cargo build`, `cargo check`, `npm run build`, `gcc`, or compiler tasks on the remote VMs.
- **Always build in GitHub Actions CI**: Release binaries and artifact generation belong in CI.
- If pre-verification is needed, test/compile locally, never on the production nodes.

# No Hardcoding & Dynamic Configuration Policy

- **NEVER hardcode or assume node names, IPs, ports, credentials, or static primary/standby roles** in application source code.
- **Always discover dynamically or read from configuration**: Cluster topology, peer endpoints, leader selection, and resource limits must be resolved dynamically via vote-based Quorum/Mesh or injected via environment variables, config files, or database settings.
- **One-time external seed scripts are allowed**: Initial cluster configuration and secrets may be pre-seeded using external setup scripts (e.g., `infra/scripts/seed-cluster-config.sh`) rather than embedding defaults in code.

# SDK-First Integration Policy

- **Prefer shared SDKs over duplicating integration code**: For cross-app capabilities (such as Nexus Auth, OIDC/SSO, WebAuthn/Passkeys, telemetry, or design-system components), build and consume a shared SDK package (e.g., `packages/nexus-auth`, `packages/nexus-ui`, `crates/nexus-libsql`) instead of copy-pasting raw `fetch()` calls, auth URLs, token handling, or cookie logic into individual apps.
- **No hardcoded service URLs or app IDs in consumers**: Apps should configure the SDK via environment/runtime config rather than hardcoding domains (like `https://faizal.uk/api/auth` or `https://auth.faizal.uk`).
- **Extend the SDK when a capability is missing**: If an associated app needs a new endpoint or helper (e.g., sessions, grants, devices, security questions, logout), add the method to the SDK once and reuse it everywhere rather than calling raw endpoints inline.
- **Never embed secrets in frontend SDKs**: Client-side SDKs are public code — never include secrets, internal service keys, or admin bypass logic in them.

# General Engineering Standards

- **Single Source of Truth & DRY**: Keep schemas, contracts, API clients, and configuration in one canonical location. Reuse or generate from that source rather than duplicating logic across services.
- **Immutable Artifacts & Reproducible Builds**: Build once in CI and run the exact same artifact everywhere. Do not hand-patch running environments or mount local files that shadow packaged builds.
- **Fail Loudly & Explicitly**: Never silently swallow errors (`|| true`, empty `catch` blocks). Log actionable context, return structured errors, and distinguish transient failures from invalid input.
- **Security by Least Privilege**: Bind internal services to loopback or private networks by default, validate inputs at boundaries, never commit secrets, and never leak internal keys into client bundles.
- **Explicit Limits & Graceful Degradation**: Set timeouts, connection pooling, and resource limits (CPU/memory) on every process and outbound network client.
- **Verify Before Shipping**: Run targeted lint, build, and test checks before committing. After deploying, verify real HTTP status codes and response bodies — not just that a process started.
