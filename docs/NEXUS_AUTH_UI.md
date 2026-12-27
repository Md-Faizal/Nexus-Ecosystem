# Nexus Auth UI

## Shared components

- `apps/web/src/shared/NexusAuthModal.jsx` is the only React sign-in, registration, OTP, and recovery form.
- Default presentation is a compact dialog for admin and portfolio entry points.
- `fullPage` is the centered standalone presentation used by `/account`.
- `apps/web/src/shared/NexusAuthLoader.jsx` is the shared loading and success transition.
- `apps/web/src/shared/nexus-auth.css` owns shared modal, form, logo, and loader styling. Use the Nexus tokens from `tokens.css`.
- Server-rendered device, magic-link, reset, and OIDC login pages use the same FZ source SVG and matching CSS/animation from `services/core-hub/src/auth/pages.rs`.
- Large React and server-rendered auth cards use a 440px maximum width, 28px desktop padding, and 22px mobile padding. Keep the 24px desktop and 18px mobile corner radii aligned.
- Compact dialogs and `/account` use the same 440px card width and spacing; full-page mode changes only the backdrop and intro choreography.

## Motion

1. Full-page sign-in opens with the FZ mark centered in the card.
2. The mark moves to the top as the form enters.
3. Requests show the centered mark with a traced frame.
4. Successful authentication scales the FZ mark through the viewport before continuing.

Keep dialog and full-page forms on the shared component. Do not add product-specific auth forms, alternate logos, or one-off loading animations.

## Content

Use short labels and action-based buttons. Keep explanatory text only when needed to complete the task. Do not add marketing copy, invented service names, sample account data, or claims about unavailable features.

## Entry points

- `/account`: full-page sign-in and account controls (including **Passkeys / WebAuthn** registration, listing, and revocation inside **Security**, plus **Personal Access Tokens** with admin-only reveal toggle).
- Admin and portfolio protected actions: compact dialog via `PasscodeModal`.
- OIDC authorize, magic-link, password-reset, and device approval: server-rendered Nexus Auth pages.

When adding an auth entry point, use one of these presentations and keep the sign-in flow, spacing, FZ mark, loader, and status treatment consistent.

## App identity in auth emails

- React entry points pass their product name through `NexusAuthModal`/`PasscodeModal`; browser app shells may set `<meta name="nexus-product">` for SDK calls outside the modal.
- OTP, magic-link, and password-reset requests send `X-Nexus-Product`. The auth service uses that value for email subjects and body copy and escapes it before inserting it into HTML.
- Hosted integrations without an explicit product header use the available request metadata. Prefer explicit product metadata over hostname inference where the integration can provide it.
