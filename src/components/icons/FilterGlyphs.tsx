import type { ReactNode } from "react";
import { CpuGlyph, MemoryGlyph } from "./MetricGlyphs";

/**
 * Monochrome filter glyphs shared by every Mod+P filter menu.
 *
 * All glyphs share one 16px grid, a 1.5px round stroke and at most one soft
 * translucent fill, so the menus read as one family at 15px.
 */
export type FilterGlyphName =
  | "all"
  | "folder"
  | "code"
  | "text"
  | "document"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "file"
  | "link"
  | "email"
  | "color"
  | "note"
  | "pin"
  | "calendar"
  | "windowHalf"
  | "windowQuarter"
  | "windowThird"
  | "windowGeneral"
  | "windowScreen"
  | "globe"
  | "package"
  | "duplicate"
  | "appWindow"
  | "monitor"
  | "tray"
  | "tag"
  | "tagOff"
  | "keyboard"
  | "warning"
  | "clock"
  | "sliders"
  | "checklist"
  | "chat"
  | "cpu"
  | "memory"
  | "smile"
  | "people"
  | "animals"
  | "food"
  | "travel"
  | "activities"
  | "objects"
  | "symbols"
  | "flags"
  | "arrows"
  | "terminal"
  | "sigma"
  | "punctuation"
  | "hexagon"
  | "greek"
  | "font"
  | "diskImage"
  | "executable";

export const FILTER_GLYPH_NAMES: readonly FilterGlyphName[] = [
  "all",
  "folder",
  "code",
  "text",
  "document",
  "image",
  "video",
  "audio",
  "archive",
  "file",
  "link",
  "email",
  "color",
  "note",
  "pin",
  "calendar",
  "windowHalf",
  "windowQuarter",
  "windowThird",
  "windowGeneral",
  "windowScreen",
  "globe",
  "package",
  "duplicate",
  "appWindow",
  "monitor",
  "tray",
  "tag",
  "tagOff",
  "keyboard",
  "warning",
  "clock",
  "sliders",
  "checklist",
  "chat",
  "cpu",
  "memory",
  "smile",
  "people",
  "animals",
  "food",
  "travel",
  "activities",
  "objects",
  "symbols",
  "flags",
  "arrows",
  "terminal",
  "sigma",
  "punctuation",
  "hexagon",
  "greek",
  "font",
  "diskImage",
  "executable",
];

const soft = { fill: "currentColor", fillOpacity: 0.16 } as const;
const solid = { fill: "currentColor", stroke: "none" } as const;

const pages: Record<string, ReactNode> = {
  page: (
    <>
      <path
        d="M4 2.2h4.8l4 4v7c0 .9-.72 1.6-1.6 1.6H4c-.88 0-1.6-.7-1.6-1.6V3.8c0-.88.72-1.6 1.6-1.6Z"
        {...soft}
      />
      <path d="M8.8 2.2v3c0 .72.58 1.3 1.3 1.3h3" />
    </>
  ),
};

