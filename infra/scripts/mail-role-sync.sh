#!/usr/bin/env bash
# Dynamic Stalwart Mail leader switcher driven by Nexus Quorum + Cloudflare Witness.
# Enforces STRICTLY ONE active Stalwart SQLite writer across the cluster.
#
# Usage:
#   mail-role-sync.sh promote   # Start Stalwart locally + optionally update Cloudflare DNS A record
#   mail-role-sync.sh demote    # Stop Stalwart locally (yield writer lock cleanly)
#
# Optional env vars for automatic Cloudflare DNS failover:
#   CF_API_TOKEN   - Cloudflare API token with Zone:DNS:Edit
#   CF_ZONE_ID     - Cloudflare Zone ID for your domain
#   CF_MAIL_RECORD - DNS record name (e.g. mail.faizal.uk)
#   PUBLIC_IP      - Override public IP (defaults to auto-detected curl ifconfig.me)
set -euo pipefail

ACTION="${1:-}"
MAIL_CONTAINER="${MAIL_CONTAINER:-stalwart-mail}"
MAIL_COMPOSE="${MAIL_COMPOSE:-/home/ubuntu/stack/apps/personal-site/services/mail/docker-compose.yml}"

case "$ACTION" in
  promote)
    echo "[mail-role-sync] Promoting this node to Stalwart Mail leader..."
    if [ -f "$MAIL_COMPOSE" ]; then
      docker compose -f "$MAIL_COMPOSE" up -d
    else
      docker start "$MAIL_CONTAINER"
    fi

    if [ -n "${CF_API_TOKEN:-}" ] && [ -n "${CF_ZONE_ID:-}" ] && [ -n "${CF_MAIL_RECORD:-}" ]; then
      NODE_IP="${PUBLIC_IP:-$(curl -fsS -m 5 https://api.ipify.org 2>/dev/null || true)}"
      if [ -n "$NODE_IP" ]; then
        REC_ID=$(curl -fsS -H "Authorization: Bearer ${CF_API_TOKEN}" \
          "https://api.cloudflare.com/client/v4/zones/${CF_ZONE_ID}/dns_records?type=A&name=${CF_MAIL_RECORD}" \
          | sed -n 's/.*"id":"\([^"]*\)".*/\1/p' | head -n 1)
        if [ -n "$REC_ID" ]; then
          curl -fsS -X PATCH \
            -H "Authorization: Bearer ${CF_API_TOKEN}" \
            -H "Content-Type: application/json" \
            -d "{\"content\":\"${NODE_IP}\",\"proxied\":false}" \
            "https://api.cloudflare.com/client/v4/zones/${CF_ZONE_ID}/dns_records/${REC_ID}" >/dev/null
          echo "[mail-role-sync] Updated Cloudflare A record ${CF_MAIL_RECORD} -> ${NODE_IP}"
        else
          echo "[mail-role-sync] WARNING: DNS record ${CF_MAIL_RECORD} not found in zone ${CF_ZONE_ID}" >&2
        fi
      fi
    fi
    ;;
  demote)
    echo "[mail-role-sync] Demoting this node (stopping Stalwart SQLite writer)..."
    docker stop "$MAIL_CONTAINER" 2>/dev/null || true
    ;;
  *)
    echo "[mail-role-sync] ERROR: action must be 'promote' or 'demote'" >&2
    exit 1
    ;;
esac
