export interface DocVolume {
  id: string;
  title: string;
  pdf: string;
  description: string;
}

export interface DocProject {
  id: string;
  name: string;
  repo: string;
  status: 'live' | 'coming-soon';
  description: string;
  htmlUrl?: string;
  pdfUrl?: string;
  badge?: string;
  volumes?: DocVolume[];
  stats?: { label: string; value: string }[];
}

export interface LiveSite {
  id: string;
  name: string;
  url: string;
  pingUrl?: string;
  category: 'core' | 'auth' | 'public' | 'ops';
  auth: 'Nexus Auth' | 'App Auth' | 'Public' | 'Basic / System';
  upstream: string;
  description: string;
  advanced?: string;
}

export interface ServerNode {
  id: string;
  alias: string;
  name: string;
  role: string;
  provider: string;
  locationOrHost: string;
  status: 'verified-live' | 'configured';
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
  group: 'Ops & Cloud' | 'Repositories' | 'Health & Docs';
  description: string;
}

export const MACOS_VOLUMES: DocVolume[] = [
  { id: 'architecture', title: 'Architecture & System Map', pdf: '/pdf/architecture.pdf', description: 'Component boundaries, request paths, and ownership.' },
  { id: 'developer-workflows', title: 'Developer Setup & Commands', pdf: '/pdf/developer-workflows.pdf', description: 'Workstation prerequisites, launch commands, checks.' },
  { id: 'backend-rust', title: 'Backend & Rust Core', pdf: '/pdf/backend-rust.pdf', description: 'Express API, data ownership, Rust/WASM boundaries.' },
  { id: 'backend-security', title: 'Backend API & Security', pdf: '/pdf/backend-security.pdf', description: 'Routing, auth boundaries, and session security.' },
  { id: 'data-and-domains', title: 'Data & Business Domains', pdf: '/pdf/data-and-domains.pdf', description: 'SQLite schema, billing, ledger, orders, contacts.' },
  { id: 'billing-workflows', title: 'Billing & Payment Lifecycles', pdf: '/pdf/billing-workflows.pdf', description: 'Invoices, credit notes, payment allocation.' },
  { id: 'realtime-sync', title: 'Realtime Sync & Events', pdf: '/pdf/realtime-sync.pdf', description: 'SSE streams, BroadcastChannel, cache invalidation.' },
  { id: 'web-frontends', title: 'Web Frontends', pdf: '/pdf/web-frontends.pdf', description: 'Vanilla macOS web shell and Zentra React SPA.' },
  { id: 'android-pos', title: 'Android POS', pdf: '/pdf/android-pos.pdf', description: 'Kotlin, Jetpack Compose, Material 3, releases.' },
  { id: 'operations', title: 'Operations & Deployment', pdf: '/pdf/operations.pdf', description: 'Health checks, CI workflows, VM topology.' },
];

export const DOC_PROJECTS: DocProject[] = [
  {
    id: 'macos',
    name: 'MacOS Business Suite',
    repo: 'Md-Faizal/MacOS-Web-and-App',
    status: 'live',
    badge: 'Source-verified',
    description: 'Complete engineering handbook covering architecture, Express/SQLite API, Rust/WASM core, web desktop, Zentra, Android POS, and operations.',
    htmlUrl: '/macos/',
    pdfUrl: '/pdf/',
    stats: [
      { label: 'Chapters', value: '28' },
      { label: 'PDF Volumes', value: '10 + Master' },
      { label: 'Published Path', value: '/macos/' },
    ],
    volumes: MACOS_VOLUMES,
  },
  {
    id: 'zentra',
    name: 'Zentra ERP & Analytics',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/zentra)',
    status: 'coming-soon',
    description: 'React 19 + TypeScript analytics dashboard, reporting contracts, and migration notes from the vanilla web desktop.',
  },
  {
    id: 'customer-portal',
    name: 'Unified Customer Portal',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/customer-portal + services/portal-gateway)',
    status: 'coming-soon',
    description: 'Public customer ledger portal and Rust Axum edge/BFF gateway architecture.',
  },
  {
    id: 'android',
    name: 'Android POS App',
    repo: 'Md-Faizal/MacOS-Web-and-App (apps/android)',
    status: 'coming-soon',
    description: 'Kotlin + Jetpack Compose mobile POS workflows, offline cache, and APK release automation.',
  },
  {
    id: 'nexus',
    name: 'Nexus Ecosystem & Central Auth',
    repo: 'Md-Faizal/Nexus-Ecosystem',
    status: 'coming-soon',
    description: 'Central SSO auth hub, cluster mesh daemon, desktop client, portfolio, and infrastructure runbooks.',
  },
  {
    id: 'suite-core',
    name: 'Rust Suite Core (WASM / Native)',
    repo: 'Md-Faizal/MacOS-Web-and-App (packages/suite-core)',
    status: 'coming-soon',
    description: 'Shared Rust compute crate, WASM bridge, JNI exports, and parity benchmarks.',
  },
];

