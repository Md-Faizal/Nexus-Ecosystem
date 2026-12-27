# =============================================================================
# Stage 1: Build all 4 static React/Vite frontends (portfolio, auth, account, admin)
# Bundling them into the backend GHCR image guarantees 100% version parity across VMs
# with zero rsync drift and zero extra runtime RAM.
# =============================================================================
FROM node:22-alpine AS web-builder
WORKDIR /web
COPY package.json package-lock.json ./
COPY packages ./packages
COPY apps/portfolio ./apps/portfolio
COPY apps/auth ./apps/auth
COPY apps/account ./apps/account
COPY apps/admin ./apps/admin
RUN npm ci --prefer-offline --no-audit --no-fund && \
    npm run build:portfolio && \
    npm run build:auth && \
    npm run build:account && \
    npm run build:admin

# =============================================================================
# Stage 2: Runtime — Ubuntu 24.04 (GLIBC_2.39 compatible)
# Binary: dynamically-linked x86-64 Linux compiled on Ubuntu 24.04
# =============================================================================
FROM ubuntu:24.04 AS runtime

# Copy global TLS CA certificates bundle (zero apt-get network calls needed)
COPY ca-certificates.crt /etc/ssl/certs/ca-certificates.crt

WORKDIR /app

# Copy pre-compiled glibc Linux binary
COPY personal-site-rust /app/personal-site-rust
RUN chmod +x /app/personal-site-rust

# Copy static assets & bundled frontend builds (zero rsync needed)
COPY public /app/public
COPY --from=web-builder /web/apps/portfolio/dist /app/frontend/dist
COPY --from=web-builder /web/apps/auth/dist/index.html /app/public/auth.html
COPY --from=web-builder /web/apps/auth/dist/auth-assets /app/public/auth-assets
COPY --from=web-builder /web/apps/account/dist/index.html /app/public/account.html
COPY --from=web-builder /web/apps/account/dist/account-assets /app/public/account-assets
COPY --from=web-builder /web/apps/admin/dist/index.html /app/public/admin.html
COPY --from=web-builder /web/apps/admin/dist/admin-assets /app/public/admin-assets

ENV PORT=3002 \
    RUST_LOG=info \
    TZ=UTC

EXPOSE 3002

ENTRYPOINT ["/app/personal-site-rust"]
