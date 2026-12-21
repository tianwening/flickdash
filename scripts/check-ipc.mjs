#!/usr/bin/env node
/**
 * Keeps the three sides of the IPC surface in step:
 *
 *   1. the command names `src/ipc.ts` passes to `invoke`;
 *   2. the commands `src-tauri/src/lib.rs` registers in `generate_handler!`;
 *   3. the types `src/ipc.ts` imports from `src/types.ts`.
 *
 * A command the frontend calls but the backend never registered is a hard
 * failure: it can only blow up at runtime. A command that is registered and
 * never called is only a warning, because some commands exist for the
 * self-test or for internal use.
 *
 * Tauri accepts both the Rust `snake_case` name and its `camelCase` form, so
 * a pair counts as matched when either spelling agrees.
 *
 * Usage:
 *   node scripts/check-ipc.mjs               grade the real sources
 *   node scripts/check-ipc.mjs --self-test   also prove that a drift is caught
 *   node scripts/check-ipc.mjs --json        machine readable report
 *   node scripts/check-ipc.mjs --ipc <file>  grade a copy instead of src/ipc.ts
 */

import { readFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);
const flag = (name) => argv.includes(name);

// The three files are fixed, but can be pointed elsewhere so a drift can be
// rehearsed against a copy instead of against the working tree.
const option = (name, fallback) => {
  const index = argv.indexOf(name);
  return index !== -1 && argv[index + 1] ? resolve(process.cwd(), argv[index + 1]) : fallback;
};

const IPC = option("--ipc", resolve(repoRoot, "src/ipc.ts"));
const LIB = option("--lib", resolve(repoRoot, "src-tauri/src/lib.rs"));
const TYPES = option("--types", resolve(repoRoot, "src/types.ts"));

const rel = (path) => relative(repoRoot, path) || path;

/* -------------------------------------------------------------- naming */

const snakeToCamel = (name) => name.replace(/_([a-z0-9])/g, (_, char) => char.toUpperCase());
const camelToSnake = (name) => name.replace(/[A-Z]/g, (char) => `_${char.toLowerCase()}`);

/** All spellings Tauri accepts for one command name. */
function spellings(name) {
  const forms = new Set([name]);
  forms.add(snakeToCamel(name));
  forms.add(camelToSnake(name));
  forms.add(snakeToCamel(camelToSnake(name)));
  return forms;
}

const sharesSpelling = (left, right) => {
  for (const form of spellings(left)) {
    if (spellings(right).has(form)) return true;
  }
  return false;
};

/* ------------------------------------------------------------- sources */

const ipcSource = readFileSync(IPC, "utf8");
const libSource = readFileSync(LIB, "utf8");
const typesSource = readFileSync(TYPES, "utf8");

/**
 * `invoke<T>("name"` and `invoke("name"`. The generic argument comes first in
 * every call of this file, so the name is always the first string literal.
 */
function invokedCommands(source) {
  const commands = [];
  const pattern = /\binvoke\s*(?:<[^;]*?>)?\s*\(\s*"([^"]+)"/gs;
  let match;
  while ((match = pattern.exec(source)) !== null) {
    const line = source.slice(0, match.index).split("\n").length;
    commands.push({ name: match[1], line });
  }
  return commands;
}

/** The `commands::xxx` entries inside the single `generate_handler!` call. */
function registeredCommands(source) {
  const start = source.indexOf("generate_handler!");
  if (start === -1) throw new Error(`${LIB}: generate_handler! not found`);
  const open = source.indexOf("[", start);
  const close = source.indexOf("]", open);
  if (open === -1 || close === -1) throw new Error(`${LIB}: generate_handler! has no list`);
  const body = source.slice(open + 1, close);
  const commands = [];
  const pattern = /\b\w+\s*::\s*([A-Za-z_][A-Za-z0-9_]*)/g;
  let match;
  while ((match = pattern.exec(body)) !== null) {
    commands.push({
      name: match[1],
      line: source.slice(0, open + 1 + match.index).split("\n").length,
    });
  }
  if (commands.length === 0) throw new Error(`${LIB}: generate_handler! registers nothing`);
  return commands;
}

/** Names inside the `import type { ... } from "./types"` clause of ipc.ts. */
function importedTypes(source) {
  const pattern = /import\s+type\s*\{([^}]*)\}\s*from\s*"\.\/types"/g;
  const names = [];
  let match;
  while ((match = pattern.exec(source)) !== null) {
    for (const entry of match[1].split(",")) {
      const name = entry.trim().split(/\s+as\s+/)[0].trim();
      if (name) names.push(name);
    }
  }
  return names;
}

/** Every exported type, interface, const or function of types.ts. */
function exportedTypes(source) {
  const names = new Set();
  const pattern = /export\s+(?:declare\s+)?(?:type|interface|const|let|function|enum|class)\s+([A-Za-z_$][\w$]*)/g;
  let match;
  while ((match = pattern.exec(source)) !== null) names.add(match[1]);
  for (const entry of source.matchAll(/export\s*\{([^}]*)\}/g)) {
    for (const name of entry[1].split(",")) {
      const trimmed = name.trim().split(/\s+as\s+/).pop().trim();
      if (trimmed) names.add(trimmed);
    }
  }
  return names;
}

