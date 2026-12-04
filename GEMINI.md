# Workspace Build & Compilation Policy

- **NEVER compile on the cluster VMs (`my-mac`, `cos`, `pro`)**: Under no circumstances run `cargo build`, `cargo check`, `npm run build`, `gcc`, or compiler tasks on the remote VMs.
- **Always build in GitHub Actions CI**: Release binaries and artifact generation belong in CI.
- If pre-verification is needed, test/compile locally, never on the production nodes.

# No Hardcoding & Dynamic Configuration Policy

- **NEVER hardcode or assume node names, IPs, ports, credentials, or static primary/standby roles** in application source code.
- **Always discover dynamically or read from configuration**: Cluster topology, peer endpoints, leader selection, and resource limits must be resolved dynamically via vote-based Quorum/Mesh or injected via environment variables, config files, or database settings.
- **One-time external seed scripts are allowed**: Initial cluster configuration and secrets may be pre-seeded using external setup scripts (e.g., `infra/scripts/seed-cluster-config.sh`) rather than embedding defaults in code.
