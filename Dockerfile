# Minimal API-only Nexus Core Hub image (`ghcr.io/md-faizal/nexus-core:latest`)
# All 4 frontends (portfolio, auth, account, admin) are deployed separately to host Nginx.

FROM ubuntu:24.04 AS runtime

COPY ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
WORKDIR /app

COPY personal-site-rust /app/personal-site-rust
RUN chmod +x /app/personal-site-rust

ENV PORT=3002 \
    RUST_LOG=info \
    TZ=UTC

EXPOSE 3002

ENTRYPOINT ["/app/personal-site-rust"]
