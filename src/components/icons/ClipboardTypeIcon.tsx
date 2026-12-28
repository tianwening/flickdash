import type { ClipboardTypeFilter } from "../../lib/clipboardLogic";
import { FilterGlyph, type FilterGlyphName } from "./FilterGlyphs";

const typeIcons = {
  all: "all",
  text: "text",
  link: "link",
  email: "email",
  code: "code",
  color: "color",
  file: "file",
  image: "image",
} satisfies Record<ClipboardTypeFilter, FilterGlyphName>;

export function ClipboardTypeIcon({ type }: { type: ClipboardTypeFilter }) {
  return <FilterGlyph name={typeIcons[type]} />;
}
