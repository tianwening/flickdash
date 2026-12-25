/**
 * Settings window primitives.
 *
 * The settings window shares the app token family (`--c-*`), so every visual
 * detail lives in Tailwind utilities instead of a private CSS rule. Only
 * strings that are reused across several components live here; one-off
 * utilities stay next to their component.
 */

/** Focus ring shared by keyboard-focusable settings controls. */
export const SET_FOCUS_RING =
  "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50";

/** Row surface shared by every settings list row. */
export const SET_ROW =
  "group relative flex min-h-11 items-center gap-3 px-3.5 py-2 " +
  "[&:not(:first-child)]:before:absolute [&:not(:first-child)]:before:left-3.5 " +
  "[&:not(:first-child)]:before:right-3.5 [&:not(:first-child)]:before:top-0 " +
  "[&:not(:first-child)]:before:h-[0.5px] [&:not(:first-child)]:before:bg-border/80 " +
  "[&:not(:first-child)]:before:content-['']";

/** Rows whose separator lines up with the indented label column. */
export const SET_ROW_INDENT = "[&:not(:first-child)]:before:left-[50px]";

/** Label column of a settings row. */
export const SET_LABEL = "min-w-0 flex-1";
export const SET_LABEL_TITLE = "block truncate font-normal text-foreground";
export const SET_LABEL_SUB = "mt-px block truncate text-[11.5px] text-muted-foreground";
export const SET_MUTED = "text-[12.5px] text-muted-foreground";

/** Empty state of a settings list. */
export const SET_EMPTY_HINT = "px-0 py-8 text-center text-[12.5px] text-faint-foreground";

/** Error / conflict text. */
export const SET_CONFLICT = "text-destructive!";

/** Monospace path line. */
export const SET_PATH =
  "max-w-[280px] overflow-hidden text-ellipsis whitespace-nowrap text-[12px] text-muted-foreground " +
  "[font-family:ui-monospace,'SF_Mono',monospace]";

/** Search highlight inside a label. */
export const SET_MARK =
  "rounded-[2px] px-px [background:color-mix(in_srgb,var(--c-accent)_30%,transparent)]";

/** Actions that only show up while the row is hovered or focused. */
export const SET_HIDE_ON_HOVER =
  "opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100";

/** Flexible column that truncates its content. */
export const SET_GROW = "flex-1 overflow-hidden text-ellipsis whitespace-nowrap";

/** Status dot in front of a diagnostic line. */
export const SET_DOT = "mr-1.5 inline-block size-[7px] rounded-full bg-success";
export const SET_DOT_WARN = "bg-warning";

/** Icon tile gradients, keyed by the colour name used across the settings pages. */
export const SET_ICON_GRADIENTS: Record<string, string> = {
  mono: "bg-slate-500/12 text-slate-700 dark:bg-slate-400/15 dark:text-slate-300",
  blue: "bg-blue-500/12 text-blue-700 dark:bg-blue-400/15 dark:text-blue-300",
  orange: "bg-orange-500/12 text-orange-700 dark:bg-orange-400/15 dark:text-orange-300",
  purple: "bg-purple-500/12 text-purple-700 dark:bg-purple-400/15 dark:text-purple-300",
  pink: "bg-pink-500/12 text-pink-700 dark:bg-pink-400/15 dark:text-pink-300",
  cyan: "bg-cyan-500/12 text-cyan-800 dark:bg-cyan-400/15 dark:text-cyan-300",
  indigo: "bg-indigo-500/12 text-indigo-700 dark:bg-indigo-400/15 dark:text-indigo-300",
  teal: "bg-teal-500/12 text-teal-800 dark:bg-teal-400/15 dark:text-teal-300",
  yellow: "bg-amber-500/15 text-amber-800 dark:bg-amber-400/15 dark:text-amber-300",
  green: "bg-emerald-500/12 text-emerald-800 dark:bg-emerald-400/15 dark:text-emerald-300",
  gray: "bg-zinc-500/12 text-zinc-700 dark:bg-zinc-400/15 dark:text-zinc-300",
};

/** Icon tile surface. */
export const SET_ICON =
  "inline-grid shrink-0 place-items-center rounded-[6px] border border-black/[0.04] dark:border-white/[0.06]";

export const SET_ICON_SIZES: Record<string, string> = {
  sm: "size-5",
  md: "size-6 rounded-[6px]",
  lg: "size-11 rounded-[11px]",
};

/** Theme preview thumbnails. */
export const SET_THUMB_PIC =
  "relative h-[56px] w-[86px] overflow-hidden rounded-[8px] " +
  "[box-shadow:0_0_0_0.5px_var(--c-border)] transition-shadow duration-150";

