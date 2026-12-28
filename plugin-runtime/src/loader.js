import { readFileSync } from "node:fs";
import path from "node:path";
import vm from "node:vm";

//! A plugin receives only the explicitly injected modules. The CLI bundles
//! each command as one CommonJS file, so a compiled plugin never needs a Node
//! built-in module. This boundary protects against accidental access; it is
//! not an operating-system sandbox, and only reviewed plugins may run here.
const safeProcess = Object.freeze({
  platform: process.platform,
  arch: process.arch,
  version: process.version,
  versions: Object.freeze({ ...process.versions }),
  env: Object.freeze({}),
  cwd: () => "/",
  release: Object.freeze({ ...process.release }),
  nextTick: (callback, ...args) => queueMicrotask(() => callback(...args)),
  hrtime: process.hrtime.bind(process),
});

function sandboxConsole() {
  const output = (...args) => {
    process.stderr.write(`${args.map((value) => String(value)).join(" ")}\n`);
  };
  return Object.freeze({
    log: output,
    info: output,
    debug: output,
    warn: output,
    error: output,
    trace: output,
  });
}

const safeCrypto = Object.freeze({
  randomUUID: () => globalThis.crypto.randomUUID(),
  getRandomValues: (array) => globalThis.crypto.getRandomValues(array),
});

export function createModuleLoader(entryPath, shims) {
  const cache = new Map();

  const customRequire = (request) => {
    if (Object.prototype.hasOwnProperty.call(shims, request)) {
      return shims[request];
    }
    throw new Error(`error.plugin.module_denied: ${request}`);
  };

  const load = (file) => {
    const resolved = path.resolve(file);
    if (cache.has(resolved)) {
      return cache.get(resolved).exports;
    }
    const module = { exports: {} };
    cache.set(resolved, module);
    const source = readFileSync(resolved, "utf8");
    const wrapped = `(function (exports, require, module, __filename, __dirname) {\n${source}\n});`;
    const sandbox = {
      console: sandboxConsole(),
      process: safeProcess,
      module,
      exports: module.exports,
      require: customRequire,
      __filename: resolved,
      __dirname: path.dirname(resolved),
      setTimeout,
      clearTimeout,
      setInterval,
      clearInterval,
      queueMicrotask,
      structuredClone,
      URL,
      URLSearchParams,
      TextEncoder,
      TextDecoder,
      AbortController,
      AbortSignal,
      crypto: safeCrypto,
      Date,
      performance,
      fetch: undefined,
      WebSocket: undefined,
      XMLHttpRequest: undefined,
    };
    const context = vm.createContext(sandbox, {
      name: `flickdash-plugin:${path.basename(resolved)}`,
      codeGeneration: { strings: false, wasm: false },
    });
    const factory = vm.runInContext(wrapped, context, { filename: resolved });
    factory(module.exports, customRequire, module, resolved, path.dirname(resolved));
    return module.exports;
  };

  return { load, require: customRequire };
}
