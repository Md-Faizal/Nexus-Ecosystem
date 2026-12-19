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
  upstream: string;
  summary: string;
  notes?: string;
}

export interface ServerNode {
  id: string;
  alias: string;
  name: string;
  role: string;
  host: string;
  status: 'live' | 'config';
  containers: string[];
  ports: { port: string; service: string }[];
  notes: string;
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
  group: 'Cloud' | 'Repos' | 'Endpoints';
  meta: string;
}

export const MACOS_VOLUMES: DocVolume[] = [
  { id: 'architecture', title: 'Architecture & System Map', pdf: '/pdf/architecture.pdf' },
  { id: 'developer-workflows', title: 'Developer Setup & Commands', pdf: '/pdf/developer-workflows.pdf' },
  { id: 'backend-rust', title: 'Backend & Rust Core', pdf: '/pdf/backend-rust.pdf' },
  { id: 'backend-security', title: 'API & Security Boundaries', pdf: '/pdf/backend-security.pdf' },
  { id: 'data-and-domains', title: 'Data & Domains', pdf: '/pdf/data-and-domains.pdf' },
  { id: 'billing-workflows', title: 'Billing & Payments', pdf: '/pdf/billing-workflows.pdf' },
  { id: 'realtime-sync', title: 'Realtime Sync & Events', pdf: '/pdf/realtime-sync.pdf' },
  { id: 'web-frontends', title: 'Web Frontends', pdf: '/pdf/web-frontends.pdf' },
  { id: 'android-pos', title: 'Android POS', pdf: '/pdf/android-pos.pdf' },
  { id: 'operations', title: 'Operations & Deploy', pdf: '/pdf/operations.pdf' },
];

export const DOC_PROJECTS: DocProject[] = [
  {
    id: 'macos',
    name: 'MacOS Business Suite',
    repo: 'Md-Faizal/MacOS-Web-and-App',
    status: 'live',
    summary: 'Express/SQLite API, Rust/WASM core, web desktop, Zentra, Android POS, ops.',
    htmlUrl: '/macos/',
    pdfUrl: '/pdf/',
    stats: [
      { label: 'Chapters', value: '28' },
      { label: 'Volumes', value: '10' },
      { label: 'Route', value: '/macos/' },
    ],
    volumes: MACOS_VOLUMES,
  },
  {
    id: 'zentra',
    name: 'Zentra ERP',
    repo: 'MacOS-Web-and-App/apps/zentra',
    status: 'planned',
    summary: 'React 19 + TS analytics frontend.',
  },
  {
    id: 'customer-portal',
    name: 'Customer Portal',
    repo: 'MacOS-Web-and-App/apps/customer-portal',
    status: 'planned',
    summary: 'Public ledger UI + Rust Axum gateway.',
  },
  {
    id: 'android',
    name: 'Android POS',
    repo: 'MacOS-Web-and-App/apps/android',
    status: 'planned',
    summary: 'Kotlin + Compose app, APK release.',
  },
  {
    id: 'nexus',
    name: 'Nexus & Central Auth',
    repo: 'Md-Faizal/Nexus-Ecosystem',
    status: 'planned',
    summary: 'SSO hub, cluster mesh, desktop client.',
  },
  {
    id: 'suite-core',
    name: 'Rust Suite Core',
    repo: 'MacOS-Web-and-App/packages/suite-core',
    status: 'planned',
    summary: 'WASM bridge, JNI exports, compute crate.',
  },
];

