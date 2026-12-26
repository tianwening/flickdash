import { Artwork, builtinArt, type ArtName } from "./Artwork";

export type BuiltinIconName = ArtName;

export function BuiltinIcon({
  name,
  size = 24,
  className,
}: {
  name: BuiltinIconName;
  size?: number;
  className?: string;
}) {
  return <Artwork name={name} size={size} className={className} />;
}

export const builtinIconName = builtinArt;
