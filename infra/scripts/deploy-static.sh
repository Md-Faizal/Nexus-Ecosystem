#!/usr/bin/env bash
set -euo pipefail

# Atomic static frontend deployer for Nexus Fleet (tarball/scp -> releases/<sha> -> symlink flip).
# Keeps hashed assets from the previous release so open browser tabs never 404 mid-deploy.
#
# Usage:
#   bash infra/scripts/deploy-static.sh <app-name> <local-dist-dir> <release-sha> <ssh-user> <ssh-host> [ssh-key-path]

APP_NAME="${1:?app-name required}"
LOCAL_DIST="${2:?local-dist-dir required}"
RELEASE_SHA="${3:?release-sha required}"
SSH_USER="${4:?ssh-user required}"
SSH_HOST="${5:?ssh-host required}"
SSH_KEY="${6:-}"

if [[ ! -d "${LOCAL_DIST}" ]]; then
  echo "ERROR: Local dist directory does not exist: ${LOCAL_DIST}" >&2
  exit 1
fi

TAR_FILE="$(mktemp "/tmp/${APP_NAME}-${RELEASE_SHA}-XXXXXX.tar.gz")"
trap 'rm -f "${TAR_FILE}"' EXIT
tar -czf "${TAR_FILE}" -C "${LOCAL_DIST}" .

SSH_OPTS=(-o StrictHostKeyChecking=accept-new -o ConnectTimeout=15)
CLEAN_KEY=""
if [[ -n "${SSH_KEY}" ]]; then
  CLEAN_KEY="$(mktemp)"
  tr -d '\r' < "${SSH_KEY}" > "${CLEAN_KEY}"
  printf '\n' >> "${CLEAN_KEY}"
  chmod 600 "${CLEAN_KEY}"
  SSH_OPTS+=(-i "${CLEAN_KEY}")
fi
trap 'rm -f "${TAR_FILE}" "${CLEAN_KEY:-}"' EXIT

echo "==> Uploading ${APP_NAME}@${RELEASE_SHA} to ${SSH_USER}@${SSH_HOST}"
scp "${SSH_OPTS[@]}" "${TAR_FILE}" "${SSH_USER}@${SSH_HOST}:/tmp/${APP_NAME}-${RELEASE_SHA}.tar.gz"

ssh "${SSH_OPTS[@]}" "${SSH_USER}@${SSH_HOST}" bash -s -- "${APP_NAME}" "${RELEASE_SHA}" <<'REMOTE_EOF'
set -euo pipefail
APP_NAME="$1"
RELEASE_SHA="$2"
REMOTE_BASE="/var/www/${APP_NAME}"
RELEASES_DIR="${REMOTE_BASE}/releases"
NEW_DIR="${RELEASES_DIR}/${RELEASE_SHA}"
CURRENT_LINK="${REMOTE_BASE}/current"
TAR_PATH="/tmp/${APP_NAME}-${RELEASE_SHA}.tar.gz"

sudo mkdir -p "${NEW_DIR}"
sudo rm -rf "${NEW_DIR:?}/"*
sudo tar -xzf "${TAR_PATH}" -C "${NEW_DIR}"
rm -f "${TAR_PATH}"

# Preserve previous hashed assets so open tabs never 404 or hit MIME errors mid-deploy.
if [[ -L "${CURRENT_LINK}" && -d "${CURRENT_LINK}" ]]; then
  for asset_dir in assets auth-assets account-assets admin-assets; do
    if [[ -d "${CURRENT_LINK}/${asset_dir}" && -d "${NEW_DIR}/${asset_dir}" ]]; then
      sudo cp -rn "${CURRENT_LINK}/${asset_dir}/." "${NEW_DIR}/${asset_dir}/" || true
    fi
  done
fi

sudo chmod -R a+rX "${NEW_DIR}"
sudo ln -sfn "${NEW_DIR}" "${CURRENT_LINK}.tmp"
sudo mv -Tf "${CURRENT_LINK}.tmp" "${CURRENT_LINK}"

# Keep only the 3 newest releases
cd "${RELEASES_DIR}"
ls -1t | tail -n +4 | xargs -r sudo rm -rf

echo "==> ${APP_NAME} switched atomically to ${RELEASE_SHA}"
REMOTE_EOF
