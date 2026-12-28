import { buildPlugin } from "./build.mjs";
import { createPlugin } from "./create.mjs";
import { devPlugin } from "./dev.mjs";
import { packagePlugin } from "./package.mjs";
import { testPlugin } from "./test.mjs";
import { atomicWrite, parseArgs, readJson } from "./util.mjs";
import { generateRegistryKeyPair, signRegistry } from "./sign.mjs";
import { validatePlugin } from "./validate.mjs";

const VERSION = "1.0.0-preview.1";

export const HELP = `@flickdash/cli ${VERSION}

Usage:
  flickdash-plugin create <dir> [--template no-view|list|form] [--id <id>]
                            [--title <title>] [--description <text>]
                            [--author <name>] [--command <name>]
  flickdash-plugin build [dir] [--out-dir dist]
  flickdash-plugin validate [dir] [--out-dir dist]
  flickdash-plugin test [dir] [--out-dir dist]
  flickdash-plugin package [dir] [--out-dir dist] [--release-dir release]
                            [--base-url https://example.invalid/archives/]
  flickdash-plugin dev [dir] [--dev-dir .flickdash/dev] [--once]
                       [--launch --app-dir <flickdash-checkout>]
  flickdash-plugin keygen
  flickdash-plugin sign <registry.json> [--out <path>] [--key-id <id>]
                        (private key from FLICKDASH_REGISTRY_PRIVATE_KEY)

Templates:
  no-view  Command that runs without a view (showHUD)
  list     List view with actions and copy-to-clipboard
  form     Form view with submit and detail result
`;

function out(line) {
  process.stdout.write(`${line}\n`);
}

function fail(lines) {
  for (const line of lines) process.stderr.write(`${line}\n`);
  process.exitCode = 1;
}

export async function main(argv = process.argv.slice(2)) {
  if (argv.length === 0 || argv[0] === "--help" || argv[0] === "-h" || argv[0] === "help") {
    out(HELP);
    return;
  }
  if (argv[0] === "--version" || argv[0] === "-v") {
    out(VERSION);
    return;
  }
  const command = argv[0];
  const { positionals, options } = parseArgs(argv.slice(1));
  const dir = positionals[0] ?? ".";
  const outDir = typeof options["out-dir"] === "string" ? options["out-dir"] : "dist";

  switch (command) {
    case "create": {
      if (!positionals[0]) throw new Error("create needs a destination directory");
      const created = createPlugin(positionals[0], {
        template: typeof options.template === "string" ? options.template : "list",
        id: typeof options.id === "string" ? options.id : undefined,
        title: typeof options.title === "string" ? options.title : undefined,
        description: typeof options.description === "string" ? options.description : undefined,
        author: typeof options.author === "string" ? options.author : undefined,
        command: typeof options.command === "string" ? options.command : undefined,
      });
      out(`created ${created.id} (${created.template}) at ${created.target}`);
      out(`commands: ${created.command}; run: flickdash-plugin dev ${created.target}`);
      return;
    }
    case "build": {
      const built = await buildPlugin(dir, { outDir });
      out(`built ${built.manifest.id}@${built.manifest.version}: ${built.files.join(", ")}`);
      return;
    }
    case "validate": {
      const result = validatePlugin(dir, { outDir });
      if (result.errors.length > 0) {
        fail(result.errors.map((error) => `error: ${error}`));
        return;
      }
      out(
        `valid ${result.manifest.id}@${result.manifest.version}: ` +
          `${result.built.files.length} file(s) in ${outDir}`,
      );
      return;
    }
    case "test": {
      const result = await testPlugin(dir, { outDir });
      if (result.skipped) out("no test files found under tests/");
      if (result.code !== 0) process.exitCode = result.code;
      return;
    }
    case "package": {
      const result = await packagePlugin(dir, {
        outDir,
        releaseDir: typeof options["release-dir"] === "string" ? options["release-dir"] : "release",
        baseUrl:
          typeof options["base-url"] === "string"
            ? options["base-url"]
            : "https://example.invalid/archives/",
      });
      out(`packaged ${result.entry.id}@${result.entry.version}`);
      out(`archive: ${result.archivePath}`);
      out(`sha256: ${result.entry.sha256} (${result.entry.sizeBytes} bytes)`);
      out(`metadata: ${result.metadataPath}`);
      return;
    }
    case "dev": {
      const result = await devPlugin(dir, {
        devDir: typeof options["dev-dir"] === "string" ? options["dev-dir"] : ".flickdash/dev",
        watch: !options.once,
        launch: Boolean(options.launch),
        appDir:
          typeof options["app-dir"] === "string"
            ? options["app-dir"]
            : process.env.FLICKDASH_APP_DIR ?? "",
      });
      if (options.once) out(`dev build ready: ${result.pluginRoot}`);
      return;
    }
    case "keygen": {
      const pair = generateRegistryKeyPair();
      process.stderr.write(
        "Keep FLICKDASH_REGISTRY_PRIVATE_KEY in a secret manager or CI secret; never commit it.\n",
      );
      out(`FLICKDASH_REGISTRY_PUBLIC_KEY=${pair.publicKey}`);
      out(`FLICKDASH_REGISTRY_PRIVATE_KEY=${pair.privateKey}`);
      return;
    }
    case "sign": {
      if (!positionals[0]) throw new Error("sign needs a registry.json path");
      const sourcePath = positionals[0];
      const targetPath = typeof options.out === "string" ? options.out : sourcePath;
      const keyId =
        typeof options["key-id"] === "string"
          ? options["key-id"]
          : (process.env.FLICKDASH_REGISTRY_KEY_ID ?? "");
      const privateKey = process.env.FLICKDASH_REGISTRY_PRIVATE_KEY ?? "";
      if (!privateKey) {
        throw new Error(
          "set FLICKDASH_REGISTRY_PRIVATE_KEY to the base64 32-byte Ed25519 seed before signing",
        );
      }
      const signed = signRegistry(readJson(sourcePath), { privateKey, keyId });
      atomicWrite(targetPath, `${JSON.stringify(signed, null, 2)}\n`);
      out(`signed ${sourcePath} -> ${targetPath} (keyId: ${signed.signature.keyId})`);
      return;
    }
    default:
      throw new Error(`unknown command "${command}"\n\n${HELP}`);
  }
}
