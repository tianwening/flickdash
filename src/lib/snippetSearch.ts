//! The text snippets that answer a search in the main search field.
//!
//! A snippet is a named piece of text with a keyword. In the snippet page
//! the keyword is searched by hand; in the main search field the keyword is
//! what the user types, so a snippet has to show up among the applications
//! and the commands when the query names it.
//!
//! The rules live here, away from React: the hook only hands the state to
//! these functions and applies what they return. The body of a snippet is
//! never part of a result row — only its name and its keyword are, so the
//! text the user stored does not leak into the result list.

import type { SearchResult, Snippet } from "../types";

/** The prefix of the id of a snippet row. */
export const SNIPPET_RESULT_PREFIX = "snippet:";

/** How well a snippet answers the query. */
export type SnippetMatch = "keyword" | "keyword-prefix" | "name";

export interface SnippetHit {
  snippet: Snippet;
  /** How the snippet matched. */
  match: SnippetMatch;
}

function stringField(value: unknown): string {
  return typeof value === "string" ? value : "";
}

/** The id of the row of a snippet. It is stable for the life of the snippet. */
export function snippetResultId(snippet: Snippet, index: number): string {
  const id = stringField(snippet?.id).trim();
  return `${SNIPPET_RESULT_PREFIX}${id === "" ? `index-${index}` : id}`;
}

/** True when the id belongs to a snippet row. */
export function isSnippetResultId(id: string): boolean {
  return typeof id === "string" && id.startsWith(SNIPPET_RESULT_PREFIX);
}

/**
 * The snippets that answer the query.
 *
 * Only the name and the keyword are compared. The body is left out on
 * purpose: the body is the text the user stores, and a search field that
 * reports a hit on a body would tell the world that the text is there.
 */
export function matchSnippets(snippets: readonly Snippet[], query: string): SnippetHit[] {
  const list = Array.isArray(snippets)
    ? snippets.filter((entry) => entry !== null && entry !== undefined)
    : [];
  const needle = stringField(query).trim().toLowerCase();
  if (needle === "") return [];
  const hits: SnippetHit[] = [];
  list.forEach((snippet) => {
    const keyword = stringField(snippet.keyword).trim().toLowerCase();
    const name = stringField(snippet.name).trim().toLowerCase();
    if (keyword === "" && name === "") return;
    if (keyword === needle) {
      hits.push({ snippet, match: "keyword" });
      return;
    }
    if (keyword.startsWith(needle)) {
      hits.push({ snippet, match: "keyword-prefix" });
      return;
    }
    if (name.includes(needle)) {
      hits.push({ snippet, match: "name" });
    }
  });
  return hits;
}

/**
 * The snippet a query triggers, or null.
 *
 * A trigger fires on the whole keyword and on nothing shorter: a word that
 * is still being typed must not expand, or the field would swallow the rest
 * of the word while the user is writing it. The case does not matter —
 * `;SIG` and `;sig` are the same trigger.
 */
export function exactSnippetTrigger(
  snippets: readonly Snippet[],
  query: string,
): Snippet | null {
  const list = Array.isArray(snippets)
    ? snippets.filter((entry) => entry !== null && entry !== undefined)
    : [];
  const needle = stringField(query).trim().toLowerCase();
  if (needle === "") return null;
  for (const snippet of list) {
    const keyword = stringField(snippet.keyword).trim().toLowerCase();
    if (keyword === "") continue;
    if (keyword === needle) return snippet;
  }
  return null;
}

/**
 * Where the caret belongs in a text, as an offset a text field understands.
 *
 * The backend counts characters, a text field counts UTF-16 units, so an
 * emoji in front of the caret shifts the offset. The offset is counted over
 * the characters in front of the caret, never over bytes.
 */
export function caretOffset(text: string, cursor: number | null): number {
  const characters = Array.from(stringField(text));
  const position =
    typeof cursor === "number" && Number.isFinite(cursor) ? Math.trunc(cursor) : characters.length;
  const clamped = Math.max(0, Math.min(position, characters.length));
  return characters.slice(0, clamped).join("").length;
}

/** The row a snippet answers a search with. */
export function snippetResult(snippet: Snippet, index: number): SearchResult {
  const keyword = stringField(snippet.keyword).trim();
  const name = stringField(snippet.name).trim();
  return {
    id: snippetResultId(snippet, index),
    kind: "snippet",
    // The name is the title of the row, the keyword the subtitle, so the
    // user sees what the snippet is called and what it answers to.
    title: name === "" ? keyword : name,
    subtitle: keyword === "" ? null : keyword,
    positions: [],
  };
}

/**
 * The results of the main search field, with the snippets that answer the
 * query mixed in.
 *
 * A snippet whose keyword is exactly the query comes first: the user asked
 * for it by name, so it is the answer. Every other snippet is a hit the user
 * did not ask for, and it stays behind the rows of the backend, so the
 * order of the applications and the commands is not changed by a snippet.
 */
export function mergeSnippetResults(
  base: readonly SearchResult[],
  snippets: readonly Snippet[],
  query: string,
): SearchResult[] {
  const rows = Array.isArray(base) ? [...base] : [];
  const hits = matchSnippets(snippets, query);
  if (hits.length === 0) return rows;
  const exact = hits.filter((hit) => hit.match === "keyword");
  const rest = hits.filter((hit) => hit.match !== "keyword");
  const exactRows = exact.map((hit, index) => snippetResult(hit.snippet, index));
  const restRows = rest.map((hit, index) => snippetResult(hit.snippet, exact.length + index));
  return [...exactRows, ...rows, ...restRows];
}
