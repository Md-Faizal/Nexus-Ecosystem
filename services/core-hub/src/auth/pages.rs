use axum::{
    extract::Query,
    response::{Html, IntoResponse},
};
use serde::Deserialize;

const FZ_MONOGRAM_SVG: &str =
    include_str!("../../../../packages/nexus-ui/src/assets/fz-monogram.svg");

pub(crate) fn nexus_auth_brand() -> String {
    let monogram = FZ_MONOGRAM_SVG.replace("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "");
    format!(
        r#"<div class="brand"><span class="monogram-frame"><svg class="frame-lines" viewBox="0 0 240 130" aria-hidden="true"><path d="M 23 1 H 217 L 239 23 V 107 L 217 129 H 23 L 1 107 V 23 Z"/></svg><span class="monogram">{}</span></span><span class="brand-name">NEXUS</span></div>"#,
        monogram
    )
}

pub(crate) fn nexus_auth_transition() -> String {
    let monogram = FZ_MONOGRAM_SVG.replace("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "");
    format!(
        r#"<div id="authLoader" class="auth-loader" aria-hidden="true"><div class="auth-loader-mark"><svg class="frame-lines" viewBox="0 0 240 130" aria-hidden="true"><path d="M 23 1 H 217 L 239 23 V 107 L 217 129 H 23 L 1 107 V 23 Z"/></svg><span class="monogram">{}</span></div></div><script>window.showNexusAuthLoader=function(){{document.getElementById('authLoader')?.classList.add('is-active');}};window.showNexusAuthComplete=function(){{const el=document.getElementById('authLoader');if(!el)return;el.classList.add('is-active','is-complete');const delay=window.matchMedia('(prefers-reduced-motion: reduce)').matches?1:950;window.setTimeout(()=>el.classList.remove('is-active','is-complete'),delay);}}</script>"#,
        monogram
    )
}

#[derive(Debug, Deserialize)]
pub struct TokenQuery {
    pub token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeviceQuery {
    pub code: Option<String>,
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(crate) const SHARED_STYLES: &str = r##"
    :root { color-scheme: dark; }
    * { box-sizing: border-box; margin: 0; padding: 0; }
    body {
        min-height: 100vh;
        background: #000000;
        color: #f8fafc;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Inter, sans-serif;
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 20px;
    }
    .card {
        width: 100%;
        max-width: 440px;
        background: #121316;
        border: 1px solid rgba(255,255,255,0.08);
        border-radius: 24px;
        padding: 28px;
        box-shadow: 0 24px 80px rgba(0,0,0,0.55);
    }
    .brand {
        display: grid;
        justify-items: center;
        gap: 8px;
        margin: 0 auto 22px;
    }
    .monogram-frame { position: relative; display: grid; width: 150px; aspect-ratio: 240 / 130; place-items: center; }
    .frame-lines { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; fill: none; stroke: #55ff00; stroke-width: 1.5; filter: drop-shadow(0 0 6px rgba(85,255,0,.4)); }
    .frame-lines path { stroke-dasharray: 500; stroke-dashoffset: 500; animation: frame-trace 1.5s linear infinite; }
    @keyframes frame-trace { to { stroke-dashoffset: 0; } }
    .monogram { display: grid; width: 58%; }
    .monogram svg { display: block; width: 100%; height: auto; }
    .brand-name { color: #a1a1af; font-size: 10px; font-weight: 700; letter-spacing: .2em; }
    .auth-loader { position: fixed; z-index: 9999; inset: 0; display: grid; place-items: center; overflow: hidden; background: #000; opacity: 0; pointer-events: none; transition: opacity .16s ease; }
    .auth-loader.is-active { opacity: 1; pointer-events: auto; }
    .auth-loader.is-complete { animation: auth-fade .9s ease forwards; }
    .auth-loader-mark { position: relative; display: grid; width: min(64vw, 260px); aspect-ratio: 240 / 130; place-items: center; }
    .auth-loader.is-complete .auth-loader-mark { animation: auth-zoom .9s cubic-bezier(.72,0,.28,1) forwards; }
    @keyframes auth-fade { 0% { opacity: 1; } 100% { opacity: 0; } }
    @keyframes auth-zoom { 0% { transform: scale(1); opacity: 1; } 16% { transform: scale(1.08); opacity: 1; } 100% { transform: scale(24); opacity: 0; } }
    @media (prefers-reduced-motion: reduce) {
        .frame-lines path { animation: none; stroke-dashoffset: 0; }
        .auth-loader, .auth-loader.is-active { transition: none; }
        .auth-loader.is-active.is-complete { opacity: 0; animation: none; }
        .auth-loader.is-complete .auth-loader-mark { animation: none; }
    }
    h1 { font-size: 22px; font-weight: 700; margin-bottom: 8px; letter-spacing: -0.02em; }
    p { font-size: 14px; line-height: 1.55; color: #94a3b8; margin-bottom: 20px; }
    label { display: block; font-size: 12px; font-weight: 600; color: #cbd5e1; margin-bottom: 6px; }
    input {
        width: 100%;
        background: #000000;
        border: 1px solid rgba(255,255,255,0.16);
        border-radius: 12px;
        padding: 13px 14px;
        color: #ffffff;
        font-size: 15px;
        outline: none;
        margin-bottom: 16px;
    }
    input:focus { border-color: #55ff00; }
    .btn {
        width: 100%;
        border: none;
        min-height: 42px;
        border-radius: 12px;
        padding: 10px 14px;
        font-size: 14px;
        font-weight: 700;
        cursor: pointer;
        text-decoration: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        transition: transform 0.12s ease, opacity 0.15s ease;
    }
    .btn:active { transform: scale(0.98); }
    .btn-primary { background: #55ff00; color: #000000; }
    .btn-secondary {
        background: rgba(255,255,255,0.06);
        color: #f8fafc;
        border: 1px solid rgba(255,255,255,0.14);
        margin-top: 10px;
    }
    .status {
        font-size: 13px;
        padding: 12px 14px;
        border-radius: 12px;
        margin-bottom: 16px;
        display: none;
    }
    .status.ok { display: block; background: rgba(85,255,0,0.1); border: 1px solid rgba(85,255,0,0.35); color: #86efac; }
    .status.err { display: block; background: rgba(239,68,68,0.12); border: 1px solid rgba(239,68,68,0.35); color: #fca5a5; }
    @media (max-width: 560px) {
        body { padding: 16px; }
        .card { padding: 22px; border-radius: 18px; }
    }
"##;

pub async fn magic_link_page(Query(q): Query<TokenQuery>) -> impl IntoResponse {
    let token = escape_html(q.token.as_deref().unwrap_or(""));
    let html = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>Nexus Auth · Magic Link</title>
  <style>__STYLES__</style>
</head>
<body>
  __TRANSITION__
  <div class="card">
    __BRAND__
    <h1 id="title">Verifying Magic Link…</h1>
    <p id="subtitle">Confirming your single-use Nexus authentication token.</p>
    <div id="status" class="status"></div>
    <a id="mobileBtn" class="btn btn-primary" style="display:none" href="#">Open in Nexus Mobile</a>
    <a id="adminBtn" class="btn btn-secondary" style="display:none" href="/admin">Continue to Nexus Console</a>
  </div>
  <script>
    (async function() {
      const token = "__TOKEN__";
      const title = document.getElementById("title");
      const sub = document.getElementById("subtitle");
      const status = document.getElementById("status");
      const mobileBtn = document.getElementById("mobileBtn");
      const adminBtn = document.getElementById("adminBtn");
      if (!token) {
        title.textContent = "Invalid Magic Link";
        sub.textContent = "No verification token was found in this URL.";
        status.className = "status err";
        status.textContent = "Missing token parameter.";
        return;
      }
      try {
        window.showNexusAuthLoader();
        const res = await fetch("/api/auth/verify-magic-link?token=" + encodeURIComponent(token));
        const data = await res.json();
        if (!res.ok || !data.success || !data.token) {
          throw new Error(data.error || "Magic link expired or already used.");
        }
        localStorage.setItem("nexus_auth_token", data.token);
        const email = (data.user && data.user.email) ? data.user.email : "";
        title.textContent = "Signed In to Nexus";
        sub.textContent = email ? ("Authenticated as " + email + ".") : "Authentication verified.";
        status.className = "status ok";
        status.textContent = "Signed in.";
        window.showNexusAuthComplete();
        mobileBtn.href = "nexus-mobile://auth-callback?token=" + encodeURIComponent(data.token) + "&email=" + encodeURIComponent(email);
        mobileBtn.style.display = "inline-flex";
        adminBtn.style.display = "inline-flex";
      } catch (err) {
        document.getElementById("authLoader").classList.remove("is-active");
        title.textContent = "Verification Failed";
        sub.textContent = "This magic link could not be verified.";
        status.className = "status err";
        status.textContent = err.message || "Verification error";
        adminBtn.style.display = "inline-flex";
      }
    })();
  </script>
</body>
</html>"##
        .replace("__STYLES__", SHARED_STYLES)
        .replace("__BRAND__", &nexus_auth_brand())
        .replace("__TRANSITION__", &nexus_auth_transition())
        .replace("__TOKEN__", &token);
    Html(html)
}

pub async fn password_reset_page(Query(q): Query<TokenQuery>) -> impl IntoResponse {
    let token = escape_html(q.token.as_deref().unwrap_or(""));
    let html = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>Nexus Auth · Reset Password</title>
  <style>__STYLES__</style>
</head>
<body>
  __TRANSITION__
  <div class="card">
    __BRAND__
    <h1>Reset Password</h1>
    <p>Choose a new password (minimum 8 characters) for your central Nexus account.</p>
    <div id="status" class="status"></div>
    <form id="resetForm">
      <label for="pw">New Password</label>
      <input id="pw" type="password" minlength="8" required placeholder="At least 8 characters" />
      <label for="pw2">Confirm Password</label>
      <input id="pw2" type="password" minlength="8" required placeholder="Re-enter password" />
      <button type="submit" class="btn btn-primary" id="submitBtn">Update Password</button>
    </form>
    <a class="btn btn-secondary" href="/admin">Back to Nexus Console</a>
  </div>
  <script>
    const token = "__TOKEN__";
    const form = document.getElementById("resetForm");
    const status = document.getElementById("status");
    if (!token) {
      status.className = "status err";
      status.textContent = "Missing reset token in URL.";
      form.style.display = "none";
    }
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const pw = document.getElementById("pw").value;
      const pw2 = document.getElementById("pw2").value;
      if (pw !== pw2) {
        status.className = "status err";
        status.textContent = "Passwords do not match.";
        return;
      }
      const btn = document.getElementById("submitBtn");
      btn.disabled = true;
      btn.textContent = "Updating…";
      window.showNexusAuthLoader();
      try {
        const res = await fetch("/api/auth/password-reset/confirm", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ token, new_password: pw })
        });
        const data = await res.json();
        if (!res.ok || !data.success) throw new Error(data.error || "Failed to reset password");
        status.className = "status ok";
        status.textContent = "Password updated! You can now sign in on Web, macOS, and Mobile.";
        form.style.display = "none";
        window.showNexusAuthComplete();
      } catch (err) {
        document.getElementById("authLoader").classList.remove("is-active");
        status.className = "status err";
        status.textContent = err.message;
        btn.disabled = false;
        btn.textContent = "Update Password";
      }
    });
  </script>
</body>
</html>"##
        .replace("__STYLES__", SHARED_STYLES)
        .replace("__BRAND__", &nexus_auth_brand())
        .replace("__TRANSITION__", &nexus_auth_transition())
        .replace("__TOKEN__", &token);
    Html(html)
}

pub async fn device_approval_page(Query(q): Query<DeviceQuery>) -> impl IntoResponse {
    let code = escape_html(q.code.as_deref().unwrap_or(""));
    let html = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>Nexus Auth · Device Approval</title>
  <style>__STYLES__</style>
</head>
<body>
  __TRANSITION__
  <div class="card">
    __BRAND__
    <h1>Approve Device Code</h1>
    <p>Enter the code shown on your device.</p>
    <div id="status" class="status"></div>
    <form id="deviceForm">
      <label for="userCode">Device Code</label>
      <input id="userCode" type="text" value="__CODE__" required placeholder="XXXX-XXXX" style="text-transform:uppercase;letter-spacing:0.12em;text-align:center;font-weight:700" />
      <button type="submit" class="btn btn-primary" id="approveBtn">Approve Device</button>
    </form>
    <a id="loginBtn" class="btn btn-secondary" href="/admin">Sign in</a>
  </div>
  <script>
    const form = document.getElementById("deviceForm");
    const status = document.getElementById("status");
    const token = localStorage.getItem("nexus_auth_token");
    if (!token) {
      status.className = "status err";
      status.textContent = "Sign in, then return to approve this device.";
    }
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const authToken = localStorage.getItem("nexus_auth_token");
      if (!authToken) {
        window.location.href = "/admin";
        return;
      }
      const userCode = document.getElementById("userCode").value.trim().toUpperCase();
      const btn = document.getElementById("approveBtn");
      btn.disabled = true;
      btn.textContent = "Approving…";
      window.showNexusAuthLoader();
      try {
        const res = await fetch("/api/auth/device/approve", {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "Authorization": "Bearer " + authToken
          },
          body: JSON.stringify({ user_code: userCode })
        });
        const data = await res.json();
        if (!res.ok || !data.success) throw new Error(data.error || "Invalid or expired device code");
        status.className = "status ok";
        status.textContent = "Device approved! Your device will finish signing in automatically.";
        btn.textContent = "Approved";
        window.showNexusAuthComplete();
      } catch (err) {
        document.getElementById("authLoader").classList.remove("is-active");
        status.className = "status err";
        status.textContent = err.message;
        btn.disabled = false;
        btn.textContent = "Approve Device";
      }
    });
  </script>
</body>
</html>"##
        .replace("__STYLES__", SHARED_STYLES)
        .replace("__BRAND__", &nexus_auth_brand())
        .replace("__TRANSITION__", &nexus_auth_transition())
        .replace("__CODE__", &code);
    Html(html)
}

/// Minimal centralized SSO sign-in page (GET /login?next=...)
/// Modeled after accounts.google.com — authenticates via /api/auth/login,
/// establishes the shared .faizal.uk SSO cookie via /api/auth/sso-session,
/// and redirects back to the requested subdomain.
pub async fn sso_login_form_page() -> Html<String> {
    let html = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <meta name="robots" content="noindex, nofollow, noarchive" />
  <title>Sign in — Nexus Central Auth</title>
  <style>__STYLES__</style>
</head>
<body>
  __TRANSITION__
  <div class="card">
    __BRAND__
    <h1>Sign in</h1>
    <p id="destSubtitle" class="sub">Continue to your faizal.uk workspace</p>
    <div id="status" class="status"></div>
    <form id="loginForm">
      <label for="identifier">Email or Username</label>
      <input id="identifier" type="text" autocomplete="username" required placeholder="you@faizal.uk" />
      <label for="password">Password</label>
      <input id="password" type="password" autocomplete="current-password" required placeholder="Enter your password" />
      <button type="submit" class="btn btn-primary" id="submitBtn">Sign in</button>
    </form>
    <a class="btn btn-secondary" href="/admin">Open Nexus Console</a>
  </div>
  <script>
    const params = new URLSearchParams(window.location.search);
    const rawNext = params.get("next") || "/admin";
    function safeNext(url) {
      try {
        if (url.startsWith("/") && !url.startsWith("//")) return url;
        const parsed = new URL(url);
        if (parsed.protocol === "https:" && (parsed.hostname === "faizal.uk" || parsed.hostname.endsWith(".faizal.uk"))) {
          return parsed.toString();
        }
      } catch (_) {}
      return "/admin";
    }
    const nextUrl = safeNext(rawNext);
    try {
      const parsed = nextUrl.startsWith("http") ? new URL(nextUrl) : null;
      if (parsed) {
        document.getElementById("destSubtitle").textContent = "Continue to " + parsed.hostname;
      }
    } catch (_) {}

    const status = document.getElementById("status");
    const submitBtn = document.getElementById("submitBtn");

    (async () => {
      const existing = localStorage.getItem("nexus_auth_token");
      if (!existing) return;
      try {
        const ssoRes = await fetch("/api/auth/sso-session", {
          method: "POST",
          credentials: "include",
          headers: { "Authorization": "Bearer " + existing }
        });
        if (ssoRes.ok) {
          window.location.replace(nextUrl);
        }
      } catch (_) {}
    })();

    document.getElementById("loginForm").addEventListener("submit", async (e) => {
      e.preventDefault();
      status.className = "status";
      status.textContent = "";
      submitBtn.disabled = true;
      submitBtn.textContent = "Signing in…";
      if (window.showNexusAuthLoader) window.showNexusAuthLoader();
      try {
        const identifier = document.getElementById("identifier").value.trim();
        const password = document.getElementById("password").value;
        const res = await fetch("/api/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ identifier, password, device_name: "Nexus Central SSO" })
        });
        const data = await res.json();
        if (!res.ok || !data.success || !data.token) {
          throw new Error(data.error || "Invalid email/username or password");
        }
        localStorage.setItem("nexus_auth_token", data.token);
        const ssoRes = await fetch("/api/auth/sso-session", {
          method: "POST",
          credentials: "include",
          headers: { "Authorization": "Bearer " + data.token }
        });
        if (!ssoRes.ok) {
          const ssoErr = await ssoRes.json().catch(() => ({}));
          throw new Error(ssoErr.error || "Admin privileges required for this site");
        }
        if (window.showNexusAuthComplete) window.showNexusAuthComplete();
        window.location.replace(nextUrl);
      } catch (err) {
        const loader = document.getElementById("authLoader");
        if (loader) loader.classList.remove("is-active");
        status.className = "status err";
        status.textContent = err.message || "Sign in failed";
        submitBtn.disabled = false;
        submitBtn.textContent = "Sign in";
      }
    });
  </script>
</body>
</html>"##
        .replace("__STYLES__", SHARED_STYLES)
        .replace("__BRAND__", &nexus_auth_brand())
        .replace("__TRANSITION__", &nexus_auth_transition());
    Html(html)
}
