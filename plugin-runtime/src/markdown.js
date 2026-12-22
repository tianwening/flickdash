//! Markdown to a whitelist, never to HTML.
//!
//! The front end renders a plugin document as React elements, so the only safe
//! shape to hand over is a tree of *known* blocks. This parser produces that
//! tree and nothing else:
//!
//! * Raw HTML is dropped to text. A `<script>`, an `<img>` or an `<iframe>` in
//!   a document becomes the characters the user can read, never an element.
//! * Links keep `http`, `https`, `mailto` and `tel`. Every other scheme loses
//!   its target and stays as text, so `javascript:` and `data:` cannot reach a
//!   renderer.
//! * Images never carry a URL. A remote source is refused outright; a local one
//!   is only accepted inside the plugin package (see `icons.js`), and the front
//!   end decides whether it can show pixels.
//! * Everything is bounded, because the host rejects a render tree that is too
//!   large (`MAX_NODES`, `MAX_STRING`, `MAX_ARRAY`, `MAX_TREE_BYTES` in
//!   `src-tauri/crates/core/src/tree.rs`). A document that would blow those
//!   limits is cut instead of taking the session down.

import { normalizeIcon } from "./icons.js";

export const MAX_BLOCKS = 40;
export const MAX_INLINE = 120;
//! Items one list may carry. The host caps an array at `MAX_ARRAY` (500), and a
//! document is read, not scrolled, so a shorter list is the honest answer.
export const MAX_LIST_ITEMS = 100;
export const MAX_NESTING = 6;
export const MAX_TEXT = 8000;
//! Characters read from one document.
export const MAX_DOCUMENT = 30_000;
//! Nodes one document may produce. The host rejects a tree above `MAX_NODES`
//! (2000), so a document that would reach it is cut instead of failing the
//! session the user is looking at.
export const MAX_NODES = 800;

const ALLOWED_LINK_SCHEME = /^(?:https?|mailto|tel):/i;
const MAX_HREF = 2000;
const MAX_ALT = 500;

function truncate(value, limit = MAX_TEXT) {
  const string = String(value ?? "");
  return string.length > limit ? `${string.slice(0, limit)}…` : string;
}

//! Counts what one document produced and stops it at the limits above.
function createBudget() {
  return { nodes: 0 };
}

function take(budget, count = 1) {
  budget.nodes += count;
  return budget.nodes <= MAX_NODES;
}

//! Inline runs of one line: text, emphasis, code, links and images.
function inline(source, context, budget, depth = 0) {
  const input = truncate(source);
  const output = [];
  let index = 0;
  let buffer = "";

  const flush = () => {
    if (buffer === "") return;
    if (output.length < MAX_INLINE && take(budget)) output.push({ type: "text", text: buffer });
    buffer = "";
  };
  const push = (node) => {
    flush();
    if (output.length < MAX_INLINE && take(budget)) output.push(node);
  };

  while (index < input.length && output.length < MAX_INLINE && budget.nodes <= MAX_NODES) {
    const rest = input.slice(index);

    const image = /^!\[([^\]]*)\]\(([^)\s]*)(?:\s+"[^"]*")?\)/.exec(rest);
    if (image) {
      push(imageNode(image[1], image[2], context));
      index += image[0].length;
      continue;
    }

    const link = /^\[([^\]]*)\]\(([^)\s]*)(?:\s+"[^"]*")?\)/.exec(rest);
    if (link) {
      push(linkNode(link[1], link[2], context, budget, depth));
      index += link[0].length;
      continue;
    }

    const code = /^(`+)([^]*?)\1/.exec(rest);
    if (code) {
      push({ type: "code", text: truncate(code[2].trim()) });
      index += code[0].length;
      continue;
    }

    const emphasis = /^(\*\*|__|\*|_|~~)([^]+?)\1/.exec(rest);
    if (emphasis && emphasis[2].trim() !== "" && depth < MAX_NESTING) {
      const kind =
        emphasis[1] === "~~" ? "strike" : emphasis[1].length === 2 ? "strong" : "emphasis";
      push({ type: kind, children: inline(emphasis[2], context, budget, depth + 1) });
      index += emphasis[0].length;
      continue;
    }

    // A bare `<tag>` is text. Reading it as a tag would be the whole hole this
    // module exists to close.
    buffer += input[index];
    index += 1;
  }
  flush();
  return output;
}

function linkNode(label, href, context, budget, depth) {
  const target = String(href ?? "").trim();
  const safe = ALLOWED_LINK_SCHEME.test(target);
  const node = { type: "link", children: inline(label, context, budget, depth + 1) };
  // A refused scheme keeps its text: the user still reads the label, and no
  // renderer ever sees the target.
  if (safe) node.href = target.slice(0, MAX_HREF);
  else node.blocked = "refused-scheme";
  return node;
}

function imageNode(alt, source, context) {
  const icon = normalizeIcon(String(source ?? "").trim(), context);
  const node = { type: "image", alt: truncate(alt, MAX_ALT) };
  if (icon?.kind === "asset") {
    node.asset = icon.path;
    if (icon.tint) node.tint = icon.tint;
    if (icon.mask) node.mask = icon.mask;
  } else if (icon?.kind === "symbol") {
    node.symbol = icon.name;
  } else {
    node.blocked = icon?.reason ?? "refused";
  }
  return node;
}

const BLOCK_STOP = /^\s{0,3}(?:#{1,6}\s|>|```|~~~|([-*+]|\d+[.)])\s|(?:-{3,}|\*{3,}|_{3,})\s*$)/;

