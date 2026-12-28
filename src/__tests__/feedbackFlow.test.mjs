import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const launcher = readFileSync(
  new URL("../hooks/useLauncher.ts", import.meta.url),
  "utf8",
);

function between(source, start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from);
  assert.ok(from >= 0 && to > from, `could not locate ${start}`);
  return source.slice(from, to);
}

test("transient action results use the shared toast queue, not footer status", () => {
  for (const key of [
    "launcher.snippetCopied",
    "launcher.snippetExpanded",
    "launcher.clipRestored",
  ]) {
    const escaped = key.replace(/\./g, "\\.");
    assert.doesNotMatch(
      launcher,
      new RegExp(`setStatus\\([^;]*${escaped}`),
      `${key} must not be written to the footer status`,
    );
    assert.match(
      launcher,
      new RegExp(`notify\\(t\\("${escaped}"[^;]*"success"\\)`),
      `${key} must go through notify(..., "success")`,
    );
  }
});

test("action failures go through the shared toast while page loads stay inline", () => {
  const runClip = between(
    launcher,
    "const runClip = useCallback",
    "/** Opens a subview",
  );
  assert.match(
    runClip,
    /action\.op === "list"[\s\S]*setSubviewError\(errorMessage\(error\)\)[\s\S]*notify\(errorMessage\(error\), "error"\)/,
  );

  const restoreClipAt = between(
    launcher,
    "const restoreClipAt = useCallback",
    "const pinClipAt = useCallback",
  );
  assert.doesNotMatch(restoreClipAt, /setSubviewError\(/);
  assert.match(restoreClipAt, /notify\(errorMessage\(error\), "error"\)/);

  const expandSnippetAt = between(
    launcher,
    "const expandSnippetAt = useCallback",
    "const pinSelectedClip = useCallback",
  );
  assert.doesNotMatch(expandSnippetAt, /setSubviewError\(/);
  assert.match(expandSnippetAt, /notify\(errorMessage\(error\), "error"\)/);
});

test("persistent selection status stays in the footer", () => {
  assert.match(
    launcher,
    /setStatus\(row\.isDir \? t\("launcher\.dirPrefix", \{ path: row\.path \}\) : row\.path\)/,
  );
});
