# Standalone Nexus Docs Hub + Handbook Container (`ghcr.io/md-faizal/nexus-docs:latest`)
# Bundles BOTH apps/docs-portal (/) and docs/site/ (/nexus/) in one tiny ~6 MiB nginx image.
# Watchtower keeps my-mac, cos, and pro on the exact same digest — zero rsync, zero drift.

FROM node:22-alpine AS docs-builder
WORKDIR /web
COPY packages/nexus-ui ./packages/nexus-ui
COPY apps/docs-portal/package.json ./apps/docs-portal/package.json
RUN npm --prefix apps/docs-portal install --no-audit --no-fund
COPY apps/docs-portal ./apps/docs-portal
RUN npm --prefix apps/docs-portal run lint && npm --prefix apps/docs-portal run build

FROM nginx:1.27-alpine AS runtime
COPY apps/docs-portal/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=docs-builder /web/apps/docs-portal/dist /usr/share/nginx/html
COPY docs/site /usr/share/nginx/html/nexus
EXPOSE 80
HEALTHCHECK --interval=30s --timeout=3s --retries=3 \
  CMD wget -qO- http://127.0.0.1/health >/dev/null 2>&1 || exit 1