/* ------------------------------------------------------------- compare */

function compare({ invoked, registered, importedTypes: imported, exports }) {
  const errors = [];
  const warnings = [];

  const registeredNames = new Set(registered.map((entry) => entry.name));
  for (const call of invoked) {
    const match = registered.find((entry) => sharesSpelling(entry.name, call.name));
    if (!match) {
      errors.push(
        `${rel(IPC)}:${call.line} invokes "${call.name}", which is not in generate_handler!`,
      );
    }
  }

  for (const entry of registered) {
    const used = invoked.some((call) => sharesSpelling(call.name, entry.name));
    if (!used) {
      warnings.push(
        `${rel(LIB)}:${entry.line} registers "${entry.name}", which the frontend never invokes`,
      );
    }
  }

  const duplicates = invoked
    .map((call) => call.name)
    .filter((name, index, all) => all.indexOf(name) !== index);
  for (const name of new Set(duplicates)) {
    warnings.push(`${rel(IPC)} invokes "${name}" more than once`);
  }

  const duplicateRegistrations = registered
    .map((entry) => entry.name)
    .filter((name, index, all) => all.indexOf(name) !== index);
  for (const name of new Set(duplicateRegistrations)) {
    errors.push(`${rel(LIB)} registers "${name}" more than once`);
  }

  for (const name of imported) {
    if (!exports.has(name)) {
      errors.push(`${rel(IPC)} imports type "${name}", which ${rel(TYPES)} does not export`);
    }
  }

  return { errors, warnings };
}

const invoked = invokedCommands(ipcSource);
const registered = registeredCommands(libSource);
const imported = importedTypes(ipcSource);
const exportsOfTypes = exportedTypes(typesSource);

/* ------------------------------------------------------------ reporting */

const summary = {
  invokedCommands: [...new Set(invoked.map((entry) => entry.name))].sort(),
  registeredCommands: registered.map((entry) => entry.name).sort(),
  importedTypes: imported,
  exportedTypes: [...exportsOfTypes].sort(),
};

const report = compare({
  invoked,
  registered,
  importedTypes: imported,
  exports: exportsOfTypes,
});

// The check has to fail when a side drifts. `--self-test` proves that on the
// data it just read, without touching any file on disk.
let selfTest = null;
if (flag("--self-test")) {
  const cases = [
    {
      name: "an unknown command name in ipc.ts",
      mutate: () =>
        compare({
          invoked: [...invoked, { name: "definitely_not_a_command", line: 0 }],
          registered,
          importedTypes: imported,
          exports: exportsOfTypes,
        }),
    },
    {
      name: "a dropped registration in lib.rs",
      mutate: () =>
        compare({
          invoked,
          registered: registered.slice(1),
          importedTypes: imported,
          exports: exportsOfTypes,
        }),
    },
    {
      name: "an import of a type that types.ts does not export",
      mutate: () =>
        compare({
          invoked,
          registered,
          importedTypes: [...imported, "NoSuchType"],
          exports: exportsOfTypes,
        }),
    },
    {
      name: "a command registered twice",
      mutate: () =>
        compare({
          invoked,
          registered: [...registered, registered[0]],
          importedTypes: imported,
          exports: exportsOfTypes,
        }),
    },
    {
      name: "camelCase and snake_case spellings still match",
      mutate: () => {
        const camel = invoked.map((call) => ({ ...call, name: snakeToCamel(call.name) }));
        const result = compare({
          invoked: camel,
          registered,
          importedTypes: imported,
          exports: exportsOfTypes,
        });
        return { ...result, expectNoError: true };
      },
    },
  ];

  selfTest = cases.map((testCase) => {
    const result = testCase.mutate();
    const expectedErrors = result.expectNoError ? 0 : 1;
    const ok =
      expectedErrors === 0
        ? result.errors.length === 0
        : result.errors.length >= expectedErrors;
    return { name: testCase.name, ok, errors: result.errors };
  });
}

if (flag("--json")) {
  process.stdout.write(`${JSON.stringify({ summary, report, selfTest }, null, 2)}\n`);
} else {
  console.log("ipc surface check");
  console.log(
    `  ${summary.invokedCommands.length} invoked command(s), ` +
      `${summary.registeredCommands.length} registered command(s), ` +
      `${summary.importedTypes.length} imported type(s)`,
  );
  for (const warning of report.warnings) console.log(`  WARN  ${warning}`);
  for (const error of report.errors) console.log(`  ERROR ${error}`);
  if (report.errors.length === 0 && report.warnings.length === 0) {
    console.log("  every invoked command is registered and every imported type exists");
  }
  if (selfTest) {
    console.log("  self-test:");
    for (const entry of selfTest) {
      console.log(`    ${entry.ok ? "ok  " : "FAIL"}  ${entry.name}`);
      if (!entry.ok && entry.errors.length > 0) {
        for (const error of entry.errors.slice(0, 2)) console.log(`          ${error}`);
      }
    }
  }
}

const selfTestFailed = selfTest ? selfTest.some((entry) => !entry.ok) : false;
process.exit(report.errors.length > 0 || selfTestFailed ? 1 : 0);