export const LIVE_SITES: LiveSite[] = [
  {
    id: 'mac',
    name: 'MacOS Suite',
    url: 'https://mac.faizal.uk',
    pingUrl: 'https://mac.faizal.uk/health/suite',
    category: 'core',
    auth: 'App',
    upstream: 'macos_backend (3001/3004)',
    summary: 'Web desktop + Express/SQLite API.',
    notes: 'Blue/Green Docker. Deep check: /health/suite.',
  },
  {
    id: 'erp',
    name: 'Zentra ERP',
    url: 'https://erp.faizal.uk',
    pingUrl: 'https://erp.faizal.uk/',
    category: 'core',
    auth: 'App',
    upstream: 'apps/zentra/dist',
    summary: 'React 19 + TS ERP dashboard.',
    notes: 'Volume-mounted static dist; no restart on deploy.',
  },
  {
    id: 'uca',
    name: 'Customer Portal',
    url: 'https://uca.faizal.uk',
    pingUrl: 'https://uca.faizal.uk/health',
    category: 'public',
    auth: 'Public',
    upstream: 'portal_backend (3005/3006)',
    summary: 'Public ledger via Rust Axum gateway.',
    notes: 'PORTAL_STATIC_DIR=/app/apps/customer-portal/dist.',
  },
  {
    id: 'utkal',
    name: 'Utkal Chemical',
    url: 'https://utkal.faizal.uk',
    pingUrl: 'https://utkal.faizal.uk/',
    category: 'public',
    auth: 'Public',
    upstream: 'apps/uca-compliance-site',
    summary: 'Brand, catalog, compliance site.',
    notes: 'Static Nginx root on both VMs.',
  },
  {
    id: 'docs',
    name: 'Docs Hub',
    url: 'https://docs.faizal.uk',
    pingUrl: 'https://docs.faizal.uk/',
    category: 'ops',
    auth: 'Nexus',
    upstream: 'apps/docs-portal/dist',
    summary: 'Central docs + URL + infra index.',
    notes: 'auth_request /_nexus_auth → 127.0.0.1:3002/api/auth/verify-admin.',
  },
  {
    id: 'faizal',
    name: 'Nexus Core',
    url: 'https://faizal.uk',
    pingUrl: 'https://faizal.uk/health',
    category: 'auth',
    auth: 'Public',
    upstream: 'personal-site-rust (3002)',
    summary: 'SSO IdP + personal site.',
    notes: 'Serves /api/auth/sso-login and /admin?next=...',
  },
  {
    id: 'nexus',
    name: 'Nexus Hub',
    url: 'https://nexus.faizal.uk',
    category: 'auth',
    auth: 'Nexus',
    upstream: '127.0.0.1:3010',
    summary: 'Nexus web interface.',
    notes: 'Nginx proxy with WebSocket upgrade.',
  },
  {
    id: 'mail',
    name: 'Stalwart Mail',
    url: 'https://mail.faizal.uk',
    pingUrl: 'https://mail.faizal.uk/health',
    category: 'auth',
    auth: 'Nexus',
    upstream: '127.0.0.1:8080',
    summary: 'WebAdmin, JMAP, CalDAV/CardDAV.',
    notes: '/admin & /account gated by Nexus SSO.',
  },
  {
    id: 'cockpit',
    name: 'Cockpit',
    url: 'https://cockpit.faizal.uk',
    category: 'ops',
    auth: 'System',
    upstream: '127.0.0.1:9090',
    summary: 'Linux host metrics & shell.',
    notes: 'Cockpit service on my-mac.',
  },
  {
    id: 'cs',
    name: 'CS Service',
    url: 'https://cs.faizal.uk',
    category: 'ops',
    auth: 'App',
    upstream: '127.0.0.1:3005',
    summary: 'Proxied service on port 3005.',
  },
  {
    id: 'mine',
    name: 'Mine Service',
    url: 'https://mine.faizal.uk',
    category: 'ops',
    auth: 'App',
    upstream: '127.0.0.1:5000',
    summary: 'Proxied service on port 5000.',
  },
];

export const BETTERSTACK_MONITORS: BetterStackMonitor[] = [
  { key: 'core', name: 'Nexus Core', url: 'https://faizal.uk/health', defaultId: '36vor', defaultStyle: 'v1' },
  { key: 'macos', name: 'MacOS Suite', url: 'https://mac.faizal.uk/health/suite', defaultId: '36vor', defaultStyle: 'v2' },
  { key: 'mail', name: 'Stalwart Mail', url: 'https://mail.faizal.uk/health', defaultId: '36vor', defaultStyle: 'v3' },
];

