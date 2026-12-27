export interface DocVolume {
  id: string;
  title: string;
  pdf: string;
}

export interface DocProject {
  id: string;
  name: string;
  repo: string;
  status: 'live' | 'planned';
  summary: string;
  htmlUrl?: string;
  pdfUrl?: string;
  masterPdfUrl?: string;
  stats?: { label: string; value: string }[];
  volumes?: DocVolume[];
}

export interface LiveSite {
  id: string;
  name: string;
  url: string;
  pingUrl?: string;
  category: 'core' | 'auth' | 'public' | 'ops';
  auth: 'Nexus' | 'App' | 'Public' | 'System';
  summary: string;
}

export interface BetterStackMonitor {
  key: string;
  name: string;
  url: string;
  defaultId: string;
  defaultStyle: 'v1' | 'v2' | 'v3';
}

export interface QuickLink {
  name: string;
  url: string;
  group: 'Cloud' | 'Repositories' | 'Endpoints';
  meta: string;
  brand?: 'cloudflare' | 'zerotrust' | 'betterstack' | 'github' | 'health' | 'docs' | 'pdf';
}

export const DOC_PROJECTS: DocProject[] = [
  {
    id: 'android',
    name: 'Android POS',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/android)',
    status: 'planned',
    summary: 'Kotlin + Compose app, offline cache, APK releases.',
  },
  {
    id: 'customer-portal',
    name: 'Customer Portal',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/customer-portal)',
    status: 'planned',
    summary: 'Public ledger UI + Rust Axum gateway.',
  },
  {
    id: 'macos',
    name: 'MacOS Business Suite',
    repo: 'Md-Faizal/MacOS-Web-and-App',
    status: 'live',
    summary: 'Express/SQLite API, Rust/WASM core, web desktop, Zentra, Android POS, ops.',
    htmlUrl: '/macos/',
    pdfUrl: '/pdf/',
    masterPdfUrl: '/pdf/complete-handbook.pdf',
    stats: [
      { label: 'Chapters', value: '28' },
      { label: 'Volumes', value: '10' },
      { label: 'Route', value: '/macos/' },
    ],
    volumes: [
      { id: 'android-pos', title: 'Android POS', pdf: '/pdf/android-pos.pdf' },
      { id: 'backend-security', title: 'API & Security Boundaries', pdf: '/pdf/backend-security.pdf' },
      { id: 'architecture', title: 'Architecture & System Map', pdf: '/pdf/architecture.pdf' },
      { id: 'backend-rust', title: 'Backend & Rust Core', pdf: '/pdf/backend-rust.pdf' },
      { id: 'billing-workflows', title: 'Billing & Payments', pdf: '/pdf/billing-workflows.pdf' },
      { id: 'data-and-domains', title: 'Data & Domains', pdf: '/pdf/data-and-domains.pdf' },
      { id: 'developer-workflows', title: 'Developer Setup & Commands', pdf: '/pdf/developer-workflows.pdf' },
      { id: 'operations', title: 'Operations & Deploy', pdf: '/pdf/operations.pdf' },
      { id: 'realtime-sync', title: 'Realtime Sync & Events', pdf: '/pdf/realtime-sync.pdf' },
      { id: 'web-frontends', title: 'Web Frontends', pdf: '/pdf/web-frontends.pdf' },
    ],
  },
  {
    id: 'nexus',
    name: 'Nexus & Central Auth',
    repo: 'Md-Faizal/Nexus-Ecosystem',
    status: 'live',
    summary: 'Standalone nexus-auth IdP (OIDC/SSO, WebAuthn/Passkeys, OTP, Magic Links, PATs), self-hosted sqld cluster, quorum + Cloudflare Witness.',
    htmlUrl: 'https://auth.faizal.uk/account',
    stats: [
      { label: 'Service', value: 'nexus-auth' },
      { label: 'Auth', value: 'OIDC + Passkeys' },
      { label: 'DB', value: 'sqld × 3' },
    ],
  },
  {
    id: 'nexus-auth-sdk',
    name: '@nexus/auth SDK',
    repo: 'Md-Faizal/Nexus-Ecosystem (packages/nexus-auth)',
    status: 'live',
    summary: 'Shared JS client & React modal (NexusAuthClient, NexusAuthModal) covering Password, OTP, Magic Link, OAuth, PATs, and WebAuthn/Passkeys.',
    htmlUrl: 'https://github.com/Md-Faizal/Nexus-Ecosystem/blob/master/docs/NEXUS_AUTH.md',
    stats: [
      { label: 'Package', value: '@nexus/auth' },
      { label: 'Passkeys', value: 'WebAuthn L2/L3' },
      { label: 'Guide', value: 'NEXUS_AUTH.md' },
    ],
  },
  {
    id: 'suite-core',
    name: 'Rust Suite Core',
    repo: 'Md-Faizal/MacOS-Web-and-App (packages/suite-core)',
    status: 'planned',
    summary: 'Shared Rust compute crate, WASM bridge, JNI exports.',
  },
  {
    id: 'zentra',
    name: 'Zentra ERP',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/zentra)',
    status: 'planned',
    summary: 'React 19 + TS analytics dashboard.',
  },
];

