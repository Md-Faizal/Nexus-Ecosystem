#!/usr/bin/env bash
# Dynamic sqld role switcher driven by Nexus Quorum + Cloudflare Witness.
# Usage:
#   sqld-role-sync.sh primary
#   sqld-role-sync.sh replica http://<leader-tailscale-ip>:5001
#
# Never hardcodes node names or IPs. Preserves SQLD_DATA_DIR across role switches.
# Only recreates the container when the desired role or primary URL actually changes.
set -euo pipefail

ROLE="${1:-}"
PRIMARY_URL="${2:-}"
COMPOSE_FILE="${SQLD_COMPOSE_FILE:-/home/ubuntu/stack/ops/sqld/docker-compose.sqld.yml}"
DATA_DIR="${SQLD_DATA_DIR:-/home/ubuntu/stack/data/sqld}"
HTTP_ADDR="${SQLD_HTTP_LISTEN_ADDR:-127.0.0.1:8088}"
GRPC_ADDR="${SQLD_GRPC_LISTEN_ADDR:-0.0.0.0:5001}"
IMAGE="${SQLD_IMAGE:-ghcr.io/tursodatabase/libsql-server:latest}"
STATE_FILE="${SQLD_ROLE_STATE_FILE:-/tmp/nexus-sqld-role.state}"

if [ "$ROLE" != "primary" ] && [ "$ROLE" != "replica" ]; then
  echo "[sqld-role-sync] ERROR: role must be 'primary' or 'replica'" >&2
  exit 1
fi

if [ "$ROLE" = "replica" ] && [ -z "$PRIMARY_URL" ]; then
  echo "[sqld-role-sync] ERROR: replica role requires <primary-url>" >&2
  exit 1
fi

DESIRED="${ROLE}|${PRIMARY_URL}"
CURRENT="$(cat "$STATE_FILE" 2>/dev/null || true)"
if [ "$DESIRED" = "$CURRENT" ]; then
  echo "[sqld-role-sync] Already in desired state ($DESIRED); no restart needed."
  exit 0
fi

echo "[sqld-role-sync] Switching sqld: ${CURRENT:-unknown} -> ${DESIRED}"
mkdir -p "$DATA_DIR"

export SQLD_NODE="$ROLE"
export SQLD_PRIMARY_URL="$PRIMARY_URL"
export SQLD_HTTP_LISTEN_ADDR="$HTTP_ADDR"
export SQLD_GRPC_LISTEN_ADDR="$GRPC_ADDR"
export SQLD_DATA_DIR="$DATA_DIR"
export SQLD_IMAGE="$IMAGE"

if [ -f "$COMPOSE_FILE" ]; then
  docker compose -f "$COMPOSE_FILE" --profile "$ROLE" up -d --force-recreate --remove-orphans
else
  docker rm -f sqld-primary sqld-replica 2>/dev/null || true
  if [ "$ROLE" = "primary" ]; then
    docker run -d --name sqld-primary --restart unless-stopped --network host \
      --memory=96m --memory-swap=96m --cpus=0.3 \
      -v "$DATA_DIR:/var/lib/sqld" \
      -e SQLD_NODE=primary \
      -e SQLD_HTTP_LISTEN_ADDR="$HTTP_ADDR" \
      -e SQLD_GRPC_LISTEN_ADDR="$GRPC_ADDR" \
      -e SQLD_DB_PATH=/var/lib/sqld/data.sqld \
      "$IMAGE"
  else
    docker run -d --name sqld-replica --restart unless-stopped --network host \
      --memory=80m --memory-swap=80m --cpus=0.25 \
      -v "$DATA_DIR:/var/lib/sqld" \
      -e SQLD_NODE=replica \
      -e SQLD_HTTP_LISTEN_ADDR="$HTTP_ADDR" \
      -e SQLD_PRIMARY_URL="$PRIMARY_URL" \
      -e SQLD_DB_PATH=/var/lib/sqld/data.sqld \
      "$IMAGE"
  fi
fi

# Verify HTTP endpoint comes up before recording state
for _ in 1 2 3 4 5; do
  if curl -fsS "http://${HTTP_ADDR}/health" >/dev/null 2>&1 || curl -s -o /dev/null "http://${HTTP_ADDR}/v2/pipeline"; then
    echo "$DESIRED" > "$STATE_FILE"
    echo "[sqld-role-sync] Healthy in role '$ROLE'."
    exit 0
  fi
  sleep 1
done

echo "[sqld-role-sync] WARNING: sqld did not respond on http://${HTTP_ADDR} within 5s." >&2
exit 1