export const LIVE_SITES: LiveSite[] = [
  {
    id: 'mac',
    name: 'MacOS Business Suite',
    url: 'https://mac.faizal.uk',
    pingUrl: 'https://mac.faizal.uk/health/suite',
    category: 'core',
    auth: 'App Auth',
    upstream: 'macos_backend (3001/3004)',
    description: 'Main web desktop shell & shared Express/SQLite API.',
    advanced: 'Blue/Green Docker slots serving dist/ and apps/web-desktop/. Deep suite check at /health/suite.',
  },
  {
    id: 'erp',
    name: 'Zentra ERP & Analytics',
    url: 'https://erp.faizal.uk',
    pingUrl: 'https://erp.faizal.uk/',
    category: 'core',
    auth: 'App Auth',
    upstream: 'macos_backend + apps/zentra/dist',
    description: 'Modern React 19 + TypeScript analytics & ERP frontend.',
    advanced: 'Volume-mounted static dist updated directly by deploy-zentra.yml with no container restart.',
  },
  {
    id: 'uca',
    name: 'Unified Customer Portal',
    url: 'https://uca.faizal.uk',
    pingUrl: 'https://uca.faizal.uk/health',
    category: 'public',
    auth: 'Public',
    upstream: 'portal_backend (3005/3006)',
    description: 'Customer ledger & invoice lookup served via Rust Axum gateway.',
    advanced: 'PORTAL_STATIC_DIR=/app/apps/customer-portal/dist with stale-cache fallback and rate limiting.',
  },
  {
    id: 'utkal',
    name: 'Utkal Chemical Aushadhalaya',
    url: 'https://utkal.faizal.uk',
    pingUrl: 'https://utkal.faizal.uk/',
    category: 'public',
    auth: 'Public',
    upstream: 'Static Nginx (apps/uca-compliance-site)',
    description: 'Official public brand, product catalog, and compliance site.',
    advanced: 'Served directly by host Nginx from /home/ubuntu/MacOS-Production/apps/uca-compliance-site.',
  },
  {
    id: 'docs',
    name: 'Nexus Docs Hub',
    url: 'https://docs.faizal.uk',
    pingUrl: 'https://docs.faizal.uk/',
    category: 'ops',
    auth: 'Nexus Auth',
    upstream: 'Static Nginx (apps/docs-portal/dist)',
    description: 'Central ecosystem docs portal, live URL directory, and infra hub.',
    advanced: 'Gated by auth_request /_nexus_auth → 127.0.0.1:3002/api/auth/verify-admin.',
  },
  {
    id: 'faizal',
    name: 'Nexus Core & Portfolio',
    url: 'https://faizal.uk',
    pingUrl: 'https://faizal.uk/health',
    category: 'auth',
    auth: 'Public',
    upstream: 'nexus_core_peers (personal-site-rust)',
    description: 'Central Nexus SSO auth hub and personal portfolio.',
    advanced: 'Provides /api/auth/sso-login and /api/auth/sso-logout for protected subdomains.',
  },
  {
    id: 'nexus',
    name: 'Nexus Hub Dashboard',
    url: 'https://nexus.faizal.uk',
    category: 'auth',
    auth: 'Nexus Auth',
    upstream: 'http://127.0.0.1:3010',
    description: 'Nexus ecosystem hub web interface.',
    advanced: 'Proxied with WebSocket upgrade support via host Nginx.',
  },
  {
    id: 'mail',
    name: 'Stalwart Mail Server',
    url: 'https://mail.faizal.uk',
    pingUrl: 'https://mail.faizal.uk/health',
    category: 'auth',
    auth: 'Nexus Auth',
    upstream: 'http://127.0.0.1:8080 (stalwart-mail)',
    description: 'WebAdmin, JMAP, CalDAV/CardDAV mail server.',
    advanced: '/admin and /account gated by Nexus Auth; /health proxies /healthz/ready.',
  },
  {
    id: 'cockpit',
    name: 'Server Cockpit',
    url: 'https://cockpit.faizal.uk',
    category: 'ops',
    auth: 'Basic / System',
    upstream: 'http://127.0.0.1:9090',
    description: 'Linux system administration & metrics console.',
    advanced: 'Host Cockpit service on my-mac exposed via Nginx.',
  },
  {
    id: 'cs',
    name: 'CS Service',
    url: 'https://cs.faizal.uk',
    category: 'ops',
    auth: 'App Auth',
    upstream: 'http://127.0.0.1:3005',
    description: 'Auxiliary service mapped to port 3005.',
    advanced: 'Host Nginx proxy pass to localhost:3005.',
  },
  {
    id: 'mine',
    name: 'Mine Service',
    url: 'https://mine.faizal.uk',
    category: 'ops',
    auth: 'App Auth',
    upstream: 'http://127.0.0.1:5000',
    description: 'Auxiliary service mapped to port 5000.',
    advanced: 'Host Nginx proxy pass to localhost:5000.',
  },
];

