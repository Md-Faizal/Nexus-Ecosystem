# Standalone Nexus Auth & Account Container (`ghcr.io/md-faizal/nexus-auth:latest`)
# Bundles auth.faizal.uk + /account SPAs with the isolated Rust auth/OIDC/PAT backend.

FROM node:22-alpine AS web-builder
WORKDIR /web
COPY package.json package-lock.json ./
COPY packages ./packages
COPY apps/auth ./apps/auth
COPY apps/account ./apps/account
RUN npm ci --prefer-offline --no-audit --no-fund && \
    npm run build:auth && \
    npm run build:account

FROM ubuntu:24.04 AS runtime
COPY ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
WORKDIR /app
COPY nexus-auth-server /app/nexus-auth-server
RUN chmod +x /app/nexus-auth-server

COPY --from=web-builder /web/apps/auth/dist/index.html /app/public/auth.html
COPY --from=web-builder /web/apps/auth/dist/auth-assets /app/public/auth-assets
COPY --from=web-builder /web/apps/account/dist/index.html /app/public/account.html
COPY --from=web-builder /web/apps/account/dist/account-assets /app/public/account-assets
COPY apps/auth/public/favicon.svg /app/public/favicon.svg

ENV PORT=3003 \
    RUST_LOG=info \
    TZ=UTC

EXPOSE 3003
ENTRYPOINT ["/app/nexus-auth-server"]