function blocks(lines, context, budget, depth = 0) {
  const output = [];
  let index = 0;

  while (index < lines.length && output.length < MAX_BLOCKS && budget.nodes <= MAX_NODES) {
    const line = lines[index];

    if (line.trim() === "") {
      index += 1;
      continue;
    }

    const fence = /^\s{0,3}(`{3,}|~{3,})\s*([\w+#.-]{0,32})\s*$/.exec(line);
    if (fence) {
      const closing = new RegExp(`^\\s{0,3}${fence[1][0]}{3,}\\s*$`);
      const body = [];
      index += 1;
      while (index < lines.length && !closing.test(lines[index])) {
        body.push(lines[index]);
        index += 1;
      }
      index += 1;
      const node = { type: "code", text: truncate(body.join("\n")) };
      if (fence[2]) node.lang = fence[2];
      if (take(budget)) output.push(node);
      continue;
    }

    const heading = /^\s{0,3}(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      if (take(budget)) {
        output.push({
          type: "heading",
          level: heading[1].length,
          children: inline(heading[2].trim(), context, budget),
        });
      }
      index += 1;
      continue;
    }

    if (/^\s{0,3}(?:-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
      if (take(budget)) output.push({ type: "divider" });
      index += 1;
      continue;
    }

    if (/^\s{0,3}>/.test(line)) {
      const body = [];
      while (index < lines.length && /^\s{0,3}>/.test(lines[index])) {
        body.push(lines[index].replace(/^\s{0,3}>\s?/, ""));
        index += 1;
      }
      if (take(budget)) {
        output.push({
          type: "quote",
          children:
            depth < MAX_NESTING
              ? blocks(body, context, budget, depth + 1)
              : body.map((entry) => ({ type: "text", text: truncate(entry) })),
        });
      }
      continue;
    }

    const item = /^\s{0,3}([-*+]|\d+[.)])\s+(.*)$/.exec(line);
    if (item) {
      const ordered = /\d/.test(item[1]);
      const items = [];
      while (index < lines.length && items.length < MAX_LIST_ITEMS && budget.nodes <= MAX_NODES) {
        const next = /^\s{0,3}([-*+]|\d+[.)])\s+(.*)$/.exec(lines[index]);
        if (!next || /\d/.test(next[1]) !== ordered) break;
        const children = inline(next[2], context, budget);
        if (take(budget)) items.push({ type: "list-item", children });
        index += 1;
        // An indented continuation belongs to the item above it.
        while (
          index < lines.length &&
          /^\s{2,}\S/.test(lines[index]) &&
          !/^\s{0,3}([-*+]|\d+[.)])\s+/.test(lines[index])
        ) {
          const tail = items[items.length - 1];
          if (tail) tail.children = tail.children.concat(inline(lines[index].trim(), context, budget));
          index += 1;
        }
      }
      if (items.length > 0) output.push({ type: "list", ordered, items });
      continue;
    }

    const paragraph = [];
    while (index < lines.length && lines[index].trim() !== "" && !BLOCK_STOP.test(lines[index])) {
      paragraph.push(lines[index]);
      index += 1;
    }
    if (paragraph.length === 0) {
      // Nothing matched and nothing was consumed: take the line as text so the
      // loop can never spin.
      if (take(budget)) output.push({ type: "paragraph", children: inline(line, context, budget) });
      index += 1;
      continue;
    }
    if (take(budget)) {
      output.push({
        type: "paragraph",
        children: inline(paragraph.join("\n"), context, budget),
      });
    }
  }

  return output;
}

//! One markdown document as a bounded list of whitelist blocks.
export function parseMarkdown(source, context) {
  if (typeof source !== "string" || source === "") return [];
  const body = source.length > MAX_DOCUMENT ? source.slice(0, MAX_DOCUMENT) : source;
  const lines = body.replace(/\r\n?/g, "\n").split("\n").slice(0, MAX_BLOCKS * 8);
  return blocks(lines, context ?? null, createBudget());
}