export const SET_THUMB_PIC_SELECTED = "[box-shadow:0_0_0_2px_var(--c-accent)]";

export const SET_THUMB_MINI =
  "absolute inset-[10px_12px] flex flex-col gap-[3px] rounded-[5px] p-[5px]";

export const SET_THUMB_BAR = "block h-1 rounded-[2px]";
export const SET_THUMB_BAR_FIRST = "mb-0.5 h-1.5";

export interface ThumbVariant {
  pic: string;
  mini: string;
  bar: string;
}

export const SET_THUMB_VARIANTS: Record<string, ThumbVariant> = {
  dark: {
    pic: "[background:linear-gradient(135deg,#2b2d45,#1b3940)]",
    mini: "[background:#232326]",
    bar: "[background:#4a4a50]",
  },
  light: {
    pic: "[background:linear-gradient(135deg,#cfd3f5,#c5e7ee)]",
    mini: "[background:#fafafa]",
    bar: "[background:#d6d6dc]",
  },
  auto: {
    pic: "[background:linear-gradient(135deg,#cfd3f5_50%,#2b2d45_50%)]",
    mini: "[background:linear-gradient(#fafafa_50%,#232326_50%)]",
    bar: "[background:#8a8a90]",
  },
  glass: {
    pic: "[background:linear-gradient(135deg,#7a5cf0,#2fb4c8)]",
    mini: "[background:rgba(30,30,34,0.55)] [backdrop-filter:blur(4px)]",
    bar: "[background:rgba(255,255,255,0.35)]",
  },
  solid: {
    pic: "[background:linear-gradient(135deg,#7a5cf0,#2fb4c8)]",
    mini: "[background:#232326]",
    bar: "[background:#4a4a50]",
  },
};

/** Search field shared by the settings filter boxes. */
const SET_SEARCH_BASE =
  "flex h-[30px] items-center gap-1.5 rounded-[8px] px-2.5 text-faint-foreground " +
  "transition-shadow focus-within:ring-2 focus-within:ring-primary/40";

export const SET_SEARCH_FIELD =
  `${SET_SEARCH_BASE} mb-3 bg-sunken`;

export const SET_SEARCH_INPUT =
  "min-w-0 flex-1 border-0 bg-transparent text-[13px] text-foreground caret-primary outline-0 placeholder:text-faint-foreground";

/** Alias chip. */
export const SET_ALIAS =
  "inline-flex h-6 cursor-pointer items-center rounded-[6px] border-0 bg-sunken px-2 " +
  `text-[12px] text-foreground [font-family:ui-monospace,'SF_Mono',monospace] ${SET_FOCUS_RING}`;

export const SET_ALIAS_EMPTY =
  "bg-transparent px-2 text-[12px] text-faint-foreground [font-family:inherit] " +
  "hover:bg-sunken hover:text-muted-foreground";

export const SET_ALIAS_INPUT =
  "w-[72px] border-0 bg-transparent text-[12px] text-foreground outline-0 " +
  "[font-family:ui-monospace,'SF_Mono',monospace]";

/** Hotkey chip. */
export const SET_HOTKEY =
  "inline-flex h-[26px] min-w-[26px] cursor-pointer items-center gap-[3px] " +
  `rounded-[6px] border-0 bg-sunken px-1.5 text-foreground hover:bg-border ${SET_FOCUS_RING}`;

export const SET_HOTKEY_KBD =
  "min-w-4 px-[3px] text-center text-[12px] font-medium [font-family:inherit]";

export const SET_HOTKEY_EMPTY =
  "bg-transparent px-2 text-[12px] text-faint-foreground [font-family:inherit] " +
  "hover:bg-sunken hover:text-muted-foreground";

export const SET_HOTKEY_RECORDING =
  `inline-flex h-[26px] cursor-pointer items-center rounded-[6px] border-0 bg-primary/15 px-2 text-[12px] text-foreground [box-shadow:0_0_0_1.5px_var(--c-accent)] ${SET_FOCUS_RING}`;

export const SET_HOTKEY_CONFLICT = "[box-shadow:0_0_0_1px_var(--c-danger)]";

/** Fixed width columns of the command table. */
export const SET_CMD_COLS = "flex shrink-0 items-center gap-1.5";
export const SET_COL_ALIAS = "flex w-[92px] justify-end";
export const SET_COL_HOTKEY = "flex w-[118px] justify-end";

/** Standalone settings window shell. */
export const SET_WINDOW_SHELL =
  "flex h-full w-full flex-col overflow-hidden bg-transparent text-foreground";

/** Two column settings layout: sidebar + content. */
export const SET_WINDOW =
  "grid h-full w-full grid-cols-[200px_minmax(0,1fr)] overflow-hidden bg-transparent " +
  "text-[13px] leading-[1.4] text-foreground";

