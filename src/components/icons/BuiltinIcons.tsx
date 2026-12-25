import type { ReactNode } from "react";

/**
 * The artwork of the built-in commands.
 *
 * Every command is drawn like an application icon: a rounded tile with a
 * colour of its own and a shape that says what the command does. A generic
 * glyph in a gradient square reads as a placeholder, while a drawn icon reads
 * as a product.
 */

export type BuiltinIconName =
  | "clipboard"
  | "snippets"
  | "files"
  | "layout"
  | "bookmarks"
  | "import"
  | "store"
  | "settings"
  | "notes"
  | "daily-note"
  | "search-notes"
  | "packages"
  | "emoji"
  | "monitor"
  | "processes"
  | "uninstall"
  | "calculator"
  | "generic";

interface BuiltinIconProps {
  name: BuiltinIconName;
  size?: number;
  className?: string;
}

/** The colour of the tile of every command. */
const PALETTE: Record<BuiltinIconName, [string, string]> = {
  clipboard: ["#ffb340", "#f97316"],
  snippets: ["#fb7185", "#e11d48"],
  files: ["#60a5fa", "#2563eb"],
  layout: ["#818cf8", "#4f46e5"],
  bookmarks: ["#38bdf8", "#0284c7"],
  import: ["#34d399", "#059669"],
  store: ["#c084fc", "#9333ea"],
  settings: ["#94a3b8", "#475569"],
  notes: ["#fbbf24", "#d97706"],
  "daily-note": ["#a78bfa", "#7c3aed"],
  "search-notes": ["#f0abfc", "#c026d3"],
  packages: ["#2dd4bf", "#0d9488"],
  emoji: ["#fde047", "#ca8a04"],
  monitor: ["#22d3ee", "#0891b2"],
  processes: ["#f87171", "#dc2626"],
  uninstall: ["#d4d4d8", "#71717a"],
  calculator: ["#4ade80", "#16a34a"],
  generic: ["#a5b4fc", "#6366f1"],
};

