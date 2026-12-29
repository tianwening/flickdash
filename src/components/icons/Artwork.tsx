import { useEffect, useId, useState, type ReactNode } from "react";
import type { LayoutCommandId } from "../../lib/windowLayout";

const silver = ["#fbfbfc", "#e4e4e7", "#c1c1c6"] as const;
const charcoal = ["#313132", "#0b0b0c"] as const;
const paper = ["#fffdf7", "#fff8da", "#ffeaa7"] as const;
const surfaces = {
  general: silver,
  shortcuts: silver,
  privacy: silver,
  advanced: silver,
  about: silver,
  import: silver,
  aliases: silver,
  favorites: ["#ffcf40", "#ee8310"],
  apps: charcoal,
  rescan: silver,
  "clear-history": silver,
  "color-picker": ["#ffb648", "#f2705c", "#9b5de5"],
  quit: silver,
  "lock-screen": silver,
  sleep: silver,
  restart: silver,
  "shut-down": silver,
  "log-out": silver,
  screensaver: silver,
  "toggle-appearance": silver,
  "empty-trash": silver,
  clipboard: ["#ffb433", "#fb8b10", "#e56507"],
  files: ["#70dcff", "#239bff", "#1260d6"],
  "file-contents": ["#40d6d4", "#087d9b"],
  screenshots: ["#ad8bff", "#6643ce"],
  quicklinks: ["#36a9ff", "#1362e1"],
  snippets: ["#ff7892", "#ed3c67", "#be194d"],
  notes: paper,
  "create-note": paper,
  "search-notes": paper,
  "daily-note": ["#fff", "#fefefe", "#ebecf1"],
  layout: silver,
  "search-windows": ["#777c8b", "#363a46"],
  workspaces: ["#689bdf", "#344e94"],
  bookmarks: ["#04a9ee", "#006ad5"],
  browser: ["#0ca8ff", "#1a68e8"],
  "install-browser-extension": ["#3ad77f", "#12985a"],
  packages: ["#dfb17a", "#ae723e"],
  plugins: ["#1bc8b6", "#008a80"],
  store: ["#be7bfd", "#7e38dc"],
  emoji: ["#ffe55c", "#ffb412"],
  "apple-shortcuts": ["#502499", "#261475"],
  powertoys: charcoal,
  calculator: ["#8b8171", "#6c6151"],
  monitor: charcoal,
  "kill-process": ["#fa675c", "#da2e3d"],
  uninstall: silver,
  generic: silver,
} as const;
export type ArtName = keyof typeof surfaces;

// Map command actions explicitly. Similar names (notes, create-note, search-notes)
// must remain distinct even when the title is translated.
const commands = {
  settings: "general",
  rescan: "rescan",
  "clear-history": "clear-history",
  "color-picker": "color-picker",
  quit: "quit",
  "clipboard-history": "clipboard",
  "file-search": "files",
  import: "import",
  snippets: "snippets",
  notes: "notes",
  "search-notes": "search-notes",
  "create-note": "create-note",
  "create-daily-note": "daily-note",
  "create-quicklink": "quicklinks",
  "window-layout": "layout",
  bookmarks: "bookmarks",
  browser: "browser",
  "open-url": "browser",
  "install-browser-extension": "install-browser-extension",
  store: "store",
  emoji: "emoji",
  "apple-shortcuts": "apple-shortcuts",
  powertoys: "powertoys",
  "kill-process": "kill-process",
  "system-monitor": "monitor",
  "uninstall-app": "uninstall",
  packages: "packages",
  "system.lock-screen": "lock-screen",
  "system.sleep": "sleep",
  "system.restart": "restart",
  "system.shut-down": "shut-down",
  "system.log-out": "log-out",
  "system.screensaver": "screensaver",
  "system.toggle-appearance": "toggle-appearance",
  "system.empty-trash": "empty-trash",
} as const satisfies Record<string, ArtName>;

export function builtinArt(id: string): ArtName {
  const key = id.replace(/^builtin:|^fallback:|^builtin\./, "").replace(/\.title$/, "");
  if (Object.hasOwn(commands, key)) return commands[key as keyof typeof commands];
  if (Object.hasOwn(surfaces, key)) return key as ArtName;
  return "generic";
}

const ink = "#262627";
const mid = "#858587";

