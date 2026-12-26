# Nexus Quorum Witness (Cloudflare Worker + Durable Object)

Free-tier independent 3rd failure domain (`Oracle` + `GCP` + `Cloudflare` = 3 clouds).

## Deploy (One-Time)
```bash
cd infra/cloudflare-witness
npx wrangler deploy
npx wrangler secret put WITNESS_SECRET
```

## Enable on Your VMs (`.env`)
Set the same secret and deployed Worker URL on `my-mac`, `cos`, and `pro`:
```env
QUORUM_WITNESS_URL=https://nexus-quorum-witness.<your-subdomain>.workers.dev
QUORUM_WITNESS_TOKEN=<same-value-as-WITNESS_SECRET>
CLOUD_PROVIDER=oracle   # use "gcp" on pro
```
Once set, any leader election consults the Cloudflare Witness atomically before issuing a lease — so if all of Oracle goes down, `pro` (`gcp`) + Cloudflare Witness = `2/3` and promotes safely with zero split-brain.