/** The white shape that sits on the tile. */
const ARTWORK: Record<BuiltinIconName, ReactNode> = {
  clipboard: (
    <>
      <rect x="9" y="7.5" width="14" height="18" rx="3" fill="#fff" opacity="0.95" />
      <rect x="12.5" y="5" width="7" height="4.5" rx="2" fill="#fff" opacity="0.72" />
      <rect x="12" y="12" width="8" height="1.8" rx="0.9" fill="#f97316" opacity="0.65" />
      <rect x="12" y="16" width="8" height="1.8" rx="0.9" fill="#f97316" opacity="0.45" />
      <rect x="12" y="20" width="5" height="1.8" rx="0.9" fill="#f97316" opacity="0.45" />
    </>
  ),
  snippets: (
    <>
      <path
        d="M9 7h9.5L24 12.5V25a1.6 1.6 0 0 1-1.6 1.6H9A1.6 1.6 0 0 1 7.4 25V8.6A1.6 1.6 0 0 1 9 7Z"
        fill="#fff"
        opacity="0.95"
      />
      <path d="M18.5 7 24 12.5h-4.3a1.2 1.2 0 0 1-1.2-1.2Z" fill="#e11d48" opacity="0.55" />
      <path d="M10.5 16h9M10.5 20h6" stroke="#e11d48" strokeWidth="1.7" strokeLinecap="round" opacity="0.6" />
    </>
  ),
  files: (
    <>
      <path
        d="M7.5 11.5A2.5 2.5 0 0 1 10 9h4l2.2 2.6h6.3A2.5 2.5 0 0 1 25 14.1v9.4A2.5 2.5 0 0 1 22.5 26h-12A2.5 2.5 0 0 1 8 23.5Z"
        fill="#fff"
        opacity="0.95"
      />
      <circle cx="19.5" cy="19.5" r="6" fill="#fff" opacity="0.95" />
      <circle cx="19.5" cy="19.5" r="3.9" fill="none" stroke="#2563eb" strokeWidth="2" />
      <path d="m22.5 22.5 3 3" stroke="#2563eb" strokeWidth="2.2" strokeLinecap="round" />
    </>
  ),
  layout: (
    <>
      <rect x="7" y="8" width="18" height="16" rx="3" fill="#fff" opacity="0.95" />
      <rect x="9.4" y="10.4" width="6.4" height="11.2" rx="1.6" fill="#4f46e5" opacity="0.8" />
      <rect x="17.6" y="10.4" width="5" height="5" rx="1.4" fill="#4f46e5" opacity="0.55" />
      <rect x="17.6" y="16.8" width="5" height="4.8" rx="1.4" fill="#4f46e5" opacity="0.55" />
    </>
  ),
  bookmarks: (
    <>
      <path
        d="M9 7.6A1.6 1.6 0 0 1 10.6 6h10.8A1.6 1.6 0 0 1 23 7.6v18.2a1 1 0 0 1-1.6.8L16 21.9l-5.4 4.7a1 1 0 0 1-1.6-.8Z"
        fill="#fff"
        opacity="0.95"
      />
      <path d="M12 12h8" stroke="#0284c7" strokeWidth="1.8" strokeLinecap="round" opacity="0.6" />
    </>
  ),
  import: (
    <>
      <path
        d="M16 5.5v11m0 0 4-4m-4 4-4-4"
        stroke="#fff"
        strokeWidth="2.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity="0.95"
      />
      <path
        d="M8 18v4.5A2.5 2.5 0 0 0 10.5 25h11a2.5 2.5 0 0 0 2.5-2.5V18"
        fill="none"
        stroke="#fff"
        strokeWidth="2.4"
        strokeLinecap="round"
        opacity="0.9"
      />
    </>
  ),
  store: (
    <>
      <path d="M6.5 13h19l-1.7 11.2A2 2 0 0 1 21.8 26H10.2a2 2 0 0 1-2-1.8Z" fill="#fff" opacity="0.95" />
      <path
        d="M11.4 13V9.8a4.6 4.6 0 0 1 9.2 0V13"
        fill="none"
        stroke="#fff"
        strokeWidth="2.3"
        strokeLinecap="round"
        opacity="0.85"
      />
    </>
  ),
  settings: (
    <>
      <g fill="#fff" opacity="0.95">
        <rect x="14.4" y="5.4" width="3.2" height="6" rx="1.2" />
        <rect x="14.4" y="20.6" width="3.2" height="6" rx="1.2" />
        <rect x="5.4" y="14.4" width="6" height="3.2" rx="1.2" />
        <rect x="20.6" y="14.4" width="6" height="3.2" rx="1.2" />
        <rect x="14.4" y="5.4" width="3.2" height="6" rx="1.2" transform="rotate(45 16 16)" />
        <rect x="14.4" y="20.6" width="3.2" height="6" rx="1.2" transform="rotate(45 16 16)" />
        <rect x="5.4" y="14.4" width="6" height="3.2" rx="1.2" transform="rotate(45 16 16)" />
        <rect x="20.6" y="14.4" width="6" height="3.2" rx="1.2" transform="rotate(45 16 16)" />
        <circle cx="16" cy="16" r="8.2" />
      </g>
      <circle cx="16" cy="16" r="3.4" fill="#475569" opacity="0.85" />
    </>
  ),
  notes: (
    <>
      <rect x="8" y="6.5" width="16" height="19" rx="3" fill="#fff" opacity="0.95" />
      <path d="M12 12h8M12 16h8M12 20h5" stroke="#d97706" strokeWidth="1.8" strokeLinecap="round" opacity="0.6" />
    </>
  ),
  "daily-note": (
    <>
      <rect x="7" y="8" width="18" height="17" rx="3" fill="#fff" opacity="0.95" />
      <path d="M7 13h18" stroke="#7c3aed" strokeWidth="2" opacity="0.55" />
      <path d="M12.5 5.5v5M19.5 5.5v5" stroke="#fff" strokeWidth="2.4" strokeLinecap="round" opacity="0.9" />
      <path d="M16 16.5v5M13.5 19h5" stroke="#7c3aed" strokeWidth="2.2" strokeLinecap="round" />
    </>
  ),
  "search-notes": (
    <>
      <rect x="6.5" y="8" width="14" height="17" rx="3" fill="#fff" opacity="0.95" />
      <circle cx="20.5" cy="19.5" r="4.6" fill="none" stroke="#fff" strokeWidth="2.4" />
      <path d="m24 23 2.7 2.7" stroke="#fff" strokeWidth="2.4" strokeLinecap="round" />
      <path d="M10 13h7M10 17h5" stroke="#c026d3" strokeWidth="1.8" strokeLinecap="round" opacity="0.55" />
    </>
  ),
  packages: (
    <>
      <path d="M16 6.5 26 11.5v9L16 25.5 6 20.5v-9Z" fill="#fff" opacity="0.95" />
      <path d="m6 11.5 10 5 10-5M16 16.5v9" fill="none" stroke="#0d9488" strokeWidth="1.8" opacity="0.55" />
    </>
  ),
  emoji: (
    <>
      <circle cx="16" cy="16" r="9.5" fill="#fff" opacity="0.95" />
      <circle cx="13" cy="13.5" r="1.5" fill="#ca8a04" />
      <circle cx="19" cy="13.5" r="1.5" fill="#ca8a04" />
      <path
        d="M12 18.5a5 5 0 0 0 8 0"
        fill="none"
        stroke="#ca8a04"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </>
  ),
  monitor: (
    <>
      <rect x="6" y="8" width="20" height="13" rx="2.6" fill="#fff" opacity="0.95" />
      <path d="M13 24h6M16 21v3" stroke="#fff" strokeWidth="2.4" strokeLinecap="round" opacity="0.9" />
      <path d="m11.5 15 2.4 2.4 5.2-5.2" fill="none" stroke="#0891b2" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  processes: (
    <>
      <rect x="6.5" y="9" width="19" height="14" rx="3" fill="#fff" opacity="0.95" />
      <path d="m13 13 3 3-3 3M18.5 19.5h3" fill="none" stroke="#dc2626" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </>
  ),
  uninstall: (
    <>
      <path d="M9 10h14l-1.3 14.2A2 2 0 0 1 19.7 26h-7.4a2 2 0 0 1-2-1.8Z" fill="#fff" opacity="0.95" />
      <path d="M7.5 10h17M13.5 6.5h5" stroke="#fff" strokeWidth="2.3" strokeLinecap="round" opacity="0.9" />
      <path d="M13 14v7M19 14v7" stroke="#71717a" strokeWidth="2" strokeLinecap="round" opacity="0.6" />
    </>
  ),
  calculator: (
    <>
      <rect x="8" y="6" width="16" height="20" rx="3" fill="#fff" opacity="0.95" />
      <rect x="11" y="9" width="10" height="4.5" rx="1.4" fill="#16a34a" opacity="0.6" />
      <path
        d="M11.5 17.5h1.2M15.5 17.5h1.2M19.5 17.5h1.2M11.5 21.5h1.2M15.5 21.5h1.2M19.5 21.5h1.2"
        stroke="#16a34a"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
    </>
  ),
  generic: (
    <>
      <path
        d="M16 6.5 23.5 11v10L16 25.5 8.5 21V11Z"
        fill="none"
        stroke="#fff"
        strokeWidth="2.2"
        strokeLinejoin="round"
        opacity="0.95"
      />
      <circle cx="16" cy="16" r="2.6" fill="#fff" opacity="0.95" />
    </>
  ),
};

/** The artwork of one built-in command. */
export function BuiltinIcon({ name, size = 24, className }: BuiltinIconProps) {
  const [from, to] = PALETTE[name];
  const gradientId = `builtin-${name}`;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradientId} x1="4" y1="2" x2="28" y2="30" gradientUnits="userSpaceOnUse">
          <stop stopColor={from} />
          <stop offset="1" stopColor={to} />
        </linearGradient>
      </defs>
      <rect x="0.75" y="0.75" width="30.5" height="30.5" rx="8.25" fill={`url(#${gradientId})`} />
      <rect
        x="0.75"
        y="0.75"
        width="30.5"
        height="30.5"
        rx="8.25"
        stroke="rgba(255,255,255,0.28)"
        strokeWidth="1.5"
      />
      {ARTWORK[name]}
    </svg>
  );
}

/** The name of the artwork of a built-in command id. */
export function builtinIconName(titleKey: string): BuiltinIconName {
  const lower = titleKey.toLowerCase();
  if (lower.includes("clipboard")) return "clipboard";
  if (lower.includes("snippet")) return "snippets";
  if (lower.includes("file")) return "files";
  if (lower.includes("layout") || lower.includes("window")) return "layout";
  if (lower.includes("bookmark")) return "bookmarks";
  if (lower.includes("import")) return "import";
  if (lower.includes("store")) return "store";
  if (lower.includes("setting")) return "settings";
  if (lower.includes("daily")) return "daily-note";
  if (lower.includes("note")) return "notes";
  if (lower.includes("package")) return "packages";
  if (lower.includes("emoji")) return "emoji";
  if (lower.includes("monitor")) return "monitor";
  if (lower.includes("process") || lower.includes("kill")) return "processes";
  if (lower.includes("uninstall")) return "uninstall";
  if (lower.includes("calculator")) return "calculator";
  return "generic";
}
