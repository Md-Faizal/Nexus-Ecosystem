declare module '@nexus/ui/AnimatedSegmentedSlider.jsx' {
  import type { ComponentType } from 'react';
  export interface SegmentedOption<T extends string = string> {
    id: T;
    label: string;
    icon: ComponentType<{ className?: string }>;
  }
  export function AnimatedSegmentedSlider<T extends string>(props: {
    options: SegmentedOption<T>[];
    value: T;
    onChange: (next: T) => void;
  }): JSX.Element;
}

declare module '@nexus/ui/DynamicHalftoneBackground.jsx' {
  export function DynamicHalftoneBackground(props: {
    className?: string;
  }): JSX.Element;
}

declare module '@nexus/ui/tokens.css';
declare module '@nexus/ui/nexus-auth.css';
