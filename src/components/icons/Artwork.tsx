import { useId, type ReactNode } from "react";
import type { BuiltinIconName } from "./BuiltinIcons";

/**
 * Pure SVG miniature app icons in a dual-track style:
 * - System sections use calm silver-gray and graphite mini-objects.
 * - Feature sections and built-in commands use unified rounded-square color tiles
 *   holding crisp miniature objects so they stay sharp at any scale.
 */
export type ArtName =
  | "about"
  | "advanced"
  | "apps"
  | "bookmarks"
  | "calculator"
  | "clipboard"
  | "daily-note"
  | "emoji"
  | "files"
  | "general"
  | "generic"
  | "import"
  | "layout"
  | "monitor"
  | "notes"
  | "packages"
  | "plugins"
  | "processes"
  | "quicklinks"
  | "search-notes"
  | "shortcuts"
  | "snippets"
  | "store"
  | "uninstall"
  | "window";

type TileStops = readonly [string, string];

const TILE_GRADIENTS: Record<ArtName, TileStops> = {
  general: ["#f2f3f5", "#d5d8de"],
  shortcuts: ["#f2f3f5", "#d5d8de"],
  advanced: ["#f2f3f5", "#d5d8de"],
  about: ["#f2f3f5", "#d5d8de"],
  import: ["#e9ecf1", "#cbd1db"],
  apps: ["#2a2d35", "#14161a"],
  clipboard: ["#ffaa3b", "#f47116"],
  quicklinks: ["#3fa9ff", "#1565e8"],
  snippets: ["#ff6b81", "#e03152"],
  files: ["#5cc2ff", "#1d74f5"],
  window: ["#7c8cff", "#444ce7"],
  layout: ["#7c8cff", "#444ce7"],
  bookmarks: ["#47d3ff", "#0a84c6"],
  packages: ["#34d399", "#059669"],
  store: ["#b87aff", "#7c2ae8"],
  plugins: ["#2dd4bf", "#0f766e"],
  notes: ["#fbbf24", "#d97706"],
  "daily-note": ["#f8fafc", "#e2e8f0"],
  "search-notes": ["#e879f9", "#a21caf"],
  emoji: ["#fde047", "#eab308"],
  monitor: ["#38bdf8", "#0284c7"],
  processes: ["#fb7185", "#dc2626"],
  uninstall: ["#94a3b8", "#475569"],
  calculator: ["#52525b", "#27272a"],
  generic: ["#818cf8", "#4f46e5"],
};

/** The artwork of a built-in command, by the name the backend uses. */
const ART_OF_BUILTIN: Record<BuiltinIconName, ArtName> = {
  clipboard: "clipboard",
  snippets: "snippets",
  files: "files",
  layout: "layout",
  bookmarks: "bookmarks",
  import: "import",
  store: "store",
  settings: "general",
  notes: "notes",
  "daily-note": "daily-note",
  "search-notes": "search-notes",
  packages: "packages",
  emoji: "emoji",
  monitor: "monitor",
  processes: "processes",
  uninstall: "uninstall",
  calculator: "calculator",
  generic: "generic",
};

/** The artwork of a built-in command. */
export function artOfBuiltin(name: BuiltinIconName): ArtName {
  return ART_OF_BUILTIN[name] ?? "generic";
}

function renderBase(gradId: string, stroke: string, highlight: string): ReactNode {
  return (
    <>
      <rect
        x="1.2"
        y="1.2"
        width="21.6"
        height="21.6"
        rx="5.8"
        fill={`url(#${gradId})`}
        stroke={stroke}
        strokeWidth="0.7"
      />
      <rect
        x="2"
        y="2"
        width="20"
        height="20"
        rx="5"
        fill="none"
        stroke={highlight}
        strokeWidth="0.65"
      />
    </>
  );
}