export const BETTERSTACK_MONITORS: BetterStackMonitor[] = [
  { key: 'core', name: 'Nexus Core & Portfolio', url: 'https://faizal.uk/health', defaultId: '36vor', defaultStyle: 'v1' },
  { key: 'macos', name: 'macOS Business Suite', url: 'https://mac.faizal.uk/health/suite', defaultId: '36vor', defaultStyle: 'v2' },
  { key: 'mail', name: 'Stalwart Mail (Web/JMAP)', url: 'https://mail.faizal.uk/health', defaultId: '36vor', defaultStyle: 'v3' },
];

export const SERVER_NODES: ServerNode[] = [
  {
    id: 'my-mac',
    alias: 'my-mac',
    name: 'Primary VM 1 (macos)',
    role: 'Primary Production',
    provider: 'Oracle Cloud (Ubuntu)',
    locationOrHost: 'SSH alias: my-mac / mac',
    status: 'verified-live',
    containers: ['macos-server-green', 'personal-site-rust', 'cloudflared', 'stalwart-mail'],
    ports: [
      { port: '3001 / 3004', service: 'MacOS API (Blue / Green)' },
      { port: '3005 / 3006', service: 'Portal Gateway (Blue / Green)' },
      { port: '3002', service: 'Nexus verify-admin auth' },
      { port: '3010', service: 'Nexus Hub' },
      { port: '8080', service: 'Stalwart Mail' },
      { port: '9090', service: 'Cockpit' },
      { port: '5000', service: 'Mine Service' },
    ],
    notes: 'Primary traffic node behind Cloudflare Tunnel (127.0.0.1:80). Hosts LiteFS/SQLite primary and Stalwart Mail.',
  },
  {
    id: 'cos',
    alias: 'cos',
    name: 'Secondary VM 2 (container-of-souls)',
    role: 'Standby / HA Failover',
    provider: 'Oracle Cloud (Ubuntu)',
    locationOrHost: 'SSH alias: cos / container-of-souls',
    status: 'verified-live',
    containers: ['macos-server-green', 'personal-site-rust', 'cloudflared', 'threater-app'],
    ports: [
      { port: '3001 / 3004', service: 'MacOS API (Blue / Green)' },
      { port: '3005 / 3006', service: 'Portal Gateway (Blue / Green)' },
    ],
    notes: 'Hot standby mirror receiving automated deploys from deploy-backend.yml, deploy-zentra.yml, and build-documentation.yml.',
  },
  {
    id: 'prometheus',
    alias: 'prometheus',
    name: 'Prometheus (GCP Node)',
    role: 'Cloud Auxiliary / Quorum',
    provider: 'Google Cloud Platform',
    locationOrHost: 'SSH alias: prometheus / pro / gcp',
    status: 'configured',
    containers: ['Configured in SSH & Nexus cluster'],
    ports: [],
    notes: 'Tracked in Nexus Cluster tab alongside primary and standby nodes.',
  },
  {
    id: 'zorin',
    alias: 'zorin',
    name: 'Zorin (LAN Host)',
    role: 'Local Network Workstation / Node',
    provider: 'Local LAN',
    locationOrHost: '192.168.29.36',
    status: 'configured',
    containers: [],
    ports: [],
    notes: 'Local LAN machine configured in SSH config.',
  },
];

