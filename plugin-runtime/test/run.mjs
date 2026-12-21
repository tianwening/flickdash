//! Entry point that makes `node --test plugin-runtime/test/` work.
//!
//! Node 20 expanded a directory argument into the test files inside it; Node 22
//! and later treat every positional as a glob, so a bare directory resolves to
//! the directory itself and is then run as a module, which fails with
//! "Cannot find module". A directory is only loadable when it has a
//! `package.json` with a `main`, which is what `test/package.json` provides.
//!
//! Every `*.test.mjs` next to this file is imported, so a test file added later
//! is picked up without touching this list.

import { readdirSync } from "node:fs";
import { statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// When a broader run (a bare `node --test` from the repository root) collects
// this file as one of its test files, every `*.test.mjs` is collected next to it
// anyway, so importing them here would run the whole suite twice. Only act when
// the loader reached this file by resolving the *directory*, which is the case
// this file exists for.
const invoked = process.argv[1] ?? "";
const isDirectoryEntry = invoked !== "" && statSync(invoked, { throwIfNoEntry: false })?.isDirectory();

const here = path.dirname(fileURLToPath(import.meta.url));
const files = isDirectoryEntry
  ? readdirSync(here)
      .filter((name) => name.endsWith(".test.mjs"))
      .sort()
  : [];

for (const name of files) {
  await import(pathToFileURL(path.join(here, name)).href);
}