export const LIVE_SITES: LiveSite[] = [
  { id: 'auth', name: 'Nexus Auth', url: 'https://auth.faizal.uk', pingUrl: 'https://auth.faizal.uk/health', category: 'auth', auth: 'Public', summary: 'Standalone SSO IdP, OIDC, Passkeys & Account Center.' },
  { id: 'admin', name: 'Admin Console', url: 'https://admin.faizal.uk', pingUrl: 'https://admin.faizal.uk/', category: 'core', auth: 'Nexus', summary: 'Fleet control, Quorum, Storefront & SRE tools.' },
  { id: 'cockpit', name: 'Cockpit', url: 'https://cockpit.faizal.uk', category: 'ops', auth: 'System', summary: 'Host metrics & shell.' },
  { id: 'cs', name: 'CS Service', url: 'https://cs.faizal.uk', category: 'ops', auth: 'App', summary: 'Auxiliary service.' },
  { id: 'docs', name: 'Docs Hub', url: 'https://docs.faizal.uk', pingUrl: 'https://docs.faizal.uk/', category: 'ops', auth: 'Nexus', summary: 'Central docs & index.' },
  { id: 'faizal', name: 'Nexus Portfolio', url: 'https://faizal.uk', pingUrl: 'https://faizal.uk/health', category: 'public', auth: 'Public', summary: 'Public portfolio & edge entry.' },
  { id: 'mac', name: 'MacOS Suite', url: 'https://mac.faizal.uk', pingUrl: 'https://mac.faizal.uk/healthz', category: 'core', auth: 'App', summary: 'Rust ERP/CRM + Web Desktop.' },
  { id: 'mail', name: 'Stalwart Mail', url: 'https://mail.faizal.uk', pingUrl: 'https://mail.faizal.uk/health', category: 'auth', auth: 'Nexus', summary: 'WebAdmin, JMAP, DAV.' },
  { id: 'mine', name: 'Mine Service', url: 'https://mine.faizal.uk', category: 'ops', auth: 'App', summary: 'Auxiliary service.' },
  { id: 'uca', name: 'Customer Portal', url: 'https://uca.faizal.uk', pingUrl: 'https://uca.faizal.uk/health', category: 'public', auth: 'Public', summary: 'Public ledger portal.' },
  { id: 'utkal', name: 'Utkal Chemical', url: 'https://utkal.faizal.uk', pingUrl: 'https://utkal.faizal.uk/', category: 'public', auth: 'Public', summary: 'Brand & compliance site.' },
  { id: 'erp', name: 'Zentra ERP', url: 'https://erp.faizal.uk', pingUrl: 'https://erp.faizal.uk/', category: 'core', auth: 'App', summary: 'React ERP dashboard.' },
];