function systemObject(name: ArtName): ReactNode {
  switch (name) {
    case "general":
      return (
        <g fill={ink}>
          {Array.from({ length: 12 }, (_, i) => i * 30).map((angle) => (
            <rect
              key={angle}
              transform={`rotate(${angle} 24 24)`}
              x="22.15"
              y="8.5"
              width="3.7"
              height="6"
              rx="1"
            />
          ))}
          <circle cx="24" cy="24" r="10.6" fill="none" stroke={ink} strokeWidth="4.3" />
          <path d="M24 24V13m0 11 9 5m-9-5-9 5" stroke={ink} strokeWidth="2.7" />
          <circle cx="24" cy="24" r="4.5" />
          <circle cx="24" cy="24" r="1.6" fill="#ddd" />
        </g>
      );
    case "shortcuts":
      return (
        <>
          <rect x="17" y="16" width="23" height="24" rx="4.5" transform="rotate(8 28 28)" fill={mid} />
          <g transform="rotate(-6 20 20)">
            <rect x="7" y="7" width="26" height="26" rx="5" fill={ink} />
            <path
              fill="none"
              stroke="#f8f8f8"
              strokeWidth="2.1"
              d="M17 17h-2.4a2.7 2.7 0 1 1 2.4-2.4v10.8a2.7 2.7 0 1 1-2.4-2.4h10.8a2.7 2.7 0 1 1-2.4 2.4V14.6a2.7 2.7 0 1 1 2.4 2.4z"
            />
          </g>
        </>
      );
    case "privacy":
      return (
        <>
          <path d="M24 7q6 4 14 5v9q0 13-14 20Q10 34 10 21v-9q8-1 14-5" fill={ink} />
          <path d="M24 7q6 4 14 5v9q0 13-14 20" fill="#606062" />
          <path d="M22 24a4.2 4.2 0 1 1 4 0l1 6h-6z" fill="#eee" />
        </>
      );
    case "advanced":
      return (
        <>
          <path d="M8 12l4-4 5 3 1 4 9 9-3 3-9-9-4-1z" fill={ink} />
          <path d="M24 30a4.4 4.4 0 0 1 6-6l8 8a4.4 4.4 0 0 1-6 6z" fill={mid} />
          <path
            d="M30 9a8 8 0 0 0-6 10L10 32a4.6 4.6 0 1 0 6 7l13-14a8.6 8.6 0 0 0 10-11l-6 6-5-5 6-6z"
            fill={ink}
          />
          <circle cx="13" cy="35.5" r="1.9" fill="#ddd" />
        </>
      );
    case "favorites":
      return <path d="M24 7 29.2 18 41 19.7 32.5 28 34.5 40 24 34.3 13.5 40 15.5 28 7 19.7 18.8 18Z" fill="white" stroke="white" strokeLinejoin="round" strokeWidth="2" />;
    case "aliases":
      return (
        <>
          <path d="M9 13h17l13 11-13 11H9z" fill={ink} />
          <circle cx="16" cy="24" r="3" fill="#eee" />
        </>
      );
    case "import":
      return (
        <>
          <path d="M8 24h8l3 5h10l3-5h8v10q0 4-4 4H12q-4 0-4-4z" fill={ink} />
          <path d="M24 9v14m-6-6 6 6 6-6" stroke={mid} strokeWidth="4" fill="none" />
        </>
      );
    case "lock-screen":
      return (
        <>
          <path d="M16 21v-5a8 8 0 0 1 16 0v5" stroke={mid} strokeWidth="4" fill="none" />
          <rect x="11" y="19" width="26" height="19" rx="4.5" fill={ink} />
          <circle cx="24" cy="27" r="3" fill="#eee" />
          <path d="M24 27v5" stroke="#eee" strokeWidth="2.8" />
        </>
      );
    case "sleep":
      return (
        <>
          <path d="M22 9a15.6 15.6 0 1 0 17 18A13 13 0 0 1 22 9" fill={ink} />
          <path d="M32 9q1 6 7 7-6 1-7 7-1-6-7-7 6-1 7-7" fill={mid} />
        </>
      );
    case "rescan":
      return (
        <g strokeWidth="4" fill="none">
          <path d="M11 20a14 14 0 0 1 24-5l2 4m0-9v9h-9" stroke={ink} />
          <path d="M37 28a14 14 0 0 1-24 5l-2-4m0 9v-9h9" stroke={mid} />
        </g>
      );
    case "restart":
      return (
        <path d="M22 12a13 13 0 1 1-10 8M22 12l6-5m-6 5 5 6" stroke={ink} strokeWidth="4.2" fill="none" />
      );
    case "shut-down":
      return (
        <g strokeWidth="4.5" fill="none">
          <path d="M24 9v13" stroke={mid} />
          <path d="M16 14a13 13 0 1 0 16 0" stroke={ink} />
        </g>
      );
    case "log-out":
      return (
        <>
          <path d="M24 11H11v26h13" fill="none" stroke={mid} strokeWidth="4" />
          <path d="M19 24h19m-7-7 7 7-7 7" stroke={ink} strokeWidth="4" fill="none" />
        </>
      );
    case "screensaver":
      return (
        <>
          <rect x="7" y="10" width="34" height="24" rx="5" fill={ink} />
          <path d="M17 38h14" stroke={mid} strokeWidth="3" />
          <path d="M12 26Q18 15 24 22T36 18" stroke="#bbb" strokeWidth="2.5" fill="none" />
          <path d="M12 19Q18 29 24 22T36 25" stroke="#fff" strokeWidth="2.5" fill="none" />
        </>
      );
    case "toggle-appearance":
      return (
        <>
          <circle cx="24" cy="24" r="13.5" fill="#fafafa" stroke={ink} strokeWidth="3.6" />
          <path d="M24 10.5a13.5 13.5 0 0 1 0 27z" fill={ink} />
        </>
      );
    case "empty-trash":
      return (
        <>
          <path d="M13 17h22l-2 18q0 4-4 4H19q-4 0-4-4z" fill={ink} />
          <path d="M11 13h26M20 12V9h8v3" fill="none" stroke={mid} strokeWidth="3.4" />
          <path d="M20 22v11m8-11v11" stroke="#dedede" strokeWidth="2.5" />
        </>
      );
    case "uninstall":
      return (
        <>
          <rect x="9" y="9" width="25" height="25" rx="6" fill={mid} />
          <circle cx="31" cy="31" r="10.5" fill={ink} />
          <path d="M26 31h10" stroke="white" strokeWidth="3" />
        </>
      );
    case "quit":
      return (
        <>
          <circle cx="24" cy="24" r="15" fill={ink} />
          <path d="M19 19l10 10m0-10L19 29" stroke="white" strokeWidth="3.5" />
        </>
      );
    case "clear-history":
      return (
        <>
          <circle cx="21" cy="21" r="11.5" stroke={mid} strokeWidth="3.5" fill="none" />
          <path d="M21 14v8l5 3" stroke={ink} strokeWidth="3.2" fill="none" />
          <circle cx="33" cy="32" r="8.5" fill={ink} />
          <path d="M29 32h8" stroke="white" strokeWidth="3" />
        </>
      );
  }
}

