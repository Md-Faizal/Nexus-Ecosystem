/**
 * 🌌 Nexus Identity SDK (Headless Client)
 * Universal, framework-agnostic client for authenticating against the Nexus Fleet Auth Core.
 * Works seamlessly in React, Vue, Svelte, Node.js, and Vanilla JS.
 */

export class NexusAuthClient {
  constructor(options = {}) {
    this.baseUrl = (options.baseUrl || '').replace(/\/+$/, '');
    this.issuer = (options.issuer || this.baseUrl || (typeof window !== 'undefined' ? window.location.origin : '')).replace(/\/+$/, '');
    this.clientId = options.clientId || null;
    this._discovery = null;
    this.storageKey = options.storageKey || 'nexus_auth_token';
    this.userKey = options.userKey || 'nexus_auth_user';
    const nextTarget = typeof window !== 'undefined'
      ? new URLSearchParams(window.location.search).get('next') || ''
      : '';
    const configuredProductName = typeof document !== 'undefined'
      ? document.querySelector('meta[name="nexus-product"]')?.content?.trim()
      : '';
    const pathname = typeof window !== 'undefined' ? window.location.pathname.toLowerCase() : '';
    this.clientProductName = options.clientProductName || configuredProductName || (
      nextTarget.includes('mail.faizal.uk') ||
      (typeof window !== 'undefined' && window.location.hostname.toLowerCase() === 'mail.faizal.uk')
        ? 'Stalwart Mail'
        : pathname === '/account' || pathname.startsWith('/account/')
          ? 'Nexus Account'
          : pathname.includes('admin')
            ? 'Nexus Admin Console'
          : typeof window !== 'undefined'
            ? window.location.hostname
            : 'Nexus application'
    );
    this.onStateChange = options.onStateChange || null;
    this.token = this.getStoredToken();
    this.user = this.getStoredUser();
  }

  getStoredToken() {
    try {
      return localStorage.getItem(this.storageKey) || null;
    } catch (_) {
      return null;
    }
  }

  getStoredUser() {
    try {
      const u = localStorage.getItem(this.userKey);
      return u ? JSON.parse(u) : null;
    } catch (_) {
      return null;
    }
  }

  setSession(token, user) {
    this.token = token;
    this.user = user;
    try {
      if (token) {
        localStorage.setItem(this.storageKey, token);
      } else {
        localStorage.removeItem(this.storageKey);
      }
      if (user) {
        localStorage.setItem(this.userKey, JSON.stringify(user));
      } else {
        localStorage.removeItem(this.userKey);
      }
    } catch (_) {}

    if (typeof this.onStateChange === 'function') {
      this.onStateChange({ token: this.token, user: this.user });
    }
  }

  isAuthenticated() {
    return Boolean(this.token);
  }

  getAccessToken() {
    return this.token;
  }

  getUser() {
    return this.user;
  }

  async getPlatformVersion() {
    if (typeof navigator === 'undefined' || !navigator.userAgentData?.getHighEntropyValues) {
      return null;
    }
    try {
      const hints = await navigator.userAgentData.getHighEntropyValues(['platformVersion']);
      return hints.platformVersion || null;
    } catch {
      return null;
    }
  }

  async request(path, options = {}) {
    const { responseType = 'json', ...fetchOptions } = options;
    const headers = {
      'Content-Type': 'application/json',
      ...(fetchOptions.headers || {})
    };

    if (this.token) {
      headers['Authorization'] = `Bearer ${this.token}`;
    }

    const res = await fetch(`${this.baseUrl}${path}`, {
      credentials: 'include',
      ...fetchOptions,
      headers
    });

    // If a stale localStorage Bearer token failed, retry once using the .faizal.uk HttpOnly cookie
    if (res.status === 401 && headers['Authorization']) {
      this.setSession(null, null);
      const retryHeaders = { ...headers };
      delete retryHeaders['Authorization'];
      const retryRes = await fetch(`${this.baseUrl}${path}`, {
        credentials: 'include',
        ...fetchOptions,
        headers: retryHeaders
      });
      if (!retryRes.ok) {
        const retryData = await retryRes.json().catch(() => ({}));
        const err = new Error(retryData.error || `HTTP ${retryRes.status}`);
        err.status = retryRes.status;
        err.account_exists = retryData.account_exists;
        throw err;
      }
      return responseType === 'text' ? retryRes.text() : retryRes.json().catch(() => ({}));
    }

    if (!res.ok) {
      const data = await res.json().catch(() => ({}));
      const err = new Error(data.error || `HTTP ${res.status}`);
      err.status = res.status;
      err.account_exists = data.account_exists;
      throw err;
    }
    return responseType === 'text' ? res.text() : res.json().catch(() => ({}));
  }