export const SERVER_NODES: ServerNode[] = [
  {
    id: 'my-mac',
    alias: 'my-mac',
    name: 'my-mac',
    role: 'Primary VM · Oracle Ubuntu',
    host: 'ssh my-mac',
    status: 'live',
    containers: ['macos-server-green', 'personal-site-rust', 'cloudflared', 'stalwart-mail'],
    ports: [
      { port: '3001 / 3004', service: 'MacOS API (blue / green)' },
      { port: '3005 / 3006', service: 'Portal Gateway (blue / green)' },
      { port: '3002', service: 'Nexus Core & verify-admin' },
      { port: '3010', service: 'Nexus Hub' },
      { port: '8080', service: 'Stalwart Mail' },
      { port: '9090', service: 'Cockpit' },
      { port: '5000', service: 'Mine Service' },
    ],
    notes: 'LiteFS primary, Cloudflare Tunnel (127.0.0.1:80), Stalwart Mail.',
  },
  {
    id: 'cos',
    alias: 'cos',
    name: 'cos',
    role: 'Standby VM · Oracle Ubuntu',
    host: 'ssh cos (10.0.0.195)',
    status: 'live',
    containers: ['macos-server-green', 'personal-site-rust', 'cloudflared', 'threater-app'],
    ports: [
      { port: '3001 / 3004', service: 'MacOS API (blue / green)' },
      { port: '3005 / 3006', service: 'Portal Gateway (blue / green)' },
      { port: '3002', service: 'Nexus Core (peer)' },
    ],
    notes: 'Hot standby mirror receiving CI deploys from both repos.',
  },
  {
    id: 'prometheus',
    alias: 'prometheus',
    name: 'prometheus',
    role: 'GCP Node',
    host: 'ssh pro',
    status: 'config',
    containers: [],
    ports: [],
    notes: 'Configured in SSH & Nexus cluster mesh.',
  },
  {
    id: 'zorin',
    alias: 'zorin',
    name: 'zorin',
    role: 'LAN Workstation',
    host: '192.168.29.36',
    status: 'config',
    containers: [],
    ports: [],
    notes: 'Local network host in SSH config.',
  },
];

export const QUICK_LINKS: QuickLink[] = [
  { name: 'Cloudflare', url: 'https://dash.cloudflare.com/', group: 'Cloud', meta: 'DNS, SSL, caching' },
  { name: 'Zero Trust Tunnels', url: 'https://one.dash.cloudflare.com/', group: 'Cloud', meta: 'cloudflared routes & policies' },
  { name: 'Better Stack', url: 'https://uptime.betterstack.com/', group: 'Cloud', meta: 'Monitors & alerts' },
  { name: 'Nexus-Ecosystem', url: 'https://github.com/Md-Faizal/Nexus-Ecosystem', group: 'Repos', meta: 'Auth, cluster, docs-portal' },
  { name: 'MacOS-Web-and-App', url: 'https://github.com/Md-Faizal/MacOS-Web-and-App', group: 'Repos', meta: 'Suite monorepo' },
  { name: 'Suite Health', url: 'https://mac.faizal.uk/health/suite', group: 'Endpoints', meta: 'Deep suite JSON check' },
  { name: 'MacOS Handbook', url: '/macos/', group: 'Endpoints', meta: 'HTML docs' },
  { name: 'MacOS PDFs', url: '/pdf/', group: 'Endpoints', meta: 'Master + 10 volumes' },
];

export const CI_WORKFLOWS = [
  { repo: 'MacOS-Web-and-App', file: 'deploy-backend.yml', target: 'API, web-desktop, customer-portal, portal-gateway → my-mac + cos' },
  { repo: 'MacOS-Web-and-App', file: 'deploy-zentra.yml', target: 'apps/zentra/dist → my-mac + cos' },
  { repo: 'MacOS-Web-and-App', file: 'build-documentation.yml', target: '/macos/ & /pdf/ → my-mac + cos' },
  { repo: 'MacOS-Web-and-App', file: 'android-deploy.yml', target: 'Android APK + manifest' },
  { repo: 'Nexus-Ecosystem', file: 'deploy.yml', target: 'personal-site-rust + frontend/dist + public/ → my-mac + cos' },
  { repo: 'Nexus-Ecosystem', file: 'deploy-docs-portal.yml', target: 'apps/docs-portal/dist + nginx vhost → my-mac + cos' },
];

export const AI_ONBOARDING_PROMPT = `Document this project inside its own repo and link it to https://docs.faizal.uk.

1. Build static docs in this repo:
   - Source under \`docs/\`; static output with \`index.html\` and relative asset paths.
   - Verify every route, port, table, and command from code. Never invent metrics.

2. Add GitHub Actions deploy:
   - Trigger on push to default branch (\`docs/**\`) + \`workflow_dispatch\`.
   - Rsync built output to \`my-mac\` and \`cos\` at:
     \`/home/ubuntu/MacOS-Production/docs-sites/<slug>/\`
   - Use \`--no-owner --no-group --omit-dir-times\`.

3. Add route in \`Md-Faizal/Nexus-Ecosystem/infra/deploy/nginx/docs.faizal.uk\`:
   \`\`\`nginx
   location ^~ /<slug>/ {
       auth_request /_nexus_auth;
       error_page 401 403 = @nexus_login;
       alias /home/ubuntu/MacOS-Production/docs-sites/<slug>/;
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