// Each preset is drawn directly on a 36 × 24 display. A single clip
// rounds the outer corners without putting gaps between adjacent regions.
type Region = readonly [number, number, number, number];
const layoutShapes = {
  "left-half": [0, 0, 18, 24],
  "right-half": [18, 0, 18, 24],
  "top-half": [0, 0, 36, 12],
  "bottom-half": [0, 12, 36, 12],
  "top-left-quarter": [0, 0, 18, 12],
  "top-right-quarter": [18, 0, 18, 12],
  "bottom-left-quarter": [0, 12, 18, 12],
  "bottom-right-quarter": [18, 12, 18, 12],
  "left-third": [0, 0, 12, 24],
  "center-third": [12, 0, 12, 24],
  "right-third": [24, 0, 12, 24],
  "first-two-thirds": [0, 0, 24, 24],
  "last-two-thirds": [12, 0, 24, 24],
  maximize: [0, 0, 36, 24],
  "almost-maximize": [3, 3, 30, 18],
  "maximize-height": [9, 0, 18, 24],
  center: [8, 6, 20, 12],
  larger: "M11 12H25M18 5V19",
  smaller: "M11 12H25",
  restore: "M16 6L10 11L16 16M11 11H19Q26 11 26 18",
  "next-screen": "M10 12H26M20 6L26 12L20 18",
  "previous-screen": "M26 12H10M16 6L10 12L16 18",
} as const satisfies Record<LayoutCommandId extends `window.${infer Key}` ? Key : never, Region | string>;