  // ── Password Authentication ────────────────────────────────────────────────

  async login(identifier, password, deviceName = 'Web Browser', productName = this.clientProductName) {
    const platformVersion = await this.getPlatformVersion();
    const data = await this.request('/api/auth/login', {
      method: 'POST',
      headers: {
        'X-Nexus-Product': productName,
        ...(platformVersion ? { 'X-Nexus-Platform-Version': platformVersion } : {})
      },
      body: JSON.stringify({ identifier, password, device_name: deviceName })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  async register(email, fullName, password = null, username = null) {
    const data = await this.request('/api/auth/register', {
      method: 'POST',
      body: JSON.stringify({ email, full_name: fullName, password, username })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  // ── Passwordless Authentication ────────────────────────────────────────────

  async sendMagicLink(email, allowCreate = true, productName = this.clientProductName) {
    return this.request('/api/auth/magic-link', {
      method: 'POST',
      headers: { 'X-Nexus-Product': productName },
      body: JSON.stringify({ email, allow_create: allowCreate })
    });
  }

  async verifyMagicLink(token) {
    const data = await this.request(`/api/auth/verify-magic-link?token=${encodeURIComponent(token)}`);
    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  async sendOtp(email, allowCreate = true, productName = this.clientProductName) {
    return this.request('/api/auth/otp/send', {
      method: 'POST',
      headers: { 'X-Nexus-Product': productName },
      body: JSON.stringify({ email, allow_create: allowCreate })
    });
  }

  async verifyOtp(email, code, deviceName = 'Web Browser', productName = this.clientProductName) {
    const data = await this.request('/api/auth/otp/verify', {
      method: 'POST',
      headers: { 'X-Nexus-Product': productName },
      body: JSON.stringify({ email, code, device_name: deviceName })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  // ── Password Reset & Security Questions ────────────────────────────────────

  async requestPasswordReset(email, productName = this.clientProductName) {
    return this.request('/api/auth/password-reset/request', {
      method: 'POST',
      headers: { 'X-Nexus-Product': productName },
      body: JSON.stringify({ email })
    });
  }

  async confirmPasswordReset(token, newPassword) {
    return this.request('/api/auth/password-reset/confirm', {
      method: 'POST',
      body: JSON.stringify({ token, new_password: newPassword })
    });
  }

  async getSecurityQuestions() {
    return this.request('/api/auth/security-questions');
  }

  async setupSecurityQuestion(questionKey, answer) {
    return this.request('/api/auth/security-questions/setup', {
      method: 'POST',
      body: JSON.stringify({ question_key: questionKey, answer })
    });
  }

  async recoverWithSecurityQuestion(identifier, answer, newPassword = null) {
    const data = await this.request('/api/auth/security-questions/recover', {
      method: 'POST',
      body: JSON.stringify({ identifier, answer, new_password: newPassword })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  // ── Social OAuth ───────────────────────────────────────────────────────────

  async loginWithGoogle(idToken, deviceName = 'Web Browser') {
    const data = await this.request('/api/auth/google', {
      method: 'POST',
      body: JSON.stringify({ credential: idToken, device_name: deviceName })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  async loginWithMeta(accessToken) {
    const data = await this.request('/api/auth/meta', {
      method: 'POST',
      body: JSON.stringify({ credential: accessToken })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  // ── WebAuthn / Passkeys ────────────────────────────────────────────────────

  static bufferToBase64Url(buffer) {
    const bytes = new Uint8Array(buffer);
    let binary = '';
    for (let i = 0; i < bytes.byteLength; i += 1) {
      binary += String.fromCharCode(bytes[i]);
    }
    return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  static base64UrlToBuffer(base64Url) {
    const padded = String(base64Url).replace(/-/g, '+').replace(/_/g, '/');
    const padLen = (4 - (padded.length % 4)) % 4;
    const binary = atob(padded + '='.repeat(padLen));
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      bytes[i] = binary.charCodeAt(i);
    }
    return bytes.buffer;
  }

  supportsPasskeys() {
    return typeof window !== 'undefined' && typeof window.PublicKeyCredential === 'function';
  }

  async listPasskeys() {
    return this.request('/api/auth/webauthn/credentials');
  }

  async deletePasskey(credentialId) {
    return this.request(`/api/auth/webauthn/credentials/${encodeURIComponent(credentialId)}`, {
      method: 'DELETE'
    });
  }

  async registerPasskey(deviceName = 'Passkey') {
    if (!this.supportsPasskeys()) {
      throw new Error('Passkeys are not supported in this browser.');
    }
    const optsRes = await this.request('/api/auth/webauthn/registration-options');
    const opts = optsRes.options;
    const publicKey = {
      ...opts,
      challenge: NexusAuthClient.base64UrlToBuffer(opts.challenge),
      user: {
        ...opts.user,
        id: NexusAuthClient.base64UrlToBuffer(opts.user.id)
      },
      excludeCredentials: (opts.excludeCredentials || []).map((c) => ({
        ...c,
        id: NexusAuthClient.base64UrlToBuffer(c.id)
      }))
    };

    const cred = await navigator.credentials.create({ publicKey });
    if (!cred) {
      throw new Error('Passkey registration was cancelled.');
    }
    const spki = typeof cred.response.getPublicKey === 'function' ? cred.response.getPublicKey() : null;
    if (!spki) {
      throw new Error('Browser did not return a SPKI public key for this passkey.');
    }
    const alg = typeof cred.response.getPublicKeyAlgorithm === 'function'
      ? cred.response.getPublicKeyAlgorithm()
      : -7;
    const transports = typeof cred.response.getTransports === 'function'
      ? cred.response.getTransports()
      : [];

    return this.request('/api/auth/webauthn/registration-verify', {
      method: 'POST',
      body: JSON.stringify({
        challenge_key: optsRes.challenge_key,
        id: cred.id,
        raw_id: NexusAuthClient.bufferToBase64Url(cred.rawId),
        device_name: deviceName,
        transports,
        algorithm: alg,
        response: {
          clientDataJSON: NexusAuthClient.bufferToBase64Url(cred.response.clientDataJSON),
          publicKey: NexusAuthClient.bufferToBase64Url(spki),
          publicKeyAlgorithm: alg,
          transports
        }
      })
    });
  }

  async loginWithPasskey(identifier = '') {
    if (!this.supportsPasskeys()) {
      throw new Error('Passkeys are not supported in this browser.');
    }
    const qs = identifier ? `?identifier=${encodeURIComponent(identifier.trim())}` : '';
    const optsRes = await this.request(`/api/auth/webauthn/authentication-options${qs}`);
    const opts = optsRes.options;
    const publicKey = {
      ...opts,
      challenge: NexusAuthClient.base64UrlToBuffer(opts.challenge),
      allowCredentials: (opts.allowCredentials || []).map((c) => ({
        ...c,
        id: NexusAuthClient.base64UrlToBuffer(c.id)
      }))
    };

    const assertion = await navigator.credentials.get({ publicKey });
    if (!assertion) {
      throw new Error('Passkey sign-in was cancelled.');
    }

    const data = await this.request('/api/auth/webauthn/authentication-verify', {
      method: 'POST',
      body: JSON.stringify({
        challenge_key: optsRes.challenge_key,
        id: assertion.id,
        response: {
          clientDataJSON: NexusAuthClient.bufferToBase64Url(assertion.response.clientDataJSON),
          authenticatorData: NexusAuthClient.bufferToBase64Url(assertion.response.authenticatorData),
          signature: NexusAuthClient.bufferToBase64Url(assertion.response.signature)
        }
      })
    });

    if (data.success && data.token) {
      this.setSession(data.token, data.user);
    }
    return data;
  }

  // ── Profile & Session ──────────────────────────────────────────────────────

  async getProfile() {
    const data = await this.request('/api/auth/me');
    if (data.success && data.user) {
      this.user = data.user;
      try {
        localStorage.setItem(this.userKey, JSON.stringify(data.user));
      } catch (_) {}
    }
    return data;
  }

  async logout() {
    try {
      await this.request('/api/auth/logout', { method: 'POST' });
    } catch (_) {}
    this.setSession(null, null);
  }

  // ── OIDC Discovery (Google / Auth0 / Clerk pattern) ────────────────────────

  async discover() {
    if (this._discovery) return this._discovery;
    const url = `${this.issuer}/.well-known/openid-configuration`;
    const res = await fetch(url, { credentials: 'omit' });
    if (!res.ok) {
      throw new Error(`OIDC discovery failed (HTTP ${res.status}) at ${url}`);
    }
    this._discovery = await res.json();
    return this._discovery;
  }

  loginRedirect(returnTo) {
    if (typeof window === 'undefined') return;
    const next = returnTo || window.location.href;
    window.location.replace(`${this.issuer}/?next=${encodeURIComponent(next)}`);
  }

  ssoLogoutRedirect(returnTo) {
    if (typeof window === 'undefined') return;
    const next = returnTo || `${this.issuer}/account`;
    window.location.replace(`${this.baseUrl}/api/auth/sso-logout?next=${encodeURIComponent(next)}`);
  }

  async exchangeSsoSession(token = this.token) {
    return this.request('/api/auth/sso-session', {
      method: 'POST',
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
  }

  // ── Account Management (Sessions, Grants, Apps, PATs, Devices, Activity) ───

  async listSessions() {
    return this.request('/api/auth/sessions');
  }

  async revokeSession(id) {
    return this.request(`/api/auth/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async revokeAllSessions() {
    return this.request('/api/auth/sessions', { method: 'DELETE' });
  }

  async revealToken(id) {
    return this.request(`/api/auth/tokens/${encodeURIComponent(id)}/reveal`);
  }

  async approveDeviceCode(userCode) {
    return this.request('/api/auth/device/approve', {
      method: 'POST',
      body: JSON.stringify({ user_code: userCode }),
    });
  }

  async setupPin(pin) {
    return this.request('/api/auth/pin/setup', {
      method: 'POST',
      body: JSON.stringify({ pin }),
    });
  }

  async updatePin(payload) {
    return this.request('/api/auth/pin/update', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async listGrants() {
    return this.request('/api/auth/grants');
  }

  async createGrant(appId, scopes) {
    return this.request(`/api/auth/grants/${encodeURIComponent(appId)}`, {
      method: 'POST',
      body: JSON.stringify({ scopes }),
    });
  }

  async revokeGrant(id) {
    return this.request(`/api/auth/grants/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async listApps() {
    return this.request('/api/auth/apps');
  }

  async listTokens() {
    return this.request('/api/auth/tokens');
  }

  async createToken(payload) {
    return this.request('/api/auth/tokens', {
      method: 'POST',
      body: JSON.stringify(payload),
    });
  }

  async revokeToken(id) {
    return this.request(`/api/auth/tokens/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async listDevices() {
    return this.request('/api/auth/devices');
  }

  async revokeDevice(id) {
    return this.request(`/api/auth/devices/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  async listActivity() {
    return this.request('/api/auth/activity');
  }
}

// Global singleton instance for easy import
export const nexusAuth = new NexusAuthClient();
