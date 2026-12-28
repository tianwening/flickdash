import type { ReactNode } from "react";
import { themePreviewColors, type ThemePreviewColors } from "../../settings/themePreview";
import type { DarkThemePreset, LightThemePreset } from "../../settings/themes";
import { ThumbOption } from "./Controls";

const fade = (color: string, percent: number) =>
  `color-mix(in srgb, ${color} ${percent}%, transparent)`;
const tint = (color: string, percent: number, base: string) =>
  `color-mix(in srgb, ${color} ${percent}%, ${base})`;

const MATERIAL_BACKDROP = [
  "radial-gradient(105% 130% at 10% 4%, color-mix(in srgb, var(--c-accent) 68%, transparent), transparent 58%)",
  "radial-gradient(95% 115% at 96% 88%, color-mix(in srgb, var(--c-warning) 62%, transparent), transparent 60%)",
  "radial-gradient(75% 85% at 84% 6%, color-mix(in srgb, var(--c-success) 45%, transparent), transparent 64%)",
  "var(--c-bg)",
].join(", ");

function MiniWindow({ colors }: { colors: ThemePreviewColors }) {
  return (
    <span
      className="flex min-w-0 flex-1 flex-col gap-[3px] rounded-[5px] px-[5px] py-[4px]"
      style={{
        background: colors.elevated,
        boxShadow: `0 2px 6px rgba(0,0,0,0.16), 0 0 0 0.5px ${fade(colors.text, 12)}`,
      }}
    >
      <span
        className="block h-[6px] shrink-0 rounded-[3px]"
        style={{
          background: tint(colors.text, 8, colors.elevated),
          boxShadow: `inset 0 0 0 0.5px ${fade(colors.text, 12)}`,
        }}
      />
      <span
        className="flex h-[8px] items-center rounded-[3px] px-[3px]"
        style={{ background: tint(colors.accent, 20, colors.elevated) }}
      >
        <i
          className="block h-[2.5px] w-[52%] rounded-[2px]"
          style={{ background: tint(colors.accent, 72, colors.elevated) }}
        />
      </span>
      {["70%", "44%"].map((width) => (
        <span key={width} className="flex h-[4px] items-center px-px">
          <i
            className="block h-[2.5px] rounded-[2px] opacity-85"
            style={{ width, background: tint(colors.text, 24, colors.elevated) }}
          />
        </span>
      ))}
    </span>
  );
}

function ThemeThumb({
  kind,
  selected,
  label,
  lightPreset,
  darkPreset,
  onClick,
}: {
  kind: "auto" | "light" | "dark";
  selected: boolean;
  label: string;
  lightPreset: LightThemePreset;
  darkPreset: DarkThemePreset;
  onClick: () => void;
}) {
  const light = themePreviewColors("light", lightPreset);
  const dark = themePreviewColors("dark", darkPreset);
  let preview: ReactNode;
  if (kind === "auto") {
    preview = (
      <>
        <span
          className="absolute inset-0"
          style={{ background: `linear-gradient(90deg, ${light.bg} 50%, ${dark.bg} 50%)` }}
        />
        <span className="absolute left-[7px] top-[9px] flex h-[28px] w-[43px]">
          <MiniWindow colors={light} />
        </span>
        <span className="absolute bottom-[8px] right-[7px] flex h-[28px] w-[43px]">
          <MiniWindow colors={dark} />
        </span>
      </>
    );
  } else {
    const colors = kind === "light" ? light : dark;
    preview = (
      <>
        <span
          className="absolute inset-0"
          style={{
            background: `radial-gradient(circle at 82% 8%, ${fade(colors.accent, 26)}, transparent 58%), ${colors.bg}`,
          }}
        />
        <span className="absolute inset-[7px] flex">
          <MiniWindow colors={colors} />
        </span>
      </>
    );
  }
  return (
    <ThumbOption selected={selected} label={label} onClick={onClick}>
      {preview}
    </ThumbOption>
  );
}

function MaterialWindow({ kind }: { kind: "glass" | "solid" }) {
  const glass = kind === "glass";
  const panelStyle = glass
    ? {
        background: "color-mix(in srgb, var(--c-elevated) 40%, transparent)",
        backdropFilter: "blur(4px) saturate(1.35)",
        boxShadow:
          "0 2px 8px rgba(0,0,0,0.12), inset 0 0 0 0.75px color-mix(in srgb, var(--c-text) 26%, transparent)",
      }
    : {
        background: "var(--c-elevated)",
        boxShadow: "0 2px 7px rgba(0,0,0,0.18), 0 0 0 0.5px var(--c-border)",
      };
  const searchStyle = glass
    ? {
        background: "color-mix(in srgb, var(--c-text) 14%, transparent)",
        boxShadow: "inset 0 0 0 0.5px color-mix(in srgb, var(--c-elevated) 24%, transparent)",
      }
    : {
        background: "color-mix(in srgb, var(--c-text) 8%, var(--c-elevated))",
        boxShadow: "inset 0 0 0 0.5px color-mix(in srgb, var(--c-text) 12%, transparent)",
      };
  const selectedStyle = glass
    ? { background: "color-mix(in srgb, var(--c-accent) 34%, transparent)" }
    : { background: "color-mix(in srgb, var(--c-accent) 18%, var(--c-elevated))" };
  const selectedBarStyle = glass
    ? { background: "color-mix(in srgb, var(--c-accent) 82%, transparent)" }
    : { background: "color-mix(in srgb, var(--c-accent) 72%, var(--c-elevated))" };
  const barStyle = {
    background: glass
      ? "color-mix(in srgb, var(--c-text) 30%, transparent)"
      : "color-mix(in srgb, var(--c-text) 24%, var(--c-elevated))",
  };
  return (
    <span
      className="flex min-w-0 flex-1 flex-col gap-[3px] rounded-[5px] px-[5px] py-[4px]"
      style={panelStyle}
    >
      <span className="block h-[6px] shrink-0 rounded-[3px]" style={searchStyle} />
      <span className="flex h-[8px] items-center rounded-[3px] px-[3px]" style={selectedStyle}>
        <i className="block h-[2.5px] w-[52%] rounded-[2px]" style={selectedBarStyle} />
      </span>
      {["70%", "44%"].map((width) => (
        <span key={width} className="flex h-[4px] items-center px-px">
          <i
            className="block h-[2.5px] rounded-[2px] opacity-85"
            style={{ width, ...barStyle }}
          />
        </span>
      ))}
    </span>
  );
}

function MaterialThumb({
  kind,
  selected,
  label,
  onClick,
}: {
  kind: "glass" | "solid";
  selected: boolean;
  label: string;
  onClick: () => void;
}) {
  return (
    <ThumbOption selected={selected} label={label} onClick={onClick}>
      <span className="absolute inset-0" style={{ background: MATERIAL_BACKDROP }} />
      <span className="absolute inset-[7px] flex">
        <MaterialWindow kind={kind} />
      </span>
    </ThumbOption>
  );
}

export function ThemeSwatch({ swatch, accent }: { swatch: string; accent: string }) {
  return (
    <span
      className="relative flex size-3.5 items-center justify-center rounded-full border border-foreground/15"
      style={{ backgroundColor: swatch }}
    >
      <span className="size-1.5 rounded-full" style={{ backgroundColor: accent }} />
    </span>
  );
}

export { ThemeThumb, MaterialThumb };