function renderArtwork(name: ArtName, gradId: string, darkId: string): ReactNode {
  switch (name) {
    case "general":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.68)")}
          <path
            fill={`url(#${darkId})`}
            fillRule="evenodd"
            d="M10.7 4.7a1.3 1.3 0 0 1 2.6 0l.16 1.26c.42.12.82.29 1.2.5l1-.75a1.3 1.3 0 0 1 1.7.15l.9.9a1.3 1.3 0 0 1 .15 1.7l-.75 1c.21.38.38.78.5 1.2l1.26.16a1.3 1.3 0 0 1 0 2.6l-1.26.16c-.12.42-.29.82-.5 1.2l.75 1a1.3 1.3 0 0 1-.15 1.7l-.9.9a1.3 1.3 0 0 1-1.7.15l-1-.75c-.38.21-.78.38-1.2.5l-.16 1.26a1.3 1.3 0 0 1-2.6 0l-.16-1.26a5.8 5.8 0 0 1-1.2-.5l-1 .75a1.3 1.3 0 0 1-1.7-.15l-.9-.9a1.3 1.3 0 0 1-.15-1.7l.75-1a5.8 5.8 0 0 1-.5-1.2L4.7 13.3a1.3 1.3 0 0 1 0-2.6l1.26-.16c.12-.42.29-.82.5-1.2l-.75-1a1.3 1.3 0 0 1 .15-1.7l.9-.9a1.3 1.3 0 0 1 1.7-.15l1 .75c.38-.21.78-.38 1.2-.5L10.7 4.7ZM12 15.1a3.1 3.1 0 1 0 0-6.2 3.1 3.1 0 0 0 0 6.2Z"
          />
          <circle cx="12" cy="12" r="1.45" fill="#d5d8de" />
        </>
      );

    case "shortcuts":
      return (
        <>
          <rect
            x="4"
            y="6.8"
            width="17.2"
            height="14.5"
            rx="4.2"
            fill="#cfd3da"
            stroke="rgba(0,0,0,0.12)"
            strokeWidth="0.6"
          />
          <rect
            x="2"
            y="2.6"
            width="16.5"
            height="15.2"
            rx="4.4"
            fill={`url(#${gradId})`}
            stroke="rgba(0,0,0,0.14)"
            strokeWidth="0.65"
          />
          <rect
            x="2.7"
            y="3.3"
            width="15.1"
            height="13.8"
            rx="3.7"
            fill="none"
            stroke="rgba(255,255,255,0.72)"
            strokeWidth="0.7"
          />
          <path
            d="M8.6 7.9a1.45 1.45 0 1 0-1.45 1.45H13.3a1.45 1.45 0 1 0-1.45-1.45v4.6a1.45 1.45 0 1 0 1.45-1.45H7.15A1.45 1.45 0 1 0 8.6 12.5V7.9Z"
            fill="none"
            stroke="#2c2f36"
            strokeWidth="1.35"
            strokeLinejoin="round"
          />
        </>
      );

    case "advanced":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.68)")}
          <path d="M6.7 17.3l9.2-9.2" stroke={`url(#${darkId})`} strokeWidth="2.3" strokeLinecap="round" />
          <circle cx="16.6" cy="7.4" r="3" fill={`url(#${darkId})`} />
          <path d="M16.1 5.6l2.3 2.3" stroke="#e4e6ea" strokeWidth="1.5" strokeLinecap="round" />
          <path d="M7.2 7.2l9.8 9.8" stroke="#6b7280" strokeWidth="2" strokeLinecap="round" />
          <path d="M15.4 15.4l2.4 2.4" stroke="#2c2f36" strokeWidth="2.8" strokeLinecap="round" />
        </>
      );

    case "about":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.68)")}
          <g fill={`url(#${darkId})`} transform="translate(12 12) scale(0.185) skewX(-9) translate(-64 -64)">
            <rect x="40" y="32" width="14.5" height="64" rx="7.25" />
            <rect x="40" y="32" width="48.2" height="14.5" rx="7.25" />
            <rect x="60.1" y="56.8" width="25.3" height="14.5" rx="7.25" />
          </g>
        </>
      );

    case "import":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.65)")}
          <path
            d="M12 6.2v7.6m0 0l3.2-3.2M12 13.8l-3.2-3.2"
            fill="none"
            stroke={`url(#${darkId})`}
            strokeWidth="2.1"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M6.4 14.8v2.2a1.6 1.6 0 0 0 1.6 1.6h8a1.6 1.6 0 0 0 1.6-1.6v-2.2"
            fill="none"
            stroke="#4b5563"
            strokeWidth="1.9"
            strokeLinecap="round"
          />
        </>
      );

    case "apps":
      return (
        <>
          {renderBase(gradId, "rgba(255,255,255,0.14)", "rgba(255,255,255,0.1)")}
          <rect x="5" y="5" width="6.2" height="6.2" rx="2" fill="#3b82f6" />
          <rect x="12.8" y="5" width="6.2" height="6.2" rx="2" fill="#22c55e" />
          <rect x="5" y="12.8" width="6.2" height="6.2" rx="2" fill="#f59e0b" />
          <rect x="12.8" y="12.8" width="6.2" height="6.2" rx="2" fill="#ef4444" />
          <rect x="5.4" y="5.4" width="5.4" height="2" rx="1" fill="rgba(255,255,255,0.28)" />
          <rect x="13.2" y="5.4" width="5.4" height="2" rx="1" fill="rgba(255,255,255,0.28)" />
        </>
      );

    case "clipboard":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.34)")}
          <rect x="5.4" y="6" width="13.2" height="14.2" rx="2.4" fill="#ffffff" />
          <rect
            x="8.3"
            y="4.1"
            width="7.4"
            height="3.6"
            rx="1.4"
            fill="#e5e7eb"
            stroke="rgba(0,0,0,0.14)"
            strokeWidth="0.5"
          />
          <circle cx="12" cy="5.7" r="0.8" fill="#6b7280" />
          <rect x="8" y="10.4" width="8" height="1.5" rx="0.75" fill="#d1d5db" />
          <rect x="8" y="13.3" width="8" height="1.5" rx="0.75" fill="#d1d5db" />
          <rect x="8" y="16.2" width="5.2" height="1.5" rx="0.75" fill="#e5e7eb" />
        </>
      );

    case "quicklinks":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.3)")}
          <g transform="rotate(-45 12 12)">
            <rect x="5.3" y="9.1" width="7.6" height="5.8" rx="2.9" fill="none" stroke="#ffffff" strokeWidth="2.1" />
            <rect
              x="11.1"
              y="9.1"
              width="7.6"
              height="5.8"
              rx="2.9"
              fill="none"
              stroke="rgba(255,255,255,0.88)"
              strokeWidth="2.1"
            />
          </g>
        </>
      );

    case "snippets":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.3)")}
          <path
            d="M6.4 5.5h7.8L17.8 9v9.2a1.6 1.6 0 0 1-1.6 1.6H6.4a1.6 1.6 0 0 1-1.6-1.6V7.1a1.6 1.6 0 0 1 1.6-1.6Z"
            fill="#ffffff"
          />
          <path d="M14.2 5.5L17.8 9h-2.5a1.1 1.1 0 0 1-1.1-1.1V5.5Z" fill="#fda4af" />
          <rect x="7.5" y="11" width="7.5" height="1.5" rx="0.75" fill="#f43f5e" fillOpacity="0.6" />
          <rect x="7.5" y="14.2" width="5.2" height="1.5" rx="0.75" fill="#f43f5e" fillOpacity="0.38" />
        </>
      );

    case "files":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <path
            d="M4.8 7.6A1.9 1.9 0 0 1 6.7 5.7h3l1.4 1.6h6A1.9 1.9 0 0 1 19 9.2v7.2a1.9 1.9 0 0 1-1.9 1.9H6.7a1.9 1.9 0 0 1-1.9-1.9V7.6Z"
            fill="rgba(255,255,255,0.74)"
          />
          <rect x="4.8" y="9" width="14.2" height="9.4" rx="2" fill="#ffffff" />
          <circle cx="15" cy="14.6" r="2.75" fill="#dbeafe" stroke="#1d4ed8" strokeWidth="1.55" />
          <path d="M17 16.6l1.9 1.9" stroke="#1d4ed8" strokeWidth="1.85" strokeLinecap="round" />
        </>
      );

    case "window":
    case "layout":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.3)")}
          <rect x="4.5" y="5.8" width="15" height="12.4" rx="2.2" fill="#ffffff" />
          <rect x="6.1" y="7.5" width="5.2" height="9" rx="1.1" fill="#4f46e5" fillOpacity="0.88" />
          <rect x="12.5" y="7.5" width="5.4" height="4" rx="1" fill="#818cf8" />
          <rect x="12.5" y="12.5" width="5.4" height="4" rx="1" fill="#a5b4fc" />
        </>
      );

    case "bookmarks":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <path
            d="M7.5 6.4A1.5 1.5 0 0 1 9 4.9h6a1.5 1.5 0 0 1 1.5 1.5v12.2a.6.6 0 0 1-1 .46L12 16.1l-3.5 2.96a.6.6 0 0 1-1-.46V6.4Z"
            fill="#ffffff"
          />
          <path
            d="M12 8.2l.85 1.72 1.9.28-1.37 1.34.32 1.9L12 12.54l-1.7.9.32-1.9-1.37-1.34 1.9-.28L12 8.2Z"
            fill="#0284c7"
            fillOpacity="0.72"
          />
        </>
      );

    case "packages":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <polygon points="12,5 18.6,8.7 12,12.4 5.4,8.7" fill="#ffffff" />
          <polygon points="5.4,8.7 12,12.4 12,19 5.4,15.3" fill="#d1fae5" />
          <polygon points="18.6,8.7 12,12.4 12,19 18.6,15.3" fill="#a7f3d0" />
          <path d="M9.4 6.5l6.6 3.7" stroke="#059669" strokeWidth="1.2" strokeOpacity="0.45" />
        </>
      );

    case "store":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <path
            d="M9.1 9.2V7.8a2.9 2.9 0 0 1 5.8 0v1.4"
            fill="none"
            stroke="#ffffff"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
          <path
            d="M6.2 9.4A1.2 1.2 0 0 1 7.4 8.3h9.2a1.2 1.2 0 0 1 1.2 1.1l.7 8.1a1.8 1.8 0 0 1-1.8 1.95H7.3a1.8 1.8 0 0 1-1.8-1.95l.7-8.1Z"
            fill="#ffffff"
          />
          <path d="M12 11.4l.78 1.78 1.78.78-1.78.78L12 16.52l-.78-1.78-1.78-.78 1.78-.78L12 11.4Z" fill="#7c2ae8" />
        </>
      );

    case "plugins":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <path
            d="M10.2 7.2a1.8 1.8 0 1 1 3.6 0v.6h2.4a1.2 1.2 0 0 1 1.2 1.2v2.4h.6a1.8 1.8 0 1 1 0 3.6h-.6v2.4a1.2 1.2 0 0 1-1.2 1.2H13.8v-.5a1.8 1.8 0 1 0-3.6 0v.5H7.8a1.2 1.2 0 0 1-1.2-1.2V15H6a1.8 1.8 0 1 1 0-3.6h.6V9A1.2 1.2 0 0 1 7.8 7.8h2.4v-.6Z"
            fill="#ffffff"
          />
        </>
      );

    case "notes":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.34)")}
          <rect x="5.4" y="5.4" width="13.2" height="13.2" rx="2.4" fill="#ffffff" />
          <path d="M5.4 7.8a2.4 2.4 0 0 1 2.4-2.4h8.4a2.4 2.4 0 0 1 2.4 2.4v1.4H5.4V7.8Z" fill="#fde68a" />
          <rect x="7.8" y="11.6" width="8.4" height="1.5" rx="0.75" fill="#d97706" fillOpacity="0.55" />
          <rect x="7.8" y="14.7" width="5.8" height="1.5" rx="0.75" fill="#d97706" fillOpacity="0.35" />
        </>
      );

    case "daily-note":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.8)")}
          <path d="M1.2 7A5.8 5.8 0 0 1 7 1.2h10A5.8 5.8 0 0 1 22.8 7v1.4H1.2V7Z" fill="#ef4444" />
          <circle cx="8" cy="5" r="1" fill="#ffffff" />
          <circle cx="16" cy="5" r="1" fill="#ffffff" />
          <text
            x="12"
            y="17.8"
            textAnchor="middle"
            fontSize="9.5"
            fontWeight="700"
            fill="#1f2937"
            fontFamily="ui-sans-serif, -apple-system, sans-serif"
          >
            25
          </text>
        </>
      );

    case "search-notes":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.32)")}
          <rect x="5.4" y="5.4" width="11.2" height="13.2" rx="2" fill="#ffffff" />
          <rect x="7.4" y="8.6" width="6.2" height="1.4" rx="0.7" fill="#d946ef" fillOpacity="0.55" />
          <rect x="7.4" y="11.5" width="4.4" height="1.4" rx="0.7" fill="#d946ef" fillOpacity="0.35" />
          <circle cx="15.2" cy="14.6" r="2.8" fill="#fae8ff" stroke="#a21caf" strokeWidth="1.6" />
          <path d="M17.2 16.6l2 2" stroke="#a21caf" strokeWidth="1.8" strokeLinecap="round" />
        </>
      );

    case "emoji":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.42)")}
          <circle cx="12" cy="12" r="6.8" fill="#ffffff" />
          <circle cx="9.6" cy="10.8" r="1.15" fill="#92400e" />
          <circle cx="14.4" cy="10.8" r="1.15" fill="#92400e" />
          <path
            d="M8.8 13.7a3.6 3.6 0 0 0 6.4 0"
            fill="none"
            stroke="#92400e"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </>
      );

    case "monitor":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.34)")}
          <rect x="4.5" y="5.8" width="15" height="12.4" rx="2.4" fill="#ffffff" />
          <path
            d="M6.4 13h2.4l1.5-3.4 2.2 5.2 1.6-3.2 1.1 1.4h2.4"
            fill="none"
            stroke="#0284c7"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </>
      );

    case "processes":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.34)")}
          <circle cx="12" cy="12" r="6.4" fill="#ffffff" />
          <path d="M9.6 9.6l4.8 4.8M14.4 9.6l-4.8 4.8" stroke="#dc2626" strokeWidth="1.9" strokeLinecap="round" />
        </>
      );

    case "uninstall":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.12)", "rgba(255,255,255,0.3)")}
          <rect x="6.5" y="6.8" width="11" height="1.8" rx="0.9" fill="#ffffff" />
          <path d="M9.6 6.8v-.8a1 1 0 0 1 1-1h2.8a1 1 0 0 1 1 1v.8" fill="none" stroke="#ffffff" strokeWidth="1.4" />
          <path d="M7.6 9.5h8.8l-.7 8.1a1.5 1.5 0 0 1-1.5 1.4H9.8a1.5 1.5 0 0 1-1.5-1.4l-.7-8.1Z" fill="#ffffff" />
          <path d="M10.4 11.7v4.6M13.6 11.7v4.6" stroke="#64748b" strokeWidth="1.4" strokeLinecap="round" />
        </>
      );

    case "calculator":
      return (
        <>
          {renderBase(gradId, "rgba(255,255,255,0.12)", "rgba(255,255,255,0.12)")}
          <circle cx="8" cy="8" r="3" fill="#a1a1aa" />
          <path d="M6.6 8h2.8M8 6.6v2.8" stroke="#ffffff" strokeWidth="1.2" strokeLinecap="round" />
          <circle cx="16" cy="8" r="3" fill="#f59e0b" />
          <path d="M14.6 8h2.8" stroke="#ffffff" strokeWidth="1.2" strokeLinecap="round" />
          <circle cx="8" cy="16" r="3" fill="#71717a" />
          <path d="M6.9 14.9l2.2 2.2M9.1 14.9l-2.2 2.2" stroke="#ffffff" strokeWidth="1.2" strokeLinecap="round" />
          <circle cx="16" cy="16" r="3" fill="#f97316" />
          <path d="M14.6 15.1h2.8M14.6 16.9h2.8" stroke="#ffffff" strokeWidth="1.2" strokeLinecap="round" />
        </>
      );

    case "generic":
      return (
        <>
          {renderBase(gradId, "rgba(0,0,0,0.1)", "rgba(255,255,255,0.34)")}
          <circle cx="12" cy="12" r="5.4" fill="#ffffff" />
          <circle cx="12" cy="12" r="2.2" fill="#4f46e5" />
        </>
      );
  }
}

interface ArtworkProps {
  name: ArtName;
  size?: number;
  className?: string;
}

/** One piece of artwork, drawn at the size the slot asks for. */
export function Artwork({ name, size = 20, className }: ArtworkProps) {
  const uid = useId().replace(/:/g, "");
  const gradId = `fd-art-bg-${uid}`;
  const darkId = `fd-art-fg-${uid}`;
  const [stopStart, stopEnd] = TILE_GRADIENTS[name];

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      aria-hidden="true"
      style={{ width: size, height: size }}
      className={`block shrink-0 ${className ?? ""}`}
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={stopStart} />
          <stop offset="100%" stopColor={stopEnd} />
        </linearGradient>
        <linearGradient id={darkId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#4e525b" />
          <stop offset="100%" stopColor="#2c2f36" />
        </linearGradient>
      </defs>
      {renderArtwork(name, gradId, darkId)}
    </svg>
  );
}
