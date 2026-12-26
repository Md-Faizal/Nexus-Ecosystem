/**
 * Nexus Quorum Witness — Cloudflare Worker + SQLite Durable Object (Free Tier)
 *
 * Acts as an independent 3rd failure domain (alongside Oracle and GCP).
 * Stores only monotonic lease state (scope, leader_id, provider, term, db_epoch, expires_at_unix).
 * Zero app traffic passes through this worker.
 *
 * Required Worker Secret:
 *   wrangler secret put WITNESS_SECRET
 */

function jsonResponse(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function timingSafeEqual(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.length; i++) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname === "/health") {
      return jsonResponse({ ok: true, service: "nexus-quorum-witness" });
    }

    const expected = env.WITNESS_SECRET || "";
    const auth = request.headers.get("authorization") || "";
    const token = auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
    if (!expected || !timingSafeEqual(token, expected)) {
      return jsonResponse({ granted: false, error: "unauthorized" }, 401);
    }

    const scope = url.searchParams.get("scope") || "cluster_leader";
    const id = env.QUORUM_WITNESS.idFromName(scope);
    const stub = env.QUORUM_WITNESS.get(id);
    return stub.fetch(request);
  },
};

export class QuorumWitness {
  constructor(state) {
    this.state = state;
  }

  async fetch(request) {
    const url = new URL(request.url);
    const now = Math.floor(Date.now() / 1000);

    if (request.method === "GET" && url.pathname === "/lease/status") {
      const current = (await this.state.storage.get("lease")) || null;
      const active = current && now < current.expires_at_unix;
      return jsonResponse({ active, now, lease: current });
    }

    if (request.method === "POST" && url.pathname === "/lease/acquire") {
      let body;
      try {
        body = await request.json();
      } catch {
        return jsonResponse({ granted: false, reason: "invalid_json" }, 400);
      }

      const scope = String(body.scope || "cluster_leader");
      const nodeId = String(body.node_id || "").trim();
      const provider = String(body.provider || "unknown").trim();
      const term = Number(body.term || 0);
      const dbEpoch = Number(body.db_epoch || 0);
      const ttlSecs = Math.min(Math.max(Number(body.ttl_secs || 45), 15), 300);

      if (!nodeId || !Number.isFinite(term) || term < 1) {
        return jsonResponse({ granted: false, reason: "invalid_payload" }, 400);
      }

      const current = await this.state.storage.get("lease");
      const currentValid = current && now < current.expires_at_unix;

      // Reject stale term
      if (current && term < current.term) {
        return jsonResponse(
          { granted: false, reason: `stale_term:${term}<${current.term}`, lease: current },
          409
        );
      }

      // Reject stale db_epoch
      if (current && dbEpoch < current.db_epoch) {
        return jsonResponse(
          { granted: false, reason: `stale_db_epoch:${dbEpoch}<${current.db_epoch}`, lease: current },
          409
        );
      }

      // Reject if another leader holds a live unexpired lease with >= term
      if (currentValid && current.leader_id !== nodeId && term <= current.term) {
        return jsonResponse(
          { granted: false, reason: `held_by:${current.leader_id}`, lease: current },
          409
        );
      }

      const next = {
        scope,
        leader_id: nodeId,
        provider,
        term,
        db_epoch: dbEpoch,
        expires_at_unix: now + ttlSecs,
        updated_at_unix: now,
      };
      await this.state.storage.put("lease", next);
      return jsonResponse({ granted: true, lease: next });
    }

    if (request.method === "POST" && url.pathname === "/lease/release") {
      let body = {};
      try {
        body = await request.json();
      } catch {
        // ignore empty body
      }
      const nodeId = String(body.node_id || "").trim();
      const current = await this.state.storage.get("lease");
      if (current && (!nodeId || current.leader_id === nodeId)) {
        await this.state.storage.delete("lease");
        return jsonResponse({ released: true });
      }
      return jsonResponse({ released: false, reason: "not_holder", lease: current || null }, 409);
    }

    return jsonResponse({ error: "not_found" }, 404);
  }
}
