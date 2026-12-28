import type { FileKindFilter, FileKindId } from "../../lib/fileSearchLogic";
import { FilterGlyph, type FilterGlyphName } from "./FilterGlyphs";

const kindIcons = {
  all: "all",
  dir: "folder",
  code: "code",
  text: "text",
  document: "document",
  image: "image",
  video: "video",
  audio: "audio",
  archive: "archive",
  file: "file",
  font: "font",
  diskImage: "diskImage",
  executable: "executable",
} satisfies Record<FileKindFilter | FileKindId, FilterGlyphName>;

export function FileKindIcon({
  kind,
  size,
  className,
}: {
  kind: FileKindFilter | FileKindId;
  size?: number;
  className?: string;
}) {
  return <FilterGlyph name={kindIcons[kind]} size={size} className={className} />;
}
