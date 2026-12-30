# Minimal API-only Nexus Auth image (`ghcr.io/md-faizal/nexus-auth:latest`)
# auth.faizal.uk and /account SPAs are deployed separately to host Nginx.

FROM ubuntu:24.04 AS runtime
COPY ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
WORKDIR /app
COPY nexus-auth-server /app/nexus-auth-server
RUN chmod +x /app/nexus-auth-server

ENV PORT=3003 \
    RUST_LOG=info \
    TZ=UTC

EXPOSE 3003
ENTRYPOINT ["/app/nexus-auth-server"]
