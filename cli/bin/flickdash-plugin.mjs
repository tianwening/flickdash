#!/usr/bin/env node
import { main } from "../lib/main.mjs";

try {
  await main(process.argv.slice(2));
} catch (error) {
  const message = error instanceof Error ? error.message : String(error);
  process.stderr.write(`flickdash-plugin: ${message}\n`);
  process.exitCode = 1;
}
