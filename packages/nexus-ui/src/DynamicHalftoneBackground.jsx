import { useEffect, useRef } from 'react';

function shouldSkipRipple() {
  try {
    const params = new URLSearchParams(window.location.search);
    if (params.get('from_auth') === '1') {
      return true;
    }
    if (sessionStorage.getItem('nexus_ripple_done') === '1') {
      return true;
    }
  } catch {
    // ignore
  }
  return false;
}

/**
 * Live HTML5 canvas halftone wave grid matching Zentra's bottom-to-top liquid
 * wavefront intro reveal, auto-adapting to light/dark themes and reduced motion.
 */
export function DynamicHalftoneBackground({ className = '', drawFromBottom = true }) {
  const canvasRef = useRef(null);
  const initialSkip = typeof window !== 'undefined' && shouldSkipRipple();
  const shouldReveal = Boolean(drawFromBottom) && !initialSkip;
  const revealPendingRef = useRef(shouldReveal);
  const revealStartRef = useRef(null);
  const revealProgressRef = useRef(shouldReveal ? 0 : 1);

  useEffect(() => {
    if (shouldReveal) {
      revealPendingRef.current = true;
      revealStartRef.current = null;
      revealProgressRef.current = 0;
      try {
        sessionStorage.setItem('nexus_ripple_done', '1');
      } catch {
        // ignore
      }
    } else {
      revealPendingRef.current = false;
      revealStartRef.current = null;
      revealProgressRef.current = 1;
    }
  }, [shouldReveal]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d', { alpha: true });
    if (!ctx) return;

    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduceMotion) {
      revealPendingRef.current = false;
      revealStartRef.current = null;
      revealProgressRef.current = 1;
    }
    let rafId = 0;
    let width = 0;
    let height = 0;
    let debounceTimer = null;

    const mouse = {
      x: -2000,
      y: -2000,
      targetX: -2000,
      targetY: -2000,
      active: false,
      moving: false,
      intensity: 0,
    };

    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };

    const onMove = (e) => {
      mouse.targetX = e.clientX;
      mouse.targetY = e.clientY;
      mouse.active = true;
      mouse.moving = true;
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        mouse.moving = false;
      }, 90);
    };

    const onLeave = () => {
      mouse.active = false;
      mouse.moving = false;
    };

    window.addEventListener('resize', resize);
    window.addEventListener('mousemove', onMove, { passive: true });
    document.addEventListener('mouseleave', onLeave);
    resize();

    const SPACING = 36;
    const startTime = performance.now();

    const drawFrame = (now) => {
      const isDark = document.documentElement.classList.contains('dark');
      ctx.clearRect(0, 0, width, height);

      if (mouse.active) {
        const lerp = mouse.moving ? 0.085 : 0.05;
        mouse.x += (mouse.targetX - mouse.x) * lerp;
        mouse.y += (mouse.targetY - mouse.y) * lerp;
        mouse.intensity += ((mouse.moving ? 1.0 : 0.65) - mouse.intensity) * 0.08;
      } else {
        mouse.x += (-2000 - mouse.x) * 0.04;
        mouse.y += (-2000 - mouse.y) * 0.04;
        mouse.intensity += (0 - mouse.intensity) * 0.06;
      }

      const elapsed = reduceMotion ? 0 : (now - startTime) * 0.001;

      // Zentra-style 1.45s cubic-ease-out bottom-to-top liquid wavefront reveal
      if (revealPendingRef.current) {
        revealPendingRef.current = false;
        revealStartRef.current = now;
      }
      if (revealStartRef.current !== null && revealProgressRef.current < 1) {
        const revealElapsed = (now - revealStartRef.current) * 0.001;
        const REVEAL_DURATION = 1.45;
        const rawProgress = Math.min(1, Math.max(0, revealElapsed / REVEAL_DURATION));
        revealProgressRef.current = 1 - Math.pow(1 - rawProgress, 3);
        if (rawProgress >= 1) {
          revealProgressRef.current = 1;
          revealStartRef.current = null;
        }
      }
      const revealProgress = revealProgressRef.current;
      const waveFrontY = height * (1.1 - revealProgress * 1.25);

      const cols = Math.ceil(width / SPACING) + 2;
      const rows = Math.ceil(height / SPACING) + 2;

      const node1X = width * (0.5 + 0.36 * Math.sin(elapsed * 0.5) * Math.cos(elapsed * 0.27));
      const node1Y = height * (0.5 + 0.34 * Math.cos(elapsed * 0.43) * Math.sin(elapsed * 0.31));
      const node2X = width * (0.5 + 0.33 * Math.cos(elapsed * 0.6 + 1.8));
      const node2Y = height * (0.5 + 0.34 * Math.sin(elapsed * 0.48 + 2.4));
      const NODE_RADIUS = 270;
      const MOUSE_RADIUS = 240;

      for (let r = 0; r < rows; r++) {
        const y = r * SPACING;
        const yProgress = Math.max(0, Math.min(1, y / Math.max(1, height)));
        const baseRadius = 1.4 + Math.pow(yProgress, 1.35) * 6.2;
        const baseAlpha = isDark
          ? 0.09 + yProgress * 0.14
          : 0.065 + yProgress * 0.11;

        for (let c = 0; c < cols; c++) {
          const x = c * SPACING;
          const wave1 = Math.sin(x * 0.009 + elapsed * 1.15) * Math.cos(y * 0.009 - elapsed * 0.95);
          const wave2 = Math.sin((x + y) * 0.007 - elapsed * 0.78) * Math.cos(x * 0.006 + elapsed * 0.65);
          const wave3 = Math.sin(x * 0.014 - y * 0.011 + elapsed * 1.4) * 0.45;

          let drawX = x + (wave1 * 0.65 + wave2 * 0.35 + wave3 * 0.2) * 6;
          let drawY = y + (wave2 * 0.65 - wave1 * 0.35 + wave3 * 0.2) * 6;
          let radius = baseRadius + (wave1 + wave2) * 1.15;
          let alpha = baseAlpha;
          let accentBoost = 0;

          // Organic wavefront reveal crest (bottom-to-top luminous wave)
          if (revealProgress < 1) {
            const waveY = waveFrontY + Math.sin(drawX * 0.007 + elapsed * 1.8) * 55 + Math.cos(drawX * 0.015) * 25;
            const distBelow = drawY - waveY;
            if (distBelow < -40) continue;
            if (distBelow < 200) {
              const t = Math.min(1, Math.max(0, (distBelow + 40) / 240));
              const ease = Math.sin(t * Math.PI * 0.5);
              const crestBloom = Math.sin(t * Math.PI) * 1.5;
              radius = radius * ease + crestBloom * 2.2;
              alpha = alpha * ease + crestBloom * (isDark ? 0.34 : 0.24);
              accentBoost = Math.max(accentBoost, crestBloom * 0.32);
              drawY += (1 - ease) * 26;
            }
          }

          const d1 = Math.hypot(drawX - node1X, drawY - node1Y);
          if (d1 < NODE_RADIUS) {
            const p = 1 - d1 / NODE_RADIUS;
            const s = p * p;
            radius += s * 3.4;
            alpha += s * (isDark ? 0.22 : 0.16);
            accentBoost = Math.max(accentBoost, s);
          }

          const d2 = Math.hypot(drawX - node2X, drawY - node2Y);
          if (d2 < NODE_RADIUS) {
            const p = 1 - d2 / NODE_RADIUS;
            const s = p * p;
            radius += s * 2.8;
            alpha += s * (isDark ? 0.18 : 0.13);
          }

          if (mouse.intensity > 0.01) {
            const dm = Math.hypot(drawX - mouse.x, drawY - mouse.y);
            if (dm < MOUSE_RADIUS) {
              const p = (1 - dm / MOUSE_RADIUS) * mouse.intensity;
              const s = p * p;
              const ang = Math.atan2(drawY - mouse.y, drawX - mouse.x);
              drawX += Math.cos(ang) * s * 10;
              drawY += Math.sin(ang) * s * 10;
              radius += s * 4.2;
              alpha += s * (isDark ? 0.3 : 0.22);
              accentBoost = Math.max(accentBoost, s);
            }
          }

          if (radius <= 0.3) continue;

          if (isDark) {
            if (accentBoost > 0.08) {
              const mix = Math.min(1, accentBoost * 1.1);
              const rr = Math.round(220 * (1 - mix) + 137 * mix);
              const gg = Math.round(228 * (1 - mix) + 255 * mix);
              const bb = Math.round(238 * (1 - mix) + 0 * mix);
              ctx.fillStyle = `rgba(${rr}, ${gg}, ${bb}, ${Math.min(0.6, alpha)})`;
            } else {
              ctx.fillStyle = `rgba(220, 228, 238, ${Math.min(0.42, alpha)})`;
            }
          } else {
            if (accentBoost > 0.12) {
              const mix = Math.min(1, accentBoost);
              const rr = Math.round(15 * (1 - mix) + 63 * mix);
              const gg = Math.round(23 * (1 - mix) + 125 * mix);
              const bb = Math.round(42 * (1 - mix) + 0 * mix);
              ctx.fillStyle = `rgba(${rr}, ${gg}, ${bb}, ${Math.min(0.4, alpha)})`;
            } else {
              ctx.fillStyle = `rgba(15, 23, 42, ${Math.min(0.28, alpha)})`;
            }
          }

          ctx.beginPath();
          ctx.arc(drawX, drawY, radius, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      if (!reduceMotion) {
        rafId = requestAnimationFrame(drawFrame);
      }
    };

    if (reduceMotion) {
      drawFrame(startTime);
      const observer = new MutationObserver(() => drawFrame(startTime));
      observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
      return () => {
        observer.disconnect();
        window.removeEventListener('resize', resize);
        window.removeEventListener('mousemove', onMove);
        document.removeEventListener('mouseleave', onLeave);
      };
    }

    rafId = requestAnimationFrame(drawFrame);
    return () => {
      cancelAnimationFrame(rafId);
      if (debounceTimer) clearTimeout(debounceTimer);
      window.removeEventListener('resize', resize);
      window.removeEventListener('mousemove', onMove);
      document.removeEventListener('mouseleave', onLeave);
    };
  }, []);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className={`pointer-events-none fixed inset-0 z-0 nexus-halftone-background ${className}`}
    />
  );
}
