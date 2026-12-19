import React, { useCallback, useEffect, useRef, useState } from 'react';

export interface SegmentedOption<T extends string> {
  id: T;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}

interface AnimatedSegmentedSliderProps<T extends string> {
  options: SegmentedOption<T>[];
  value: T;
  onChange: (next: T) => void;
}

export function AnimatedSegmentedSlider<T extends string>({
  options,
  value,
  onChange,
}: AnimatedSegmentedSliderProps<T>) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const itemRefs = useRef<Record<string, HTMLButtonElement | null>>({});

  const [indicator, setIndicator] = useState<{ left: number; width: number }>({ left: 0, width: 0 });
  const [dragging, setDragging] = useState(false);
  const [dragLeft, setDragLeft] = useState<number | null>(null);
  const dragStartRef = useRef<{ pointerX: number; initialLeft: number; moved: boolean } | null>(null);

  const measureActive = useCallback(() => {
    const container = containerRef.current;
    const activeEl = itemRefs.current[value];
    if (!container || !activeEl) return;
    const cRect = container.getBoundingClientRect();
    const aRect = activeEl.getBoundingClientRect();
    setIndicator({ left: aRect.left - cRect.left, width: aRect.width });
  }, [value]);

  useEffect(() => {
    measureActive();
    window.addEventListener('resize', measureActive);
    return () => window.removeEventListener('resize', measureActive);
  }, [measureActive, options.length]);

  const findNearestOption = useCallback(
    (centerX: number): T => {
      const container = containerRef.current;
      if (!container) return value;
      const cRect = container.getBoundingClientRect();
      let bestId = value;
      let bestDist = Infinity;
      for (const opt of options) {
        const el = itemRefs.current[opt.id];
        if (!el) continue;
        const r = el.getBoundingClientRect();
        const dist = Math.abs(centerX - (r.left - cRect.left + r.width / 2));
        if (dist < bestDist) {
          bestDist = dist;
          bestId = opt.id;
        }
      }
      return bestId;
    },
    [options, value]
  );

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    dragStartRef.current = { pointerX: e.clientX, initialLeft: indicator.left, moved: false };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const start = dragStartRef.current;
    const container = containerRef.current;
    if (!start || !container) return;
    const deltaX = e.clientX - start.pointerX;
    if (!start.moved && Math.abs(deltaX) > 6) {
      start.moved = true;
      setDragging(true);
      if (!container.hasPointerCapture(e.pointerId)) {
        container.setPointerCapture(e.pointerId);
      }
    }
    if (!start.moved) return;
    const maxLeft = Math.max(0, container.clientWidth - indicator.width);
    setDragLeft(Math.max(0, Math.min(maxLeft, start.initialLeft + deltaX)));
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const start = dragStartRef.current;
    const container = containerRef.current;
    if (container && container.hasPointerCapture(e.pointerId)) {
      container.releasePointerCapture(e.pointerId);
    }
    if (start?.moved && dragLeft !== null) {
      const nearest = findNearestOption(dragLeft + indicator.width / 2);
      if (nearest !== value) onChange(nearest);
    }
    dragStartRef.current = null;
    setDragging(false);
    setDragLeft(null);
  };

  const activeLeft = dragLeft !== null ? dragLeft : indicator.left;

  return (
    <div
      ref={containerRef}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      className="relative flex items-center select-none touch-none"
    >
      {indicator.width > 0 && (
        <div
          aria-hidden="true"
          style={{
            transform: `translateX(${activeLeft}px)`,
            width: indicator.width,
          }}
          className={`pointer-events-none absolute top-0 bottom-0 left-0 rounded-full bg-[#89ff00] shadow-[0_0_20px_-4px_rgba(137,255,0,0.65)] ${
            dragging ? 'transition-none cursor-grabbing' : 'transition-all duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]'
          }`}
        />
      )}

      {options.map(({ id, label, icon: Icon }) => {
        const active = value === id;
        return (
          <button
            key={id}
            ref={(el) => {
              itemRefs.current[id] = el;
            }}
            type="button"
            onClick={() => {
              if (!dragging) onChange(id);
            }}
            className={`relative z-10 flex items-center gap-1.5 rounded-full px-3 sm:px-3.5 py-2 text-xs font-medium whitespace-nowrap transition-colors ${
              active
                ? 'text-[#06080b] font-semibold'
                : 'text-slate-300 hover:text-white'
            } ${dragging ? 'cursor-grabbing' : 'cursor-pointer'}`}
          >
            <Icon className="w-4 h-4 shrink-0" />
            <span className="hidden sm:inline">{label}</span>
          </button>
        );
      })}
    </div>
  );
}
