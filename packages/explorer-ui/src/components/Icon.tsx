import type { Group } from "../model";

const PATHS = {
  start: "M4 11l8-7 8 7M6 9.5V20h12V9.5M10 20v-6h4v6",
  map: "M3 6.5 8 4l8 3 5-2.5v13L16 20l-8-3-5 2.5zM8 4v13M16 7v13",
  ring: "M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0M6 6.4C11 10 13 10 18 6.4M4 14.5c5-2 8 0 9.5 5.5",
  web: "M12 12 5.5 6M12 12l7-4.5M12 12l-5 6.5M12 12l5.5 5.5M10 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0M4 6a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M17.5 7.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M5.5 18.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M16 17.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0",
  tree: "M12 21V9M12 16c-3.5 0-5.5-2-5.5-5M12 13c3 0 5-1.5 5-4.5M4.5 9a2 2 0 1 0 4 0 2 2 0 1 0-4 0M15 6.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M10 6.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M8 21h8",
  turn: "M4 12c0-2.5 3.600-4.5 8-4.5s8 2 8 4.5-3.600 4.5-8 4.5M12 16.5l3-3M12 16.5l3 3",
  links: "M7 12h3.5M13.5 7.5 11 11M13.5 16.5 11 13M4.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13 6a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0M13 18a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0",
  flow: "M3 6h8a3 3 0 0 1 0 6H9a3 3 0 0 0 0 6h11M17 15l3 3-3 3",
  impact: "M12 12h.01M8.5 12a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0",
  data: "M4.5 6c0-1.7 3.4-3 7.5-3s7.5 1.3 7.5 3-3.4 3-7.5 3-7.5-1.3-7.5-3M4.5 6v12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3V6M4.5 12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3",
  product: "M12 3l7.8 4.5v9L12 21l-7.8-4.5v-9zM8.5 12l2.5 2.5 4.5-5",
  health: "M3 12h4l2.5-6 4 12L16 12h5",
  changes: "M7 4v16M4 7l3-3 3 3M17 20V4M14 17l3 3 3-3",
  search: "M4 10.5a6.5 6.5 0 1 0 13 0 6.5 6.5 0 1 0-13 0M15.5 15.5 21 21",
  sun: "M8 12a4 4 0 1 0 8 0 4 4 0 1 0-8 0M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4",
  moon: "M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z",
  close: "M6 6l12 12M18 6 6 18",
  plus: "M12 5v14M5 12h14",
  minus: "M5 12h14",
  fit: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  copy: "M9 9h11v11H9zM15 9V4H4v11h5",
  play: "M7 4.5v15l12-7.5z",
  pause: "M8 5v14M16 5v14",
  prev: "M18 6l-8 6 8 6zM6 6v12",
  next: "M6 6l8 6-8 6zM18 6v12",
  chevron: "M8 10l4 4 4-4",
  check: "M5 12.5l4.5 4.5L19 7.5",
  refresh: "M20 11a8 8 0 0 0-14.3-4L3 9.5M3 4v5.5h5.5M4 13a8 8 0 0 0 14.3 4l2.7-2.5M21 20v-5.5h-5.5",
  list: "M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01",
  help: "M9 9a3 3 0 1 1 4.2 2.8c-.8.4-1.2 1-1.2 2.2M12 17.5h.01M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0",
  external: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
  warn: "M12 4l9 16H3zM12 10v4.5M12 17.2h.01",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

/** The same silhouettes the map draws, for lists and legends. */
export function Mark({ group, size = 11 }: { group: Group; size?: number }) {
  const shape = {
    code: <circle cx="8" cy="8" r="6" />,
    interface: <rect x="2.3" y="2.3" width="11.4" height="11.4" rx="2.7" />,
    data: <rect x="1.2" y="3.2" width="13.6" height="9.6" />,
    contract: <path d="M8 .6 15.4 8 8 15.4.6 8z" />,
    product: <path d="M15 8l-3.5 6h-7L1 8l3.5-6h7z" />,
    test: <path d="M8 1.2 14.8 13.4H1.2z" />,
  }[group];
  return (
    <svg className={`mark g-${group}`} width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      {shape}
    </svg>
  );
}