function display(id: string, commandId?: string) {
  const key = commandId?.replace(/^(?:layout:)?window\./, "");
  const shape =
    key && Object.hasOwn(layoutShapes, key) ? layoutShapes[key as keyof typeof layoutShapes] : undefined;
  if (!shape) {
    return (
      <>
        <defs>
          <linearGradient id={`frame-${id}`} x2="0" y2="1">
            <stop stopColor="#fafbfc" />
            <stop offset="1" stopColor="#bfc3ca" />
          </linearGradient>
          <linearGradient id={`pane-${id}`} x2="0" y2="1">
            <stop stopColor="#68717f" />
            <stop offset="1" stopColor="#373d47" />
          </linearGradient>
        </defs>
        <rect
          x="0.8"
          y="5"
          width="46.4"
          height="38"
          rx="7"
          fill={`url(#frame-${id})`}
          stroke="#878b94"
          strokeWidth="1.4"
        />
        <path d="M7 10h.1m5 0h.1m5 0h.1" stroke="#777c84" strokeWidth="3" />
        <rect x="4" y="15" width="19" height="24" rx="3" fill={`url(#pane-${id})`} />
        <rect x="26" y="15" width="18" height="11" rx="2.5" fill="#fff" />
        <rect x="26" y="29" width="18" height="10" rx="2.5" fill="#9299a4" />
      </>
    );
  }
  return (
    <g transform="translate(6 12)">
      <defs>
        <clipPath id={`screen-${id}`}>
          <rect width="36" height="24" rx="3" />
        </clipPath>
      </defs>
      <g clipPath={`url(#screen-${id})`}>
        <rect width="36" height="24" fill="#d9dce1" />
        {typeof shape === "string" ? (
          <path d={shape} fill="none" stroke="#535862" strokeWidth="3.6" />
        ) : (
          <rect x={shape[0]} y={shape[1]} width={shape[2]} height={shape[3]} fill="#626873" />
        )}
      </g>
      <rect width="36" height="24" rx="3" fill="none" stroke="#838891" strokeWidth="1.5" />
    </g>
  );
}

function CalendarDay() {
  const [day, setDay] = useState(() => new Date().getDate());
  useEffect(() => {
    let timer: number;
    function refresh() {
      window.clearTimeout(timer);
      const now = new Date();
      setDay(now.getDate());
      const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
      timer = window.setTimeout(refresh, midnight.getTime() - now.getTime());
    }
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", refresh);
    };
  }, []);
  return (
    <text
      x="24"
      y="36"
      textAnchor="middle"
      fontSize="22"
      fontWeight="700"
      fontFamily="system-ui, sans-serif"
      fill="#242633"
    >
      {day}
    </text>
  );
}

function metal(id: string) {
  return (
    <linearGradient id={`metal-${id}`} x2="0" y2="1">
      <stop stopColor="#f7f8fa" />
      <stop offset=".34" stopColor="#9b9fa9" />
      <stop offset=".68" stopColor="#50535d" />
      <stop offset="1" stopColor="#b8bac3" />
    </linearGradient>
  );
}

function lens(id: string) {
  return (
    <g transform="translate(27.2 26.2)">
      <defs>
        {metal(id)}
        <linearGradient id={`glass-${id}`} x2=".6" y2="1">
          <stop stopColor="#cbf5ff" />
          <stop offset=".5" stopColor="#68c8f9" />
          <stop offset="1" stopColor="#3286ee" />
        </linearGradient>
      </defs>
      <path d="M4 4L10 10" stroke="#29314a" strokeWidth="4" />
      <path d="M5 4.5L10 9.5" stroke="#727a8e" strokeWidth=".8" />
      <circle cy="1" r="7.4" fill="#14182b" opacity=".2" />
      <circle r="7.2" fill={`url(#metal-${id})`} />
      <circle r="5.5" fill={`url(#glass-${id})`} stroke="#153c69" strokeWidth="1.3" />
      <path d="M-3.6 -1Q-3 -3.6 0 -3.6" stroke="white" strokeWidth="1.2" fill="none" />
    </g>
  );
}

