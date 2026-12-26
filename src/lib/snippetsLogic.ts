import type { Snippet } from "../types";

export const PREVIEW_MAX_CHARS = 64;

export interface SnippetRow {
  snippet: Snippet;
  preview: string;
  keywordBadge: string | null;
}

const FLATTEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu;

function stringField(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function previewOf(text: string, maxChars: number): string {
  const source = stringField(text);
  const flat = source.replace(FLATTEN, " ").trim();
  const chars = Array.from(flat);
  const limit = Number.isFinite(maxChars) ? Math.trunc(maxChars) : 0;
  if (limit <= 0 || chars.length <= limit) return flat;
  return `${chars.slice(0, limit - 1).join("")}…`;
}

export function clampSelection(index: number, count: number): number {
  const total = Number.isFinite(count) ? Math.trunc(count) : 0;
  if (total <= 0) return 0;
  const raw = Number(index);
  if (Number.isNaN(raw) || raw <= 0) return 0;
  if (raw >= total) return total - 1;
  return Math.trunc(raw);
}

export function filterSnippets(snippets: Snippet[], query: string): Snippet[] {
  const all = Array.isArray(snippets)
    ? snippets.filter((entry) => entry !== null && entry !== undefined)
    : [];
  const needle = stringField(query).trim().toLowerCase();
  if (needle === "") return all;
  return all.filter((entry) => {
    const name = stringField(entry.name).toLowerCase();
    const keyword = stringField(entry.keyword).toLowerCase();
    const body = stringField(entry.body).toLowerCase();
    return name.includes(needle) || keyword.includes(needle) || body.includes(needle);
  });
}

export function snippetRows(snippets: Snippet[], query: string): SnippetRow[] {
  return filterSnippets(snippets, query).map((snippet) => {
    const keyword = stringField(snippet.keyword).trim();
    return {
      snippet,
      preview: previewOf(stringField(snippet.body), PREVIEW_MAX_CHARS),
      keywordBadge: keyword === "" ? null : keyword,
    };
  });
}