export const QUICK_LINKS: QuickLink[] = [
  {
    name: 'Cloudflare Dashboard',
    url: 'https://dash.cloudflare.com/',
    group: 'Ops & Cloud',
    description: 'DNS, SSL, caching, and domain controls for faizal.uk.',
  },
  {
    name: 'Cloudflare Zero Trust & Tunnels',
    url: 'https://one.dash.cloudflare.com/',
    group: 'Ops & Cloud',
    description: 'Manage cloudflared tunnel public hostnames and access policies.',
  },
  {
    name: 'Better Stack Uptime',
    url: 'https://uptime.betterstack.com/',
    group: 'Ops & Cloud',
    description: 'Monitors, incidents, alerts, and status badge IDs.',
  },
  {
    name: 'Nexus Ecosystem Repo',
    url: 'https://github.com/Md-Faizal/Nexus-Ecosystem',
    group: 'Repositories',
    description: 'Central auth, cluster mesh, desktop, and this docs hub.',
  },
  {
    name: 'MacOS Suite Repo',
    url: 'https://github.com/Md-Faizal/MacOS-Web-and-App',
    group: 'Repositories',
    description: 'Monorepo for web-desktop, zentra, customer-portal, android, API, rust core.',
  },
  {
    name: 'Suite Deep Health Check',
    url: 'https://mac.faizal.uk/health/suite',
    group: 'Health & Docs',
    description: 'Checks API, all frontend builds, and live portal-gateway SPA.',
  },
  {
    name: 'MacOS Engineering Handbook',
    url: '/macos/',
    group: 'Health & Docs',
    description: 'Source-verified HTML handbook served behind Nexus Auth.',
  },
  {
    name: 'MacOS PDF Volumes',
    url: '/pdf/',
    group: 'Health & Docs',
    description: 'Auto-indexed directory of master PDF and 10 focused volumes.',
  },
];

export const CI_WORKFLOWS = [
  { repo: 'MacOS-Web-and-App', file: 'deploy-backend.yml', purpose: 'Builds web-desktop, customer-portal, Rust portal-gateway; blue/green deploy to my-mac + cos.' },
  { repo: 'MacOS-Web-and-App', file: 'deploy-zentra.yml', purpose: 'Lints, builds apps/zentra/dist, rsyncs to both VMs (no Docker restart).' },
  { repo: 'MacOS-Web-and-App', file: 'build-documentation.yml', purpose: 'Builds MacOS HTML/PDF handbook, rsyncs to /macos/ and /pdf/ on both VMs.' },
  { repo: 'MacOS-Web-and-App', file: 'android-deploy.yml', purpose: 'Builds Android APK and publishes manifest/artifacts.' },
  { repo: 'Nexus-Ecosystem', file: 'deploy.yml', purpose: 'Builds & deploys Nexus Core & Portfolio (personal-site-rust + React).' },
  { repo: 'Nexus-Ecosystem', file: 'deploy-docs-portal.yml', purpose: 'Lints, builds apps/docs-portal/dist, rsyncs to docs.faizal.uk root on both VMs.' },
];

export const AI_ONBOARDING_PROMPT = `You are documenting a project in the Nexus / faizal.uk ecosystem and linking it to the central Nexus Docs Hub (https://docs.faizal.uk).

Follow this exact architecture (each repo owns its own docs; Nexus Fleet owns only the central hub):

1. Keep documentation source inside the project repository itself:
   - Place markdown/source docs under \`docs/\` in the project repo.
   - Generate a static HTML output (e.g., \`docs/site/\` with \`index.html\`, relative asset paths, and optional PDFs).
   - Never fabricate metrics, routes, or production claims — mark every fact as source-verified, test-verified, or needs-owner-confirmation.

2. Add a GitHub Actions workflow in the project repo that:
   - Triggers on push to the default branch when \`docs/**\` or manifests change (plus \`workflow_dispatch\`).
   - Builds the static docs site and verifies \`index.html\` exists.
   - Rsyncs the built static output to BOTH production VMs (\`my-mac\` and \`cos\`) under:
     \`/home/ubuntu/MacOS-Production/docs-sites/<project-slug>/\`
   - Uses \`--no-owner --no-group --omit-dir-times\` and ensures target directory is writable by \`ubuntu\`.

3. Register the project's subpath in \`infra/deploy/nginx/docs.faizal.uk\` (in \`Md-Faizal/Nexus-Ecosystem\`):
   - Keep EVERY location protected by:
     \`\`\`nginx
     auth_request /_nexus_auth;
     error_page 401 403 = @nexus_login;
     \`\`\`
   - Mount \`location /<project-slug>/\` pointing via \`alias\` to the deployed folder.

4. Link it in the central React hub (\`apps/docs-portal/src/data/catalog.ts\` in \`Md-Faizal/Nexus-Ecosystem\`):
   - Update the matching entry in \`DOC_PROJECTS\` from \`status: 'coming-soon'\` to \`status: 'live'\`.
   - Set \`htmlUrl: '/<project-slug>/'\`, optional \`pdfUrl\`, \`stats\`, and \`volumes\`.
   - Commit and push to \`master\` in \`Nexus-Ecosystem\` so \`deploy-docs-portal.yml\` publishes the updated hub automatically.

5. Verify:
   - Run \`tsc --noEmit\` and \`npm run build\` inside \`apps/docs-portal/\`.
   - Verify unauthenticated \`https://docs.faizal.uk/<project-slug>/\` returns HTTP 302 to \`https://faizal.uk/api/auth/sso-login\`.
   - Verify authenticated access renders HTML, styles, scripts, and PDFs cleanly.`;