function featureObject(name: ArtName, id: string) {
  switch (name) {
    case "file-contents":
      return (
        <g strokeLinecap="round">
          <path d="M12 8h16l7 7v23H12Z" fill="#e3fffc" />
          <path d="M27 8v8h8M17 20h12m-12 5h8m-8 5h5" stroke="#369da4" strokeWidth="2" fill="none" />
          <circle cx="31" cy="31" r="6" fill="#126277" stroke="#fff" strokeWidth="2" />
          <path d="m35 35 5 5" stroke="white" strokeWidth="2.5" />
        </g>
      );
    case "screenshots":
      return (
        <g strokeLinecap="round" strokeLinejoin="round">
          <path d="M14 8H8v6m26-6h6v6M8 34v6h6m26-6v6h-6" stroke="#efe7ff" strokeWidth="2.3" fill="none" />
          <rect x="13" y="14" width="22" height="20" rx="5" fill="#d8c8ff" />
          <circle cx="27" cy="20" r="2.1" fill="#fff" />
          <path d="m15 30 6-8 5 6 4-4 4 6Z" fill="#7653ce" />
        </g>
      );
    case "color-picker":
      return (
        <g strokeLinecap="round" strokeLinejoin="round">
          <path d="M28 11.5 36.5 20 21 35.5l-8.5-8.5Z" fill="#fdfdff" stroke="#33303f" strokeWidth="2.2" />
          <path d="M24.5 18 30.5 24" stroke="#918ca4" strokeWidth="3.4" />
          <path d="M12.5 27 20 34.5 8 36Z" fill="#e8455f" stroke="#33303f" strokeWidth="2" />
        </g>
      );
    case "search-windows":
      return (
        <g strokeLinecap="round">
          <rect x="8" y="9" width="29" height="24" rx="4" fill="#eceef1" />
          <path d="M8 17h29M13 13h.1m4 0h.1m4 0h.1" stroke="#969aa2" strokeWidth="2" />
          <circle cx="31" cy="30" r="7" fill="#596375" stroke="#fff" strokeWidth="2" />
          <path d="m36 35 5 5" stroke="#fff" strokeWidth="3" />
        </g>
      );
    case "workspaces":
      return (
        <>
          <rect x="8" y="10" width="32" height="28" rx="5" fill="#e7f0ff" />
          <path d="M8 17h32" stroke="#a4b8d9" strokeWidth="2" />
          <rect x="12" y="21" width="10" height="13" rx="2" fill="#496cab" />
          <rect x="25" y="21" width="11" height="5" rx="2" fill="#83a8e3" />
          <rect x="25" y="29" width="11" height="5" rx="2" fill="#83a8e3" />
        </>
      );
    case "clipboard":
      return (
        <>
          <defs>{metal(id)}</defs>
          <rect x="11" y="11" width="26" height="28" rx="3" fill="#d7b37e" />
          <rect x="10.5" y="9" width="27" height="28.5" rx="3" fill="white" />
          <circle cx="15.5" cy="19.5" r="1.5" fill="#ff8c3e" />
          <circle cx="15.5" cy="25" r="1.5" fill="#49b7ff" />
          <circle cx="15.5" cy="30.5" r="1.5" fill="#8cc257" />
          <path d="M19.5 19.5H32M19.5 25H30M19.5 30.5H32" stroke="#989aa1" strokeWidth="2.3" />
          <path d="M15.5 10H32.5V15H15.5Z" fill="#323033" opacity=".18" />
          <path
            d="M15.5 13.5V10Q15.5 8 17.5 8H20A4 4 0 0 1 28 8H30.5Q32.5 8 32.5 10V13.5Z"
            fill={`url(#metal-${id})`}
            stroke="#333844"
            strokeOpacity=".35"
            strokeWidth="1"
          />
          <circle cx="24" cy="7.5" r="1.5" fill="#37383c" />
          <path d="M18 12H30" stroke="white" strokeWidth="1.6" opacity=".65" />
        </>
      );
    case "files":
      return (
        <>
          <path d="M8 16.5q0-3 3-3h7l3.5 3H37q3 0 3 3v14H8Z" fill="#b1e9ff" />
          <rect x="8" y="21" width="32" height="16" rx="3" fill="#123374" opacity=".22" />
          <rect x="8" y="19.5" width="32" height="16" rx="3" fill="white" />
          {lens(id)}
        </>
      );
    case "snippets":
      return (
        <>
          <defs>
            <linearGradient id={`card-${id}`} x2="0" y2="1">
              <stop stopColor="#fff" />
              <stop offset="1" stopColor="#ffe3eb" />
            </linearGradient>
          </defs>
          <rect x="14" y="11" width="24" height="26" rx="3.5" transform="rotate(9 25 24)" fill="#ffceda" />
          <rect x="10" y="13" width="26" height="27" rx="4" fill="#8f1236" opacity=".3" />
          <rect x="10" y="11.5" width="26" height="27" rx="4" fill={`url(#card-${id})`} />
          <path
            d="M14 27q0-7.5 7-9.5l1 3q-3.5 1.5-3.5 4.5H22v6.5H14ZM25 27q0-7.5 7-9.5l1 3q-3.5 1.5-3.5 4.5H33v6.5H25Z"
            fill="#e73964"
          />
        </>
      );
    case "notes":
    case "create-note":
    case "search-notes":
      return (
        <>
          <defs>
            <linearGradient id={`cap-${id}`} x2="0" y2="1">
              <stop stopColor="#ffdc52" />
              <stop offset="1" stopColor="#ffb605" />
            </linearGradient>
          </defs>
          <path d="M4 16.5V15Q4 4 15 4H33Q44 4 44 15V16.5Z" fill={`url(#cap-${id})`} />
          <path d="M5 17H43" stroke="#ce951e" strokeWidth="1.6" opacity=".45" />
          <path d="M9.5 22.5H38M9.5 27.5H38M9.5 32.5H31M9.5 37.5H31" stroke="#c9a86f" strokeWidth="2.2" />
          {name === "create-note" ? (
            <g transform="translate(33.5 32.5)">
              <defs>
                <linearGradient id={`add-${id}`} x2="0" y2="1">
                  <stop stopColor="#ffbd13" />
                  <stop offset="1" stopColor="#eb8005" />
                </linearGradient>
              </defs>
              <circle cy="1" r="8.7" fill="#8f540c" opacity=".25" />
              <circle r="8.5" fill={`url(#add-${id})`} />
              <path d="M-4 0H4M0 -4V4" stroke="white" strokeWidth="2.3" />
            </g>
          ) : name === "search-notes" ? (
            lens(id)
          ) : null}
        </>
      );
    case "daily-note":
      return (
        <>
          <defs>
            {metal(id)}
            <linearGradient id={`cap-${id}`} x2="0" y2="1">
              <stop stopColor="#ff7561" />
              <stop offset="1" stopColor="#eb3045" />
            </linearGradient>
          </defs>
          <path d="M4 16V15Q4 4 15 4H33Q44 4 44 15V16Z" fill={`url(#cap-${id})`} />
          {[15, 33].map((x) => (
            <g key={x}>
              <circle cx={x} cy="12" r="2.5" fill="#962435" />
              <rect x={x - 1.7} y="4" width="3.4" height="9" rx="1.7" fill={`url(#metal-${id})`} />
            </g>
          ))}
          <CalendarDay />
        </>
      );
    case "quicklinks":
      return (
        <g transform="rotate(-42 24 24)" strokeWidth="4.6" fill="none">
          <path d="M20 16h-5a8 8 0 0 0 0 16h5" stroke="#b3eaff" />
          <path d="M28 16h5a8 8 0 0 1 0 16h-5M17 24h14" stroke="white" />
        </g>
      );
    case "bookmarks":
      return (
        <>
          <path
            d="M14.5 10.6a2.4 2.4 0 0 1 2.4-2.4h14.2a2.4 2.4 0 0 1 2.4 2.4v27.8l-9.5-6.4-9.5 6.4z"
            fill="#8ad9ff"
            transform="rotate(13 24 24) translate(4 -1.8)"
          />
          <path
            d="M14.5 9.8a2.4 2.4 0 0 1 2.4-2.4h14.2a2.4 2.4 0 0 1 2.4 2.4v27.8l-9.5-6.4-9.5 6.4z"
            fill="white"
          />
        </>
      );
    case "browser":
      return (
        <>
          <g stroke="white" strokeWidth="2.2" fill="none">
            <circle cx="24" cy="24" r="12" />
            <ellipse cx="24" cy="24" rx="5.2" ry="12" />
            <path d="M12.6 20h22.8M12.6 28h22.8" />
          </g>
        </>
      );
    case "install-browser-extension":
      return (
        <>
          <g stroke="white" strokeWidth="2.2" fill="none">
            <circle cx="21.5" cy="21.5" r="10.2" />
            <ellipse cx="21.5" cy="21.5" rx="4.4" ry="10.2" />
            <path d="M11.5 21.5h20" />
          </g>
          <circle cx="33.6" cy="33.6" r="9.4" fill="#fff" />
          <path d="M33.6 28.9v9.4m-4.7-4.7h9.4" stroke="#0c7a45" strokeWidth="2.8" fill="none" />
        </>
      );
    case "packages":
      return (
        <>
          <path d="M8 16l16-8 16 8v16l-16 8-16-8z" fill="#ffebc9" />
          <path d="M8 16l16 8v16L8 32z" fill="#ebbc81" />
          <path d="M40 16l-16 8v16l16-8z" fill="#8c5128" />
          <path d="M14 13l16 8v7l5-2v-8L19 10.5z" fill="#ce9659" />
        </>
      );
    case "store":
      return (
        <>
          <path d="M17 19v-3a7 7 0 0 1 14 0v3" stroke="white" strokeWidth="3.6" fill="none" />
          <path d="M10 16h28l2 19q0 4-4 4H12q-4 0-4-4z" fill="white" />
          <path d="M24 19q1 7 8 8-7 1-8 8-1-7-8-8 7-1 8-8" fill="#974aea" />
        </>
      );
    case "plugins":
      return (
        <path
          d="M9 16q0-3 3-3h7a5 5 0 1 1 10 0h6v8a5 5 0 1 1 0 10v7h-9a5 5 0 1 0-10 0H9v-8a5 5 0 1 0 0-10z"
          fill="white"
        />
      );
    case "emoji":
      return (
        <g fill="#633c0d">
          <ellipse cx="16" cy="19" rx="2.7" ry="4" />
          <ellipse cx="32" cy="19" rx="2.7" ry="4" />
          <path d="M12 28q12 14 24 0" stroke="#633c0d" strokeWidth="3.5" fill="none" />
        </g>
      );
    case "apps":
      return (
        <>
          {(["#40baff", "#7ddd5b", "#ff9338", "#ff595f"] as const).map((color, i) => (
            <g key={color} transform={`translate(${8 + (i % 2) * 18} ${8 + Math.floor(i / 2) * 18})`}>
              <rect width="14" height="14" rx="4" fill={color} />
              <rect width="14" height="14" rx="4" fill={`url(#glaze-${id})`} />
            </g>
          ))}
          <path d="M26 32h14v4q0 4-4 4h-6q-4 0-4-4z" fill="white" />
        </>
      );
    case "apple-shortcuts":
      return (
        <>
          <defs>
            <linearGradient id={`lower-${id}`} x2=".8" y2="1">
              <stop stopColor="#2633da" />
              <stop offset=".62" stopColor="#645af7" />
              <stop offset="1" stopColor="#c589fc" />
            </linearGradient>
            <linearGradient id={`upper-${id}`} x2=".35" y2="1">
              <stop stopColor="#ff6556" />
              <stop offset=".5" stopColor="#db338e" />
              <stop offset="1" stopColor="#c01495" />
            </linearGradient>
          </defs>
          <path d="M19 20q5-4 10 0l8 6q5 4 0 8l-8 6q-5 4-10 0l-8-6q-5-4 0-8z" fill={`url(#lower-${id})`} />
          <path d="M19 9q5-4 10 0l8 6q5 4 0 8l-8 6q-5 4-10 0l-8-6q-5-4 0-8z" fill={`url(#upper-${id})`} />
          <path d="M13 24.5l6-4.5q5-4 10 0l6 4.5-6 4.5q-5 4-10 0z" fill="#ab42cb" />
        </>
      );
    case "powertoys":
      return (
        <>
          <path d="M8 12l14-2v13H8z" fill="#50cfff" />
          <path d="M24 10l16-3v16H24z" fill="#fbc448" />
          <path d="M8 25h14v13L8 36z" fill="#ed5486" />
          <path d="M24 25h16v16l-16-3z" fill="#73e995" />
        </>
      );
    case "monitor":
      return (
        <>
          <path
            d="M6 17h36M6 24h36M6 31h36M15 7v34M24 7v34M33 7v34"
            stroke="white"
            strokeOpacity=".15"
            strokeWidth="1.4"
          />
          <path d="M6 25h8l5-13 8 24 5-14h10" stroke="#4eeb94" strokeWidth="3.7" fill="none" />
        </>
      );
    case "kill-process":
      return (
        <>
          <path
            d="M24 7.2c-8.8 0-15.2 6.2-15.2 14.2 0 4.4 1.8 7.8 5 10v5.2c0 2.1 1.7 3.8 3.8 3.8h12.8c2.1 0 3.8-1.7 3.8-3.8v-5.2c3.2-2.2 5-5.6 5-10 0-8-6.4-14.2-15.2-14.2z"
            fill="#fff"
          />
          <circle cx="18.2" cy="21.2" r="4.2" fill="#a1121f" />
          <circle cx="29.8" cy="21.2" r="4.2" fill="#a1121f" />
          <path d="M24 25.8l2.4 4.3h-4.8z" fill="#a1121f" />
          <path d="M20 35v4M24 35v4M28 35v4" stroke="#a1121f" strokeWidth="2.1" />
        </>
      );
    case "calculator":
      return (
        <>
          <g fill="#fffdfa">
            <circle cx="14" cy="14" r="8" />
            <circle cx="34" cy="14" r="8" />
            <circle cx="14" cy="34" r="8" />
            <circle cx="34" cy="34" r="8" fill="#ffb20a" />
          </g>
          <path
            d="M10 14h8m-4-4v8M30 14h8M11 31l6 6m0-6-6 6M30 32h8m-8 4h8"
            stroke="#4a4036"
            strokeWidth="2.7"
          />
        </>
      );
    case "generic":
      return (
        <>
          <circle cx="24" cy="24" r="13.4" fill="none" stroke={ink} strokeWidth="3.4" />
          <path
            d="M19.7 19.8a4.6 4.6 0 1 1 6.6 4.1c-1.7.9-2.3 2-2.3 3.8"
            fill="none"
            stroke={ink}
            strokeWidth="3.4"
            strokeLinecap="round"
          />
          <circle cx="24" cy="32.9" r="2" fill={ink} />
        </>
      );
    default:
      return systemObject(name);
  }
}

