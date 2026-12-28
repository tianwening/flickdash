import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { buildPlugin } from "../lib/build.mjs";
import { createPlugin } from "../lib/create.mjs";
import { devPlugin } from "../lib/dev.mjs";
import { packagePlugin } from "../lib/package.mjs";
import {
  canonicalJsonText,
  generateRegistryKeyPair,
  registryPublicKeyFromSeed,
  registrySigningPayload,
  signRegistry,
} from "../lib/sign.mjs";
import { testPlugin } from "../lib/test.mjs";
import { validatePlugin } from "../lib/validate.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const cliBin = path.join(repoRoot, "cli/bin/flickdash-plugin.mjs");
const tempRoot = path.join(repoRoot, "src-tauri/target/cli-tests");

function workspace(name) {
  fs.mkdirSync(tempRoot, { recursive: true });
  return fs.mkdtempSync(path.join(tempRoot, `${name}-`));
}

function zipEntries(buffer) {
  const names = [];
  let offset = 0;
  while (offset + 30 <= buffer.length) {
    if (buffer.readUInt32LE(offset) !== 0x04034b50) break;
    const compressed = buffer.readUInt32LE(offset + 18);
    const nameLength = buffer.readUInt16LE(offset + 26);
    const extraLength = buffer.readUInt16LE(offset + 28);
    names.push(buffer.subarray(offset + 30, offset + 30 + nameLength).toString("utf8"));
    offset += 30 + nameLength + extraLength + compressed;
  }
  return names.sort();
}

