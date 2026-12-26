import { Artwork } from "./Artwork";

export function isWindowLayoutCommandId(raw: string): boolean {
  return /^(?:layout:)?window\./.test(raw);
}

export function WindowLayoutGlyph({
  commandId,
  size = 24,
  className,
}: {
  commandId: string;
  size?: number;
  className?: string;
}) {
  return <Artwork name="layout" layoutId={commandId} size={size} className={className} />;
}
