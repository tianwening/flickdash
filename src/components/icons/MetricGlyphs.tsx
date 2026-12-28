interface GlyphProps {
  size?: number;
  className?: string;
}

const base = {
  fill: "none",
  "aria-hidden": true,
  strokeLinecap: "round",
  strokeLinejoin: "round",
} as const;

/** A processor die: pin teeth around a rounded square with a solid core. */
export function CpuGlyph({ size = 14, className }: GlyphProps) {
  return (
    <svg
      {...base}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      className={"block shrink-0 " + (className ?? "")}
    >
      <path
        d="M6 1.4v2M10 1.4v2M6 12.6v2M10 12.6v2M1.4 6h2M1.4 10h2M12.6 6h2M12.6 10h2"
        stroke="currentColor"
        strokeWidth="1.5"
      />
      <rect
        x="3.6"
        y="3.6"
        width="8.8"
        height="8.8"
        rx="2.3"
        stroke="currentColor"
        strokeWidth="1.5"
      />
      <rect x="6.1" y="6.1" width="3.8" height="3.8" rx="1" fill="currentColor" />
    </svg>
  );
}

/** A memory module: a horizontal body with an inner chip and contact teeth. */
export function MemoryGlyph({ size = 14, className }: GlyphProps) {
  return (
    <svg
      {...base}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      className={"block shrink-0 " + (className ?? "")}
    >
      <rect
        x="1.6"
        y="3.2"
        width="12.8"
        height="7.2"
        rx="2"
        stroke="currentColor"
        strokeWidth="1.5"
      />
      <rect x="4.1" y="5.4" width="4.4" height="2.8" rx="0.9" fill="currentColor" />
      <circle cx="11.4" cy="6.8" r="1.15" fill="currentColor" />
      <path
        d="M4 10.4v3.2M8 10.4v3.2M12 10.4v3.2"
        stroke="currentColor"
        strokeWidth="1.5"
      />
    </svg>
  );
}

/** A disk drive: a rounded body with a label slot and a status light. */
export function DiskGlyph({ size = 14, className }: GlyphProps) {
  return (
    <svg
      {...base}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      className={"block shrink-0 " + (className ?? "")}
    >
      <rect
        x="1.6"
        y="4"
        width="12.8"
        height="8"
        rx="2.2"
        stroke="currentColor"
        strokeWidth="1.5"
      />
      <path d="M4.3 8h4.3" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="11.4" cy="8" r="1.15" fill="currentColor" />
    </svg>
  );
}
