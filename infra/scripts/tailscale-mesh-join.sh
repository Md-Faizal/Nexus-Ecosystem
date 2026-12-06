#!/usr/bin/env bash
# Idempotent Tailscale mesh onboarding script for Nexus Fleet nodes.
# Uses environment variables (never hardcoded keys or hostnames):
#   TAILSCALE_AUTHKEY  - Pre-authenticated Tailscale key (required if not yet logged in)
#   TAILSCALE_HOSTNAME - Optional node hostname override (defaults to $(hostname))
#   TAILSCALE_TAGS     - Optional ACL tags, e.g. "tag:nexus-cloud" or "tag:nexus-edge"
set -euo pipefail

if ! command -v tailscale >/dev/null 2>&1; then
  echo "[tailscale-mesh-join] Installing Tailscale..."
  curl -fsSL https://tailscale.com/install.sh | sh
fi

if command -v systemctl >/dev/null 2>&1; then
  sudo systemctl enable --now tailscaled || true
fi

HOSTNAME_ARG="${TAILSCALE_HOSTNAME:-$(hostname)}"
UP_ARGS=(--hostname="$HOSTNAME_ARG" --accept-dns=true --accept-routes=true)

if [ -n "${TAILSCALE_TAGS:-}" ]; then
  UP_ARGS+=(--advertise-tags="$TAILSCALE_TAGS")
fi

if tailscale status >/dev/null 2>&1; then
  echo "[tailscale-mesh-join] Tailscale already connected; refreshing settings..."
  sudo tailscale up "${UP_ARGS[@]}"
else
  if [ -z "${TAILSCALE_AUTHKEY:-}" ]; then
    echo "[tailscale-mesh-join] ERROR: TAILSCALE_AUTHKEY is not set and node is not logged in." >&2
    exit 1
  fi
  sudo tailscale up --authkey="$TAILSCALE_AUTHKEY" "${UP_ARGS[@]}"
fi

echo "[tailscale-mesh-join] Active Tailscale IPs:"
tailscale ip
