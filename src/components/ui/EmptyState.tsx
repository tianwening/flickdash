import { useId } from "react";
import type { ArtName } from "../icons/Artwork";

export interface EmptyStateProps {
  artwork?: ArtName;
  title: string;
  hint?: string;
  hintRole?: "alert";
}

function EmptyIllustration() {
  const rawId = useId();
  const uid = rawId.replace(/[^a-zA-Z0-9_-]/g, "");
  const glowId = `empty-glow-${uid}`;
  const cardGradId = `empty-card-${uid}`;
  const lensGradId = `empty-lens-${uid}`;
  return (
    <svg
      width="156"
      height="103"
      viewBox="10 14 100 66"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className="text-foreground"
      aria-hidden="true"
    >
      <defs>
        <radialGradient id={glowId} cx="50%" cy="50%" r="50%">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.14" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={cardGradId} x1="22" y1="22" x2="94" y2="74" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.12" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.04" />
        </linearGradient>
        <linearGradient id={lensGradId} x1="56" y1="26" x2="88" y2="62" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.22" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.05" />
        </linearGradient>
      </defs>

      <ellipse cx="60" cy="52" rx="48" ry="30" fill={`url(#${glowId})`} />

      <g transform="rotate(-8 48 54)">
        <rect
          x="22"
          y="30"
          width="54"
          height="38"
          rx="9"
          fill="currentColor"
          fillOpacity="0.04"
          stroke="currentColor"
          strokeOpacity="0.12"
          strokeWidth="1.25"
        />
      </g>

      <rect
        x="26"
        y="26"
        width="64"
        height="46"
        rx="11"
        fill={`url(#${cardGradId})`}
        stroke="currentColor"
        strokeOpacity="0.18"
        strokeWidth="1.25"
      />

      <rect x="35" y="38" width="9" height="9" rx="3" fill="currentColor" fillOpacity="0.14" />
      <rect x="49" y="40" width="24" height="5" rx="2.5" fill="currentColor" fillOpacity="0.14" />
      <rect x="35" y="54" width="9" height="9" rx="3" fill="currentColor" fillOpacity="0.09" />
      <rect x="49" y="56" width="30" height="5" rx="2.5" fill="currentColor" fillOpacity="0.09" />

      <circle
        cx="72"
        cy="42"
        r="15"
        fill={`url(#${lensGradId})`}
        stroke="currentColor"
        strokeOpacity="0.52"
        strokeWidth="2.4"
      />
      <path
        d="M65.5 36.5A8.5 8.5 0 0 1 73 33.2"
        stroke="currentColor"
        strokeOpacity="0.32"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
      <path
        d="M83 53L92 62"
        stroke="currentColor"
        strokeOpacity="0.52"
        strokeWidth="3.2"
        strokeLinecap="round"
      />

      <path
        d="M101 20L102.4 24.1L106.5 25.5L102.4 26.9L101 31L99.6 26.9L95.5 25.5L99.6 24.1L101 20Z"
        fill="currentColor"
        fillOpacity="0.34"
      />
      <path
        d="M18 22L18.9 24.6L21.5 25.5L18.9 26.4L18 29L17.1 26.4L14.5 25.5L17.1 24.6L18 22Z"
        fill="currentColor"
        fillOpacity="0.2"
      />
      <circle cx="96" cy="70" r="1.8" fill="currentColor" fillOpacity="0.18" />
    </svg>
  );
}

export function EmptyState({ title, hint, hintRole }: EmptyStateProps) {
  return (
    <div className="empty min-h-[260px] flex-1 justify-start gap-1.5 pt-14 pb-10">
      <div className="mb-2" aria-hidden="true">
        <EmptyIllustration />
      </div>
      <div className="empty-title text-[15px] tracking-[-0.01em]">{title}</div>
      {hint ? (
        <div className="empty-hint max-w-[320px] leading-relaxed" role={hintRole}>
          {hint}
        </div>
      ) : null}
    </div>
  );
}