export const BETTERSTACK_MONITORS: BetterStackMonitor[] = [
  { key: 'core', name: 'Nexus Core', url: 'https://faizal.uk/health', defaultId: '36vor', defaultStyle: 'v1' },
  { key: 'macos', name: 'MacOS Suite', url: 'https://mac.faizal.uk/health/suite', defaultId: '36vor', defaultStyle: 'v2' },
  { key: 'mail', name: 'Stalwart Mail', url: 'https://mail.faizal.uk/health', defaultId: '36vor', defaultStyle: 'v3' },
];

export const QUICK_LINKS: QuickLink[] = [
  { name: 'Better Stack', url: 'https://uptime.betterstack.com/', group: 'Cloud', meta: 'Uptime & alerts', brand: 'betterstack' },
  { name: 'Cloudflare Dashboard', url: 'https://dash.cloudflare.com/', group: 'Cloud', meta: 'DNS, SSL, cache', brand: 'cloudflare' },
  { name: 'Zero Trust Tunnels', url: 'https://one.dash.cloudflare.com/', group: 'Cloud', meta: 'Tunnels & policies', brand: 'zerotrust' },
  { name: 'MacOS-Web-and-App', url: 'https://github.com/Md-Faizal/MacOS-Web-and-App', group: 'Repositories', meta: 'Suite monorepo', brand: 'github' },
  { name: 'Nexus-Ecosystem', url: 'https://github.com/Md-Faizal/Nexus-Ecosystem', group: 'Repositories', meta: 'Auth, mesh, docs hub', brand: 'github' },
  { name: 'Nexus Auth Docs', url: 'https://github.com/Md-Faizal/Nexus-Ecosystem/blob/master/docs/NEXUS_AUTH.md', group: 'Endpoints', meta: 'API, OIDC, WebAuthn & SDK', brand: 'docs' },
  { name: 'OIDC Discovery', url: 'https://auth.faizal.uk/.well-known/openid-configuration', group: 'Endpoints', meta: 'OpenID Connect metadata', brand: 'health' },
  { name: 'MacOS Handbook', url: '/macos/', group: 'Endpoints', meta: 'HTML docs', brand: 'docs' },
  { name: 'MacOS PDFs', url: '/pdf/', group: 'Endpoints', meta: '10 volumes + master', brand: 'pdf' },
  { name: 'Suite Health', url: 'https://mac.faizal.uk/health/suite', group: 'Endpoints', meta: 'Deep JSON check', brand: 'health' },
];

export const AI_ONBOARDING_PROMPT = `Document this project inside its own repo and link it to https://docs.faizal.uk.

1. Build static docs in this repo:
   - Source under \`docs/\`; static output with \`index.html\` and relative asset paths.
   - Verify every route, schema, and command from code. Never invent metrics.

2. Add GitHub Actions deploy:
   - Trigger on push to default branch (\`docs/**\`) + \`workflow_dispatch\`.
   - Rsync built output to your configured target nodes under:
     \`<PROD_ROOT>/docs-sites/<slug>/\`
   - Use \`--no-owner --no-group --omit-dir-times\`.

3. Add route in \`Md-Faizal/Nexus-Ecosystem/infra/deploy/nginx/docs.faizal.uk\`:
   \`\`\`nginx
   location ^~ /<slug>/ {
       auth_request /_nexus_auth;
       error_page 401 403 = @nexus_login;
       alias <PROD_ROOT>/docs-sites/<slug>/;
       index index.html;
       try_files $uri $uri/ $uri.html /<slug>/index.html;
   }
   \`\`\`

4. Register in \`Md-Faizal/Nexus-Ecosystem/apps/docs-portal/src/data/catalog.ts\`:
   - Set \`status: 'live'\`, \`htmlUrl: '/<slug>/'\`, optional \`pdfUrl\`, \`stats\`, \`volumes\`.
   - Push to \`master\` so \`deploy-docs-portal.yml\` publishes it.

5. Verify:
   - \`npm --prefix apps/docs-portal run lint && npm --prefix apps/docs-portal run build\`
   - Unauthenticated \`https://docs.faizal.uk/<slug>/\` returns HTTP 302 to Nexus SSO.`;