// Match the original Flickdash mark. Only the root search field inverts it.
function brandMark(id: string, size: number, adaptive: boolean) {
  return (
    <>
      <defs>
        <linearGradient id={`brand-${id}`} x2="0" y2="1">
          <stop stopColor="#fff" className={adaptive ? "dark:[stop-color:#2e2f34]" : undefined} />
          <stop
            offset="1"
            stopColor="#ececef"
            className={adaptive ? "dark:[stop-color:#1a1b1f]" : undefined}
          />
        </linearGradient>
      </defs>
      <rect
        x="2.5"
        y="2.5"
        width="123"
        height="123"
        rx="27.5"
        fill={`url(#brand-${id})`}
        stroke="black"
        strokeOpacity=".1"
        className={adaptive ? "dark:stroke-white" : undefined}
      />
      <g
        transform={`translate(64 64) scale(${size <= 32 ? 1.1 : 1}) skewX(-9) translate(-64 -64)`}
        fill="#161619"
        className={adaptive ? "dark:fill-white" : undefined}
      >
        <rect x="40" y="32" width="14.5" height="64" rx="7.25" />
        <rect x="40" y="32" width="48.2" height="14.5" rx="7.25" />
        <rect x="60.1" y="56.8" width="25.3" height="14.5" rx="7.25" />
      </g>
    </>
  );
}

