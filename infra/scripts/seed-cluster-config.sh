#!/usr/bin/env bash
# One-time external cluster config seeder for Nexus Fleet Core 3 Apps.
# Generates .env for Docker Compose and core-hub without hardcoding values in source code.
set -euo pipefail

ENV_FILE="${1:-.env}"
NODE_NAME="${NODE_NAME:-$(hostname)}"
NODE_ROLE="${NODE_ROLE:-peer}"
NODE_TIER="${NODE_TIER:-cloud}"
PORT="${PORT:-3002}"
ADMIN_PIN="${ADMIN_PIN:-$(openssl rand -hex 4 2>/dev/null || echo 'change-me')}"
PEER_ENDPOINTS="${PEER_ENDPOINTS:-}"

cat > "$ENV_FILE" <<EOF
# Auto-seeded by infra/scripts/seed-cluster-config.sh
NODE_NAME=${NODE_NAME}
NODE_ROLE=${NODE_ROLE}
NODE_TIER=${NODE_TIER}
PORT=${PORT}
ADMIN_PIN=${ADMIN_PIN}
PEER_ENDPOINTS=${PEER_ENDPOINTS}
RUST_LOG=info
TZ=UTC
EOF

echo "Seeded configuration to ${ENV_FILE} for node '${NODE_NAME}' (role=${NODE_ROLE}, tier=${NODE_TIER})."