const glyphs: Record<Exclude<FilterGlyphName, "cpu" | "memory">, ReactNode> = {
  all: (
    <>
      <rect x="2.4" y="2.4" width="4.9" height="4.9" rx="1.5" {...solid} />
      <rect x="8.7" y="2.4" width="4.9" height="4.9" rx="1.5" {...solid} />
      <rect x="2.4" y="8.7" width="4.9" height="4.9" rx="1.5" {...solid} />
      <rect x="8.7" y="8.7" width="4.9" height="4.9" rx="1.5" {...solid} />
    </>
  ),
  folder: (
    <path
      d="M1.9 5.1A2.1 2.1 0 0 1 4 3h2.25c.55 0 1.08.22 1.47.61l.85.85h3.43A2.1 2.1 0 0 1 14.1 6.56v4.34A2.1 2.1 0 0 1 12 13H4a2.1 2.1 0 0 1-2.1-2.1V5.1Z"
      {...soft}
    />
  ),
  code: (
    <path d="M5 4.3 1.5 8 5 11.7M11 4.3 14.5 8 11 11.7M9.4 2.75 6.6 13.25" />
  ),
  text: <path d="M2.8 3h10.4M8 3v10M5.4 13h5.2" />,
  document: (
    <>
      <path
        d="M4.4 1.5H9l4.15 4.15v7a1.8 1.8 0 0 1-1.8 1.8H4.4a1.8 1.8 0 0 1-1.8-1.8V3.3a1.8 1.8 0 0 1 1.8-1.8Z"
        {...soft}
      />
      <path d="M8.8 1.9v2.6q0 1.4 1.4 1.4h2.5M5.45 8.35h4.8m-4.8 2.7h3.1" />
    </>
  ),
  image: (
    <>
      <rect x="1.45" y="2.15" width="13.1" height="11.7" rx="2.65" {...soft} />
      <circle cx="10.7" cy="5.75" r="1.35" {...solid} />
      <path d="M2 11.9 5.6 8q.7-.75 1.45 0L12 13.4" />
    </>
  ),
  video: (
    <>
      <rect x="1.25" y="2.65" width="13.5" height="10.7" rx="2.65" {...soft} />
      <path d="M6.35 5.8Q6.35 5.06 7 5.43L10.85 7.6Q11.5 8 10.85 8.4L7 10.57Q6.35 10.94 6.35 10.2Z" {...solid} />
    </>
  ),
  audio: (
    <>
      <path d="M6 11.6V4l7-1.6v7.8" />
      <path d="M6 4l7-1.6v2.45L6 6.45Z" {...solid} />
      <ellipse cx="4.28" cy="11.8" rx="2.5" ry="2.05" {...solid} />
      <ellipse cx="11.28" cy="10.4" rx="2.5" ry="2.05" {...solid} />
    </>
  ),
  archive: (
    <>
      <rect x="1.35" y="2.3" width="13.3" height="3.6" rx="1.15" {...soft} />
      <path d="M2.55 6v5.8q0 1.9 1.9 1.9h7.1q1.9 0 1.9-1.9V6" {...soft} />
      <path d="M6.4 8.95h3.2" />
    </>
  ),
  file: pages.page as ReactNode,
  link: (
    <path d="m6.5 5.5 2.45-2.45a2.83 2.83 0 0 1 4 4L10.5 9.5M9.5 10.5l-2.45 2.45a2.83 2.83 0 0 1-4-4L5.5 6.5M6 10l4-4" />
  ),
  email: (
    <>
      <rect x="2" y="3.4" width="12" height="9.2" rx="2.2" {...soft} />
      <path d="m2.6 5.2 4.5 3.4c.53.4 1.27.4 1.8 0l4.5-3.4" strokeWidth="1.45" />
    </>
  ),
  color: (
    <>
      <path
        d="M8 2.1c2.25 2.9 3.75 4.95 3.75 6.85a3.75 3.75 0 0 1-7.5 0C4.25 7.05 5.75 5 8 2.1Z"
        {...soft}
      />
      <path d="M6.3 9.1a1.75 1.75 0 0 0 1.4 1.7" strokeWidth="1.3" />
    </>
  ),
  note: (
    <>
      <path
        d="M3.8 2.4h8.4c.77 0 1.4.63 1.4 1.4v6.1c0 .37-.15.73-.41.99l-2.7 2.7c-.26.26-.62.41-.99.41H3.8c-.77 0-1.4-.63-1.4-1.4V3.8c0-.77.63-1.4 1.4-1.4Z"
        {...soft}
      />
      <path d="M10.5 13.6v-2.1c0-.77.63-1.4 1.4-1.4h2.1" strokeWidth="1.4" />
      <path d="M4.8 6.2h6.4M4.8 8.8h4.2" strokeWidth="1.4" />
    </>
  ),
  pin: (
    <>
      <path d="M5.7 2h4.6v3.4L12.4 9H3.6l2.1-3.6Z" {...soft} />
      <path d="M4.6 2h6.8M8 9v5" />
    </>
  ),
  calendar: (
    <>
      <rect x="2" y="3.4" width="12" height="10.4" rx="2.4" {...soft} />
      <path d="M2 6.7h12" strokeWidth="1.4" />
      <path d="M5.4 2v2.6M10.6 2v2.6" />
      <circle cx="8" cy="10.4" r="1.3" {...solid} />
    </>
  ),
  windowHalf: (
    <>
      <rect x="1.4" y="2.6" width="13.2" height="10.8" rx="2.1" {...soft} />
      <path d="M8 2.6v10.8" />
    </>
  ),
  windowQuarter: (
    <>
      <rect x="1.4" y="2.6" width="13.2" height="10.8" rx="2.1" {...soft} />
      <path d="M8 2.6v10.8M1.4 8h13.2" />
    </>
  ),
  windowThird: (
    <>
      <rect x="1.4" y="2.6" width="13.2" height="10.8" rx="2.1" {...soft} />
      <path d="M5.8 2.6v10.8M10.2 2.6v10.8" />
    </>
  ),
  windowGeneral: (
    <>
      <rect x="1.9" y="2.9" width="12.2" height="10.2" rx="2.3" />
      <rect x="4.4" y="4.9" width="7.2" height="6.2" rx="1.6" fill="currentColor" fillOpacity=".32" />
    </>
  ),
  windowScreen: (
    <>
      <rect x="1.7" y="2.3" width="7.8" height="6.2" rx="1.8" {...soft} />
      <rect x="6.5" y="7.5" width="7.8" height="6.2" rx="1.8" {...solid} />
    </>
  ),
  globe: (
    <>
      <circle cx="8" cy="8" r="5.9" fill="currentColor" fillOpacity=".12" />
      <path d="M2.3 8h11.4" strokeWidth="1.3" />
      <path
        d="M8 2.1c1.75 1.6 2.66 3.57 2.66 5.9S9.75 12.3 8 13.9C6.25 12.3 5.34 10.33 5.34 8S6.25 3.7 8 2.1Z"
        strokeWidth="1.3"
      />
    </>
  ),
  package: (
    <>
      <path d="M8 1.9 13.7 5v6L8 14.1 2.3 11V5L8 1.9Z" {...soft} />
      <path d="M2.5 5.1 8 8.2l5.5-3.1M8 8.2v5.8" strokeWidth="1.4" />
    </>
  ),
  duplicate: (
    <>
      <rect x="2.2" y="2.2" width="8" height="8" rx="2.1" fill="currentColor" fillOpacity=".1" />
      <rect x="5.8" y="5.8" width="8" height="8" rx="2.1" fill="currentColor" fillOpacity=".32" />
    </>
  ),
  appWindow: (
    <>
      <rect x="1.9" y="2.7" width="12.2" height="10.6" rx="2.4" {...soft} />
      <path d="M1.9 5.8h12.2" strokeWidth="1.4" />
      <circle cx="4.4" cy="4.3" r=".8" {...solid} />
    </>
  ),
  monitor: (
    <>
      <rect x="1.8" y="2.4" width="12.4" height="8.6" rx="2.3" {...soft} />
      <path d="M8 11v2.5M5.4 13.5h5.2" />
    </>
  ),
  tray: (
    <>
      <path
        d="M2.1 9.4 3.4 4.1a1.7 1.7 0 0 1 1.65-1.3h5.9a1.7 1.7 0 0 1 1.65 1.3l1.3 5.3v2.4c0 .9-.7 1.6-1.6 1.6H3.7c-.9 0-1.6-.7-1.6-1.6V9.4Z"
        {...soft}
      />
      <path d="M2.3 9.4h3.2c.32 1.02.98 1.7 2.5 1.7s2.18-.68 2.5-1.7h3.2" strokeWidth="1.4" />
    </>
  ),
  tag: (
    <>
      <path
        d="M2.4 8.7V3.6c0-.66.54-1.2 1.2-1.2h5.1c.32 0 .62.13.85.35l4.3 4.3c.47.47.47 1.23 0 1.7l-4.9 4.9c-.47.47-1.23.47-1.7 0L2.75 9.55a1.2 1.2 0 0 1-.35-.85Z"
        {...soft}
      />
      <circle cx="5.5" cy="5.5" r="1" {...solid} />
    </>
  ),
  tagOff: (
    <>
      <path
        d="M2.4 8.7V3.6c0-.66.54-1.2 1.2-1.2h5.1c.32 0 .62.13.85.35l4.3 4.3c.47.47.47 1.23 0 1.7l-4.9 4.9c-.47.47-1.23.47-1.7 0L2.75 9.55a1.2 1.2 0 0 1-.35-.85Z"
        {...soft}
      />
      <circle cx="5.5" cy="5.5" r="1" {...solid} />
      <path d="M2.6 13.4 13.4 2.6" strokeWidth="1.7" />
    </>
  ),
  keyboard: (
    <>
      <rect x="1.25" y="3.3" width="13.5" height="9.4" rx="2.3" {...soft} />
      <circle cx="4.5" cy="6.4" r=".9" {...solid} />
      <circle cx="8" cy="6.4" r=".9" {...solid} />
      <circle cx="11.5" cy="6.4" r=".9" {...solid} />
      <path d="M5 9.7h6" />
    </>
  ),
  warning: (
    <>
      <path
        d="M8 2.2c.6 0 1.16.32 1.46.84l5.1 8.88c.62 1.08-.16 2.43-1.41 2.43H2.85c-1.25 0-2.03-1.35-1.41-2.43l5.1-8.88c.3-.52.86-.84 1.46-.84Z"
        {...soft}
      />
      <path d="M8 6.3v3.1" strokeWidth="1.6" />
      <circle cx="8" cy="11.6" r=".85" {...solid} />
    </>
  ),
  clock: (
    <>
      <circle cx="8" cy="8" r="5.9" fill="currentColor" fillOpacity=".1" />
      <path d="M8 4.5V8l2.4 1.5" />
    </>
  ),
  sliders: (
    <>
      <path d="M2.4 4.4h11.2M2.4 8h11.2M2.4 11.6h11.2" strokeWidth="1.4" />
      <circle cx="5.2" cy="4.4" r="1.45" {...solid} />
      <circle cx="10.4" cy="8" r="1.45" {...solid} />
      <circle cx="6.6" cy="11.6" r="1.45" {...solid} />
    </>
  ),
  checklist: (
    <>
      <path d="M2.2 4.3 3.4 5.5l2.4-2.6M8 4.5h5.8" strokeWidth="1.5" />
      <path d="M2.2 9.6 3.4 10.8l2.4-2.6M8 9.8h5.8" strokeWidth="1.5" />
      <path d="M8 13.2h3.6" strokeWidth="1.5" />
    </>
  ),
  chat: (
    <>
      <path
        d="M3.6 2.9h8.8a2.4 2.4 0 0 1 2.4 2.4v4.2a2.4 2.4 0 0 1-2.4 2.4H7.5l-3.2 2.3c-.5.36-1.2 0-1.2-.62v-1.86A2.4 2.4 0 0 1 1.2 9.5V5.3a2.4 2.4 0 0 1 2.4-2.4Z"
        {...soft}
      />
      <circle cx="5.3" cy="7.4" r=".8" {...solid} />
      <circle cx="8" cy="7.4" r=".8" {...solid} />
      <circle cx="10.7" cy="7.4" r=".8" {...solid} />
    </>
  ),
  smile: (
    <>
      <circle cx="8" cy="8" r="5.9" fill="currentColor" fillOpacity=".12" />
      <path d="M5.4 9.3c.55.85 1.45 1.4 2.6 1.4s2.05-.55 2.6-1.4" strokeWidth="1.4" />
      <circle cx="5.9" cy="6.4" r=".8" {...solid} />
      <circle cx="10.1" cy="6.4" r=".8" {...solid} />
    </>
  ),
  people: (
    <>
      <circle cx="8" cy="4.4" r="2.8" {...soft} />
      <path d="M2 14c.35-2.9 2.8-4.6 6-4.6s5.65 1.7 6 4.6" {...soft} />
    </>
  ),
  animals: (
    <>
      <path d="M8 7.15c2.1 0 4.2 2.4 4.2 4.45 0 2.8-2.9 2-4.2 1.7-1.3.3-4.2 1.1-4.2-1.7 0-2.05 2.1-4.45 4.2-4.45Z" {...solid} />
      <circle cx="3" cy="6.7" r="1.5" {...solid} />
      <circle cx="6.1" cy="3.65" r="1.65" {...solid} />
      <circle cx="9.9" cy="3.65" r="1.65" {...solid} />
      <circle cx="13" cy="6.7" r="1.5" {...solid} />
    </>
  ),
  food: (
    <>
      <path d="M2.2 2v3.35a2.45 2.45 0 0 0 4.9 0V2M4.65 2v5.8M4.65 7.8V14" />
      <path d="M12.7 2C10.9 3.6 10 5.55 10 8.5h2.7V2Z" {...soft} />
      <path d="M12.7 8.5V14" />
    </>
  ),
  travel: (
    <>
      <path d="M14.1 2.4 2.2 6.9l3.6 1.9 1.4 3.9 1.9-2.7 3.4 2.2 1.6-9.8Z" {...soft} />
      <path d="M5.8 8.8 14.1 2.4" strokeWidth="1.4" />
    </>
  ),
  activities: (
    <>
      <path
        d="M5.2 4.3h5.6c1 0 1.88.67 2.12 1.64l1.1 4.56c.24 1-.5 1.95-1.53 1.95-.58 0-1.12-.29-1.44-.77L10.3 10.6H5.7l-.75 1.08c-.32.48-.86.77-1.44.77-1.03 0-1.77-.95-1.53-1.95l1.1-4.56A2.2 2.2 0 0 1 5.2 4.3Z"
        {...soft}
      />
      <path d="M5.1 6.8v2.2M4 7.9h2.2" strokeWidth="1.3" />
      <circle cx="10.75" cy="7.9" r=".9" {...solid} />
    </>
  ),
  objects: (
    <>
      <path d="M8 1.5a4.6 4.6 0 0 0-3 8.1q.9.75.9 1.8h4.2q0-1.05.9-1.8A4.6 4.6 0 0 0 8 1.5Z" {...soft} />
      <path d="M6.45 14h3.1" />
    </>
  ),
  symbols: (
    <>
      <path d="M5.4 2.2 8.6 7.4H2.2L5.4 2.2Z" {...soft} />
      <circle cx="10.8" cy="10.7" r="2.5" {...soft} />
      <rect x="2.2" y="8.7" width="4.6" height="4.6" rx="1" {...soft} />
    </>
  ),
  flags: (
    <>
      <path d="M3.4 2.4v11.2" />
      <path d="M3.4 3.3h8.4l-1.6 2.4 1.6 2.4H3.4V3.3Z" fill="currentColor" fillOpacity=".2" />
    </>
  ),
  arrows: (
    <>
      <path d="M2.4 5.4h11M10.8 2.8l2.6 2.6-2.6 2.6" strokeWidth="1.4" />
      <path d="M13.6 10.6h-11M5.2 8l-2.6 2.6 2.6 2.6" strokeWidth="1.4" />
    </>
  ),
  terminal: (
    <>
      <rect x="1.9" y="2.8" width="12.2" height="10.4" rx="2.4" {...soft} />
      <path d="m4.6 6 2.2 2-2.2 2M8.6 10h3" strokeWidth="1.5" />
    </>
  ),
  sigma: <path d="M12.4 3.2H4l4.1 4.8L4 12.8h8.4" />,
  punctuation: (
    <>
      <path d="M5.4 3.4v5.4" strokeWidth="1.6" />
      <circle cx="5.4" cy="11.8" r=".9" {...solid} />
      <path d="M8.8 4.1c.2-1 1-1.6 2-1.6 1.2 0 2.1.8 2.1 1.9 0 1.5-1.6 1.7-2.1 2.9v.7" strokeWidth="1.4" />
      <circle cx="10.8" cy="11.8" r=".9" {...solid} />
    </>
  ),
  hexagon: (
    <path
      d="M8 2.2 13 5.1v5.8L8 13.8 3 10.9V5.1L8 2.2Z"
      fill="currentColor"
      fillOpacity=".16"
    />
  ),
  greek: (
    <path d="M3.3 4.7h9.4M6.2 4.7v6.9M10.3 4.7c-.2 2.7-.2 4.7.1 6.2.1.5.5.7.9.5" />
  ),
  font: (
    <>
      <path d="M3.3 12.4 6.6 3.6h2.8l3.3 8.8" />
      <path d="M4.7 9.3h5.6" />
      <path d="M6.1 12.4h3.8" strokeWidth="1.4" />
    </>
  ),
  diskImage: (
    <>
      <circle cx="8" cy="8" r="5.7" {...soft} />
      <circle cx="8" cy="8" r="2.4" />
      <circle cx="8" cy="8" r=".8" {...solid} />
    </>
  ),
  executable: (
    <>
      <rect x="1.9" y="2.8" width="12.2" height="10.4" rx="2.4" {...soft} />
      <path d="m4.9 6.1 2.3 1.9-2.3 1.9" strokeWidth="1.45" />
      <path d="M8.4 10h2.8" strokeWidth="1.45" />
    </>
  ),
};

export function FilterGlyph({
  name,
  size = 15,
  className,
}: {
  name: FilterGlyphName;
  size?: number;
  className?: string;
}) {
  if (name === "cpu") return <CpuGlyph size={size} className={className} />;
  if (name === "memory") return <MemoryGlyph size={size} className={className} />;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={`block shrink-0 ${className ?? ""}`}
    >
      {glyphs[name]}
    </svg>
  );
}
