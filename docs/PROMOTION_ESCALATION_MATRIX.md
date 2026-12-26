# Nexus Fleet — Promotion Escalation Matrix & Runbook

Last updated: 2026-12-26 (IST)

## Fleet Topology Summary
- **Active serving (all 3 VMs behind Cloudflare Tunnel `2026.12.2`):**
  - `my-mac` (OCI, `bom`): primary LiteFS writer + sole active `stalwart-mail` SQLite writer + `macos-server` + `nexus-hub` + direct **Cloudflare R2** backups (bucket `nexus`, 6h cadence).
  - `cos` (OCI, `bom`): active read peer + LiteFS replica + `macos-server` (Nginx local fallback on `127.0.0.1:3001`) + `nexus-hub` + proxies `mail.faizal.uk` → `my-mac`.
  - `pro` (GCP, `ord`): active read peer + LiteFS replica + `nexus-hub` + proxies `mac`/`uca`/`erp`/`docs` → `cos` (backup `my-mac`) and `mail` → `cos` → `my-mac`.

---

## Tiered Escalation Matrix

| Tier | Condition | Response | Mode | Target Time |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0** | Container crash / OOM / transient CPU spike | Docker `restart: unless-stopped`, hard `mem_limit == memswap_limit`, `/health` `503` self-fencing, Cloudflare Tunnel rerouting | **Automatic** | `< 30s` |
| **Tier 1** | Single app degraded (e.g. `macos-server` or `nexus-hub`) | Inspect logs, restart container, verify GHCR image pull | **Manual** | `1–3 min` |
| **Tier 2** | Primary writer (`my-mac`) unreachable **> 5 min** | Promote `cos` using strict majority quorum (`POST /api/quorum/litefs-promote`) | **Manual** *(rehearsed)* | `< 2 min` |
| **Tier 3** | **2 of 3** nodes unreachable (e.g. full Oracle outage leaving `pro` alone at `1/3` votes) | Break-glass promotion (`force_unsafe: true`) OR restore latest **Cloudflare R2** snapshot | **Manual Break-Glass** | `5–15 min` |

---

## Tier 2 — Standard Primary Promotion Runbook (`my-mac` → `cos`)

1. **Confirm `my-mac` is truly down** (not just a transient network blip):
   ```bash
   ssh my-mac "uptime; curl -sf -m 3 http://127.0.0.1:3002/health"
   ```
2. **Trigger majority-verified promotion on `cos`:**
   ```bash
   ssh cos 'PIN=$(grep "^ADMIN_PIN=" /home/ubuntu/stack/apps/personal-site/.env | cut -d= -f2-); \
     curl -sS -X POST -H "x-admin-pin: $PIN" http://127.0.0.1:3002/api/quorum/litefs-promote'
   ```
3. **Verify `cos` holds the new `cluster_leader` lease (higher `term`)** and accepts writes:
   ```bash
   ssh cos 'PIN=$(grep "^ADMIN_PIN=" /home/ubuntu/stack/apps/personal-site/.env | cut -d= -f2-); \
     curl -sS -H "x-admin-pin: $PIN" http://127.0.0.1:3002/api/quorum/status'
   ```
4. **Failback when `my-mac` returns:**
   - Ensure `my-mac` rejoins LiteFS as a **read-only replica** first (never allow two writable primaries).
   - Once synced (`db_epoch` matches `cos`), either leave `cos` as primary or run `litefs-promote` back to `my-mac`.

---

## Tier 3 — Break-Glass Override (Only When Majority Is Unreachable)

> **WARNING:** Use `force_unsafe: true` **only** after confirming the previous primary is completely offline/isolated, to prevent split-brain writes.

```bash
PIN=$(grep "^ADMIN_PIN=" /home/ubuntu/stack/apps/personal-site/.env | cut -d= -f2-)
curl -sS -X POST \
  -H "Content-Type: application/json" \
  -H "x-admin-pin: $PIN" \
  -d '{"scope":"cluster_leader","preferred_node_id":"<NODE_NAME>","force_unsafe":true}' \
  http://127.0.0.1:3002/api/quorum/elect
```

---

## Prerequisites Before Enabling Unattended Auto-Promotion
1. **Deploy the 3rd-cloud Cloudflare Witness** (`infra/cloudflare-witness/` — free Worker + SQLite Durable Object):
   ```bash
   cd infra/cloudflare-witness
   npx wrangler deploy
   npx wrangler secret put WITNESS_SECRET
   ```
   Then set on all 3 VMs' `.env`:
   - `QUORUM_WITNESS_URL=https://nexus-quorum-witness.<your-subdomain>.workers.dev`
   - `QUORUM_WITNESS_TOKEN=<same-value-as-WITNESS_SECRET>`
   - `CLOUD_PROVIDER=oracle` (on `my-mac`/`cos`) and `CLOUD_PROVIDER=gcp` (on `pro`)
2. **Quarterly game day:** Rehearse one Tier 2 promotion + failback and one Cloudflare R2 SQLite snapshot restore into a temp file.