/** Sidebar. The glass variant is applied from the material state. */
export const SET_SIDE =
  "flex min-h-0 flex-col border-r border-border bg-sunken";
export const SET_SIDE_GLASS =
  "bg-[color-mix(in_srgb,var(--c-sunken)_76%,transparent)]";

/** macOS title bar strip, also used as the Windows resize handle. */
export const SET_DRAG_TOP = "h-11 shrink-0 [-webkit-app-region:drag]";
export const SET_DRAG_TOP_WINDOWS = "h-[14px]";

export const SET_SIDE_SEARCH =
  `${SET_SEARCH_BASE} mx-3 mb-2.5 shrink-0 border border-border/70 bg-elevated/75`;

export const SET_SIDE_SEARCH_INPUT = SET_SEARCH_INPUT;

export const SET_SIDE_SEARCH_KBD =
  "shrink-0 text-[11px] text-faint-foreground [font-family:inherit]";

export const SET_NAV =
  "flex-1 overflow-y-auto px-2.5 pb-3 pt-0.5 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden";

export const SET_NAV_LABEL =
  "flex items-center justify-between px-2 pb-1.5 pt-4 text-[11px] font-semibold text-faint-foreground";

export const SET_NAV_LABEL_BUTTON =
  "inline-flex cursor-pointer items-center justify-center rounded border-0 bg-transparent " +
  `p-0.5 text-faint-foreground hover:bg-elevated hover:text-muted-foreground ${SET_FOCUS_RING}`;

export const SET_NAV_ITEM =
  "flex h-[30px] w-full cursor-pointer items-center gap-[9px] rounded-chip border-0 " +
  `px-2 text-left text-[13px] text-foreground transition-colors ${SET_FOCUS_RING}`;

export const SET_NAV_ITEM_IDLE =
  "bg-transparent hover:bg-elevated/65";

export const SET_NAV_ITEM_ACTIVE =
  "bg-accent hover:bg-accent";

export const SET_NAV_MORE = "text-faint-foreground hover:text-muted-foreground";

export const SET_NAV_BADGE =
  "shrink-0 rounded bg-primary/15 px-1.5 py-0.5 text-[10px] font-medium text-primary";

export const SET_MAIN = "flex min-h-0 min-w-0 flex-col bg-[var(--c-bg)]";

export const SET_TOOLBAR =
  "flex h-[52px] shrink-0 items-center gap-3 px-5 [-webkit-app-region:drag]";

export const SET_TOOLBAR_TITLE = "text-[13px] font-semibold text-foreground";

export const SET_NAV_BUTTONS =
  "flex overflow-hidden rounded-[7px] bg-sunken [-webkit-app-region:no-drag] " +
  "[&>button:first-child]:border-r [&>button:first-child]:border-border";

export const SET_NAV_BUTTON =
  "grid h-[26px] w-7 place-items-center border-0 bg-transparent text-muted-foreground " +
  "hover:not-disabled:bg-border hover:not-disabled:text-foreground " +
  `disabled:cursor-default disabled:text-faint-foreground disabled:opacity-45 ${SET_FOCUS_RING}`;

export const SET_SCROLL =
  "flex-1 overflow-y-auto px-6 pb-10 pt-1 [&::-webkit-scrollbar]:w-2 " +
  "[&::-webkit-scrollbar-thumb]:rounded-full [&::-webkit-scrollbar-thumb]:border-2 " +
  "[&::-webkit-scrollbar-thumb]:border-transparent [&::-webkit-scrollbar-thumb]:bg-border";

export const SET_PAGE = "mx-auto max-w-[530px]";

/** About page block. */
export const SET_ABOUT = "px-0 pb-[18px] pt-6 text-center";
export const SET_APPICON =
  "mx-auto mb-3.5 block size-[84px] select-none rounded-[20px] " +
  "[box-shadow:0_10px_28px_rgba(var(--c-shadow),0.18)]";
export const SET_ABOUT_TITLE = "m-0 text-[20px] font-semibold text-foreground";
export const SET_ABOUT_TEXT = "mb-3.5 mt-1 text-muted-foreground";

/** Column headers of a command table. */
export const SET_LIST_HEAD =
  "flex items-center px-3.5 pb-1.5 text-[11px] font-semibold text-faint-foreground";

/** Theme preview row. */
export const SET_THUMBS = "flex gap-3.5";

/** Icon sized like a settings icon button, used as a static affordance. */
export const SET_ICON_AFFORDANCE =
  "inline-grid size-[26px] shrink-0 place-items-center rounded-[6px] text-muted-foreground hover:bg-sunken";
