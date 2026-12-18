import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import path from "node:path";
import vm from "node:vm";

export function createModuleLoader(entryPath, shims) {
  const baseRequire = createRequire(entryPath);
  const cache = new Map();

  const customRequire = (request) => {
    if (Object.prototype.hasOwnProperty.call(shims, request)) {
      return shims[request];
    }
    return baseRequire(request);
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
    const factory = vm.runInThisContext(wrapped, { filename: resolved });
    factory(module.exports, customRequire, module, resolved, path.dirname(resolved));
    return module.exports;
  };

  return { load, require: customRequire };
}