interface ArtworkProps {
  name: ArtName;
  brandPlacement?: "search" | "settings";
  size?: number;
  className?: string;
  layoutId?: string;
}

/** Align with app images that include transparent margins in a 24px slot. */
export function ListArtwork({ name }: { name: ArtName }) {
  return (
    <span className="inline-flex size-6 shrink-0 items-center justify-center">
      <Artwork name={name} size={20} />
    </span>
  );
}

export function Artwork({ name, size = 20, className, layoutId, brandPlacement }: ArtworkProps) {
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const colors = surfaces[name];
  const face =
    "M24 4C33.5 4 37.5 4 40.75 7.25S44 14.5 44 24 44 37.5 40.75 40.75 33.5 44 24 44 10.5 44 7.25 40.75 4 33.5 4 24 4 10.5 7.25 7.25 14.5 4 24 4Z";
  const props = {
    width: size,
    height: size,
    "aria-hidden": true,
    className: `block shrink-0 ${className ?? ""}`,
    strokeLinecap: "round",
    strokeLinejoin: "round",
  } as const;
  if (name === "about") {
    return (
      <svg {...props} viewBox="0 0 128 128">
        {brandMark(id, size, brandPlacement === "search")}
      </svg>
    );
  }
  if (name === "layout")
    return (
      <svg {...props} viewBox="0 0 48 48">
        {display(id, layoutId)}
      </svg>
    );
  return (
    <svg {...props} viewBox="4 4 40 40" overflow="visible">
      <defs>
        <linearGradient id={`face-${id}`} x2="0" y2="1">
          {colors.map((color, index) => (
            <stop key={color} offset={index / (colors.length - 1)} stopColor={color} />
          ))}
        </linearGradient>
        {name === "apps" && (
          <linearGradient id={`glaze-${id}`} x2="0" y2="1">
            <stop stopColor="white" stopOpacity=".3" />
            <stop offset=".6" stopColor="white" stopOpacity="0" />
            <stop offset="1" stopColor="black" stopOpacity=".1" />
          </linearGradient>
        )}
      </defs>
      <path d={face} transform="translate(0 1)" fill="#151727" opacity=".14" />
      <path d={face} fill={`url(#face-${id})`} />
      {["clipboard", "snippets", "files"].includes(name) && (
        <path d="M5.5 13.5Q6 5 15 5H33Q42 5 42.5 13.5" stroke="white" strokeOpacity=".42" fill="none" />
      )}
      {["clipboard", "files", "snippets", "notes", "create-note", "search-notes", "daily-note"].includes(
        name,
      ) ? (
        featureObject(name, id)
      ) : (
        <g transform="translate(2.4 2.4) scale(.9)">{featureObject(name, id)}</g>
      )}
      <path d={face} fill="none" stroke="#19192c" strokeOpacity=".14" strokeWidth=".65" />
    </svg>
  );
}
