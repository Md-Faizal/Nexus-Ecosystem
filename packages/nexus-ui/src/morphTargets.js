/**
 * Shared Zentra-matched morph targets & top-dock FZ monogram landing geometry.
 * Every Nexus app uses the same centered floating top dock (max-w-4xl, top-4,
 * left FZ mark at h-6 w-auto), while each site's home screen has distinct
 * content proportions that the login card deforms into.
 */

export const TOP_DOCK_MAX_WIDTH = 896; // Tailwind max-w-4xl
export const TOP_DOCK_MARGIN_X = 24; // calc(100% - 24px)
export const TOP_DOCK_TOP = 16; // top-4
export const TOP_DOCK_HEIGHT = 46; // min-h-[46px] on header.floating-dock
export const FZ_DOCK_HEIGHT = 24; // h-6
export const FZ_ASPECT_RATIO = 240 / 130; // Matches fz-monogram.svg viewBox

/**
 * Compute the exact viewport rect of the left-edge FZ monogram inside the
 * centered floating top dock on account, admin, and docs.
 */
export function getTopDockLogoRect(viewportWidth = window.innerWidth) {
  const dockWidth = Math.min(Math.max(280, viewportWidth - TOP_DOCK_MARGIN_X), TOP_DOCK_MAX_WIDTH);
  const dockLeft = (viewportWidth - dockWidth) / 2;
  const borderLeft = 1; // 1px border on .floating-dock
  const padX = viewportWidth >= 640 ? 14 : 10; // sm:px-3.5 / px-2.5
  const pl1 = 4; // pl-1 on logo button
  const width = Math.round(FZ_DOCK_HEIGHT * FZ_ASPECT_RATIO);
  const height = FZ_DOCK_HEIGHT;
  const top = TOP_DOCK_TOP + Math.round((TOP_DOCK_HEIGHT - height) / 2);
  const left = dockLeft + borderLeft + padX + pl1;
  return { left, top, width, height };
}

/**
 * Resolve morph target key from a destination URL.
 */
export function resolveMorphTarget(nextUrl) {
  try {
    const u = new URL(nextUrl, window.location.origin);
    if (u.hostname === 'docs.faizal.uk') return 'docs';
    if (u.hostname === 'admin.faizal.uk' || u.pathname.startsWith('/admin')) return 'admin';
    if (u.hostname === 'mail.faizal.uk') return 'mail';
    if (u.pathname.startsWith('/account')) return 'account';
  } catch {
    // ignore
  }
  return 'account';
}

/**
 * Target card deformation geometries matching each site's actual home screen:
 * - account: centered profile hero + overview cards (max-w-5xl)
 * - admin: wide fleet dashboard grid (max-w-5xl, taller multi-row layout)
 * - docs: single wide documentation list surface (max-w-5xl, compact height)
 * - mail: full-viewport webmail shell
 */
export function getMorphTargetRect(targetKey, viewportWidth = window.innerWidth, viewportHeight = window.innerHeight) {
  const padX = viewportWidth >= 640 ? 48 : 32;
  const maxContentW = Math.min(Math.max(300, viewportWidth - padX), 1024); // max-w-5xl
  const topStart = 80; // pt-20 below floating top dock

  switch (targetKey) {
    case 'docs': {
      const height = Math.min(540, Math.max(320, viewportHeight - topStart - 112));
      return {
        left: (viewportWidth - maxContentW) / 2,
        top: topStart + 24,
        width: maxContentW,
        height,
        borderRadius: 22,
      };
    }
    case 'admin': {
      const height = Math.min(720, Math.max(420, viewportHeight - topStart - 104));
      return {
        left: (viewportWidth - maxContentW) / 2,
        top: topStart + 16,
        width: maxContentW,
        height,
        borderRadius: 24,
      };
    }
    case 'mail': {
      const margin = viewportWidth >= 640 ? 24 : 12;
      return {
        left: margin,
        top: margin,
        width: viewportWidth - margin * 2,
        height: viewportHeight - margin * 2,
        borderRadius: 20,
      };
    }
    case 'account':
    default: {
      const height = Math.min(620, Math.max(380, viewportHeight - topStart - 112));
      return {
        left: (viewportWidth - maxContentW) / 2,
        top: topStart + 24,
        width: maxContentW,
        height,
        borderRadius: 24,
      };
    }
  }
}

/**
 * Ghost skeleton block proportions rendered inside the morphing card while
 * expanding, so each site visually previews its own home screen shape.
 */
export const MORPH_SKELETON_VARIANTS = {
  account: ['hero-row', 'grid-2', 'grid-2'],
  admin: ['stat-row-4', 'grid-2', 'bar'],
  docs: ['list-header', 'list-rows'],
  mail: ['split-rail'],
};
