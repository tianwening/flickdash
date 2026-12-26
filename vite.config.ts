import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/**
 * Node 24 native ESM (used by `node --test`) requires `{ with: { type: "json" } }`
 * on dynamic JSON imports, and Rolldown strips it during `vite build`. In
 * `vite dev`, however, Vite transforms `.json` into a `text/javascript` ES module
 * while leaving `{ with: { type: "json" } }` intact, causing WebKit/WKWebView and
 * Chromium/WebView2 to reject the module on MIME mismatch. Strip the attribute
 * before Vite's import analysis in dev mode so dev matches production.
 */
function stripDevJsonImportAttributes(): Plugin {
  return {
    name: "strip-dev-json-import-attributes",
    apply: "serve",
    enforce: "pre",
    transform(code, id) {
      const normalized = id.replaceAll("\\", "/");
      if (!normalized.includes("/src/locales/") || !code.includes("with")) {
        return null;
      }
      const next = code.replace(
        /import\(\s*(['"][^'"]+\.json(?:\?[^'"]*)?['"])\s*,\s*\{\s*with\s*:\s*\{\s*type\s*:\s*['"]json['"]\s*,?\s*\}\s*,?\s*\}\s*\)/g,
        "import($1)",
      );
      return next === code ? null : { code: next, map: null };
    },
  };
}

export default defineConfig({
  plugins: [stripDevJsonImportAttributes(), react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/plugin-runtime/**"],
    },
  },
  build: {
    target: "es2022",
    sourcemap: false,
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            {
              name: "vendor-react",
              test: /node_modules\/(react|react-dom|scheduler)\//,
              priority: 30,
            },
            {
              name: "vendor-ui",
              test: /node_modules\/(@radix-ui|lucide-react|class-variance-authority|clsx|tailwind-merge)\//,
              priority: 25,
            },
            {
              name: "vendor-tauri",
              test: /node_modules\/@tauri-apps\//,
              priority: 20,
            },
          ],
        },
      },
    },
  },
});