test("creates, builds, validates and tests all three plugin templates", async () => {
  for (const template of ["no-view", "list", "form"]) {
    const root = workspace(`template-${template}`);
    const destination = path.join(root, `sample-${template}`);
    const created = createPlugin(destination, {
      template,
      id: `sample-${template}`,
      title: `Sample ${template}`,
      author: "Fixture Author",
      command: template === "no-view" ? "run" : template,
    });
    assert.equal(created.template, template);
    assert.ok(fs.existsSync(path.join(destination, "types/flickdash-api.d.ts")));

    const built = await buildPlugin(destination);
    assert.equal(built.manifest.sdk, "@flickdash/api");
    assert.deepEqual(built.manifest.permissions, template === "no-view" ? [] : ["clipboard.write"]);
    assert.deepEqual(built.manifest.network, []);
    assert.ok(built.files.every((file) => file.endsWith(".js")));
    for (const file of built.files) {
      const source = fs.readFileSync(path.join(destination, file), "utf8");
      assert.match(source, /require\(["']@flickdash\/api["']\)/);
      if (template !== "no-view") {
        assert.match(source, /require\(["']react\/jsx-runtime["']\)/);
      }
    }

    const validation = validatePlugin(destination);
    assert.deepEqual(validation.errors, []);

    const tested = await testPlugin(destination);
    assert.equal(tested.code, 0);
    assert.equal(tested.skipped, false);
  }
});

test("validate rejects missing network declarations, forbidden imports and unknown permissions", () => {
  const root = workspace("invalid");
  createPlugin(root, { template: "list", id: "invalid-fixture" });
  const manifestPath = path.join(root, "package.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  manifest.permissions = ["clipboard.write", "clipboard.write", "sudo.all"];
  delete manifest.network;
  fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2));
  const entry = path.join(root, "src/commands/list.tsx");
  fs.writeFileSync(
    entry,
    `${fs.readFileSync(entry, "utf8")}\nimport fs from "node:fs";\n`,
  );
  const result = validatePlugin(root);
  assert.ok(result.errors.some((error) => error.includes("unknown permission")));
  assert.ok(result.errors.some((error) => error.includes("duplicate permission")));
  assert.ok(result.errors.some((error) => error.includes("network must be an array")));
  assert.ok(result.errors.some((error) => error.includes("forbidden module")));
});

test("validate rejects sensitive files and disallowed built output", async () => {
  const root = workspace("sensitive");
  createPlugin(root, { template: "no-view", id: "sensitive-fixture", command: "run" });
  fs.writeFileSync(path.join(root, ".env"), "FIXTURE=1\n");
  const before = validatePlugin(root);
  assert.ok(before.errors.some((error) => error.includes("sensitive file")));

  const built = await buildPlugin(root);
  fs.writeFileSync(path.join(built.outputDir, ".env"), "FIXTURE=1\n");
  const after = validatePlugin(root);
  assert.ok(after.errors.some((error) => error.includes("sensitive file")));
});

test("package produces a deterministic registry-aware zip and metadata", async () => {
  const root = workspace("package");
  const destination = path.join(root, "packaged");
  createPlugin(destination, {
    template: "form",
    id: "packaged-fixture",
    title: "Packaged Fixture",
    author: "Fixture Author",
    command: "form",
  });
  const first = await packagePlugin(destination, {
    baseUrl: "https://example.invalid/archives/",
  });
  const second = await packagePlugin(destination, {
    baseUrl: "https://example.invalid/archives/",
  });
  assert.equal(first.entry.sha256, second.entry.sha256);
  assert.equal(first.entry.sizeBytes, second.entry.sizeBytes);
  assert.match(first.entry.sha256, /^[0-9a-f]{64}$/);
  assert.equal(first.entry.sdk, "@flickdash/api");
  assert.deepEqual(first.entry.permissions, ["clipboard.write"]);
  assert.deepEqual(first.entry.network, []);
  assert.equal(
    first.entry.archiveUrl,
    "https://example.invalid/archives/packaged-fixture-0.1.0.zip",
  );
  const archive = fs.readFileSync(first.archivePath);
  assert.equal(archive.readUInt32LE(0), 0x04034b50);
  assert.deepEqual(zipEntries(archive), ["form.js", "package.json"]);
  const metadata = JSON.parse(fs.readFileSync(first.metadataPath, "utf8"));
  assert.equal(metadata.schemaVersion, 1);
  assert.equal(metadata.extension.id, "packaged-fixture");
  assert.deepEqual(metadata.build.external, [
    "react",
    "react/jsx-runtime",
    "react/jsx-dev-runtime",
    "react-dom",
    "@flickdash/api",
  ]);
  assert.equal(metadata.build.reproducible, true);
});

test("dev writes an isolated dev build and a complete dev manifest", async () => {
  const root = workspace("dev");
  const destination = path.join(root, "dev-fixture");
  createPlugin(destination, {
    template: "list",
    id: "dev-fixture",
    title: "Dev Fixture",
    command: "list",
  });
  const result = await devPlugin(destination, { watch: false });
  assert.equal(result.devRoot, path.join(destination, ".flickdash/dev"));
  assert.ok(fs.existsSync(path.join(result.pluginRoot, "package.json")));
  assert.ok(fs.existsSync(path.join(result.pluginRoot, "list.js")));
  assert.equal(fs.existsSync(path.join(destination, "dist")), false);
  const state = JSON.parse(fs.readFileSync(path.join(result.devRoot, "dev.json"), "utf8"));
  assert.equal(state.schemaVersion, 1);
  assert.equal(state.pluginId, "dev-fixture");
  assert.equal(state.revision, 1);
  assert.equal(state.complete, true);
  assert.equal(state.pluginDir, result.pluginRoot);
});

test("validate rejects a dist manifest that drifted from package.json", async () => {
  const root = workspace("stale-dist");
  const destination = path.join(root, "stale-fixture");
  createPlugin(destination, {
    template: "no-view",
    id: "stale-fixture",
    command: "run",
  });
  await buildPlugin(destination);
  const manifestPath = path.join(destination, "package.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  manifest.title = "Changed After Build";
  fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2));
  const validation = validatePlugin(destination);
  assert.ok(
    validation.errors.some((error) => error.includes("built manifest does not match")),
    validation.errors.join("\n"),
  );
});

test("dev rebuilds after a source change and refuses to launch without an app directory", async () => {
  const root = workspace("dev-watch");
  const destination = path.join(root, "dev-watch-fixture");
  createPlugin(destination, {
    template: "list",
    id: "dev-watch-fixture",
    command: "list",
  });
  await assert.rejects(
    devPlugin(destination, { watch: false, launch: true, appDir: "", log: () => {} }),
    /--app-dir/,
  );
  const handle = await devPlugin(destination, {
    watch: true,
    debounceMs: 25,
    log: () => {},
  });
  try {
    const entry = path.join(destination, "src/commands/list.tsx");
    fs.writeFileSync(entry, `${fs.readFileSync(entry, "utf8")}\n// edited for watch test\n`);
    const statePath = path.join(handle.devRoot, "dev.json");
    const deadline = Date.now() + 4000;
    let revision = 1;
    while (Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 40));
      revision = JSON.parse(fs.readFileSync(statePath, "utf8")).revision;
      if (revision >= 2) break;
    }
    assert.ok(revision >= 2, `expected revision 2, got ${revision}`);
  } finally {
    await handle.stop();
  }
});

test("the CLI binary creates, builds and validates a plugin", () => {
  const root = workspace("binary");
  const destination = path.join(root, "binary-fixture");
  const create = spawnSync(
    process.execPath,
    [cliBin, "create", destination, "--template", "no-view", "--id", "binary-fixture", "--command", "run"],
    { encoding: "utf8" },
  );
  assert.equal(create.status, 0, create.stderr);
  const build = spawnSync(process.execPath, [cliBin, "build", destination], {
    encoding: "utf8",
  });
  assert.equal(build.status, 0, build.stderr);
  assert.match(build.stdout, /built binary-fixture@0\.1\.0/);
  const validate = spawnSync(process.execPath, [cliBin, "validate", destination], {
    encoding: "utf8",
  });
  assert.equal(validate.status, 0, validate.stderr);
  assert.match(validate.stdout, /valid binary-fixture@0\.1\.0/);

  const broken = spawnSync(process.execPath, [cliBin, "validate", root], {
    encoding: "utf8",
  });
  assert.notEqual(broken.status, 0);
  assert.match(broken.stderr, /package\.json not found/);
});

test("registry signing canonicalizes keys and produces verifiable ed25519 signatures", () => {
  const pair = generateRegistryKeyPair();
  assert.equal(Buffer.from(pair.publicKey, "base64").length, 32);
  assert.equal(Buffer.from(pair.privateKey, "base64").length, 32);
  const registry = {
    schemaVersion: 1,
    updatedAt: "2026-01-01T00:00:00Z",
    extensions: [{ id: "fixture", nested: { b: 1, a: "中文" } }],
  };
  const signed = signRegistry(registry, { privateKey: pair.privateKey, keyId: "fixture-key" });
  assert.equal(signed.signature.algorithm, "ed25519");
  assert.equal(signed.signature.keyId, "fixture-key");
  const reordered = {
    extensions: registry.extensions,
    updatedAt: registry.updatedAt,
    schemaVersion: 1,
  };
  const payload = registrySigningPayload(registry);
  assert.deepEqual(registrySigningPayload(signed), payload);
  assert.deepEqual(registrySigningPayload(reordered), payload);
  assert.equal(
    payload.toString("utf8"),
    '{"extensions":[{"id":"fixture","nested":{"a":"中文","b":1}}],"schemaVersion":1,"updatedAt":"2026-01-01T00:00:00Z"}',
  );
  const publicKey = crypto.createPublicKey({
    key: Buffer.concat([
      Buffer.from("302a300506032b6570032100", "hex"),
      Buffer.from(pair.publicKey, "base64"),
    ]),
    format: "der",
    type: "spki",
  });
  assert.equal(
    crypto.verify(null, payload, publicKey, Buffer.from(signed.signature.value, "base64")),
    true,
  );
  const tampered = registrySigningPayload({ ...signed, updatedAt: "2026-01-02T00:00:00Z" });
  assert.equal(
    crypto.verify(null, tampered, publicKey, Buffer.from(signed.signature.value, "base64")),
    false,
  );
  assert.throws(() => signRegistry(registry, { privateKey: pair.privateKey, keyId: "  " }), /key id/);
  assert.throws(() => canonicalJsonText({ bad: 1.5 }), /safe integer/);
});

test("the CLI binary generates keys and signs a registry from the environment", () => {
  const root = workspace("sign");
  const registryPath = path.join(root, "registry.json");
  fs.writeFileSync(
    registryPath,
    JSON.stringify({ schemaVersion: 1, updatedAt: "2026-01-01T00:00:00Z", extensions: [] }),
  );
  const keygen = spawnSync(process.execPath, [cliBin, "keygen"], { encoding: "utf8" });
  assert.equal(keygen.status, 0, keygen.stderr);
  assert.match(keygen.stderr, /never commit/);
  const publicKey = /FLICKDASH_REGISTRY_PUBLIC_KEY=(.+)/.exec(keygen.stdout)?.[1].trim();
  const privateKey = /FLICKDASH_REGISTRY_PRIVATE_KEY=(.+)/.exec(keygen.stdout)?.[1].trim();
  assert.ok(publicKey && privateKey);
  assert.equal(registryPublicKeyFromSeed(privateKey), publicKey);

  const missing = spawnSync(process.execPath, [cliBin, "sign", registryPath, "--key-id", "k"], {
    encoding: "utf8",
    env: { ...process.env, FLICKDASH_REGISTRY_PRIVATE_KEY: "" },
  });
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /FLICKDASH_REGISTRY_PRIVATE_KEY/);

  const sign = spawnSync(
    process.execPath,
    [cliBin, "sign", registryPath, "--key-id", "fixture-key"],
    { encoding: "utf8", env: { ...process.env, FLICKDASH_REGISTRY_PRIVATE_KEY: privateKey } },
  );
  assert.equal(sign.status, 0, sign.stderr);
  const signed = JSON.parse(fs.readFileSync(registryPath, "utf8"));
  assert.equal(signed.signature.algorithm, "ed25519");
  assert.equal(signed.signature.keyId, "fixture-key");
  assert.equal(Buffer.from(signed.signature.value, "base64").length, 64);
  assert.equal(
    crypto.verify(
      null,
      registrySigningPayload(signed),
      crypto.createPublicKey({
        key: Buffer.concat([
          Buffer.from("302a300506032b6570032100", "hex"),
          Buffer.from(publicKey, "base64"),
        ]),
        format: "der",
        type: "spki",
      }),
      Buffer.from(signed.signature.value, "base64"),
    ),
    true,
  );
});
