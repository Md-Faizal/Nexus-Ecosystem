#!/usr/bin/env bash
# One-time / idempotent external cluster config seeder for Nexus Fleet Core 3 Apps.
# Pre-seeds .env non-destructively (--merge preserves existing node overrides).
set -euo pipefail

ENV_FILE=".env"
MERGE=false

for arg in "$@"; do
  case "$arg" in
    --merge) MERGE=true ;;
    *) ENV_FILE="$arg" ;;
  esac
done

touch "$ENV_FILE"

set_if_missing() {
  local key="$1"
  local val="$2"
  if ! grep -q "^${key}=" "$ENV_FILE" 2>/dev/null; then
    echo "${key}=${val}" >> "$ENV_FILE"
  elif [ "$MERGE" = "false" ]; then
    sed -i.bak "/^${key}=/d" "$ENV_FILE" && rm -f "${ENV_FILE}.bak"
    echo "${key}=${val}" >> "$ENV_FILE"
  fi
}

set_if_missing "NODE_NAME" "${NODE_NAME:-$(hostname)}"
set_if_missing "NODE_ROLE" "${NODE_ROLE:-peer}"
set_if_missing "NODE_TIER" "${NODE_TIER:-cloud}"
set_if_missing "PORT" "${PORT:-3002}"
set_if_missing "ADMIN_PIN" "${ADMIN_PIN:-2004}"
set_if_missing "JWT_SECRET" "${JWT_SECRET:-nexus_cluster_shared_jwt_secret_change_me}"
set_if_missing "PEER_ENDPOINTS" "${PEER_ENDPOINTS:-}"
set_if_missing "TAILSCALE_AUTHKEY" "${TAILSCALE_AUTHKEY:-}"
set_if_missing "TAILSCALE_TAGS" "${TAILSCALE_TAGS:-}"
set_if_missing "NEXUS_LAN_SECRET" "${NEXUS_LAN_SECRET:-}"
set_if_missing "RUST_LOG" "${RUST_LOG:-info}"
set_if_missing "TZ" "${TZ:-UTC}"
set_if_missing "SMTP_HOST" "${SMTP_HOST:-smtp-relay.brevo.com}"
set_if_missing "SMTP_PORT" "${SMTP_PORT:-587}"
set_if_missing "SMTP_USER" "${SMTP_USER:-bb6408001@smtp-brevo.com}"
set_if_missing "SMTP_PASS" "${SMTP_PASS:-}"
set_if_missing "SMTP_TLS" "${SMTP_TLS:-starttls}"
set_if_missing "SENDER_EMAIL" "${SENDER_EMAIL:-reports@faizal.uk}"
set_if_missing "SENDER_NAME" "${SENDER_NAME:-Nexus Fleet Health Monitor}"

echo "Pre-seeded ${ENV_FILE} (merge=${MERGE}) for node '$(grep '^NODE_NAME=' "$ENV_FILE" | cut -d= -f2)'."
