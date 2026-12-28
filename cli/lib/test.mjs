import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { buildPlugin } from "./build.mjs";
import { collectFiles } from "./util.mjs";

const TEST_FILE = /\.test\.(?:mjs|cjs|js)$/;

export async function testPlugin(dir = ".", { outDir = "dist" } = {}) {
  const built = await buildPlugin(dir, { outDir });
  const testsRoot = path.join(built.projectRoot, "tests");
  const files = fs.existsSync(testsRoot) && fs.statSync(testsRoot).isDirectory()
    ? collectFiles(testsRoot).filter((file) => TEST_FILE.test(file))
    : [];
  if (files.length === 0) {
    return { code: 0, files: [], skipped: true, projectRoot: built.projectRoot };
  }
  const relative = files.map((file) => path.relative(built.projectRoot, file));
  const code = await new Promise((resolve, reject) => {
    const env = { ...process.env };
    delete env.NODE_TEST_CONTEXT;
    const child = spawn(
      process.execPath,
      ["--test", "--test-concurrency=1", ...relative],
      { cwd: built.projectRoot, env, stdio: "inherit" },
    );
    child.on("error", reject);
    child.on("exit", (status) => resolve(status ?? 1));
  });
  return { code, files: relative, skipped: false, projectRoot: built.projectRoot };
}
