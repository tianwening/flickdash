import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

import { buildPlugin, EXTERNALS } from "./build.mjs";
import { registryEntryFor } from "./manifest.mjs";
import { atomicWrite, sha256 } from "./util.mjs";
import { validatePlugin } from "./validate.mjs";

function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

export function deterministicZip(entries) {
  const sorted = [...entries].sort((left, right) =>
    left.name < right.name ? -1 : left.name > right.name ? 1 : 0,
  );
  const localParts = [];
  const centralParts = [];
  let offset = 0;
  for (const entry of sorted) {
    const name = Buffer.from(entry.name, "utf8");
    const raw = entry.data;
    const compressed = zlib.deflateRawSync(raw, { level: 9 });
    const crc = crc32(raw);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0, 6);
    local.writeUInt16LE(8, 8);
    local.writeUInt16LE(0, 10);
    local.writeUInt16LE(0x0021, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    localParts.push(local, name, compressed);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(0, 12);
    central.writeUInt16LE(0x0021, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centralParts.push(central, name);
    offset += local.length + name.length + compressed.length;
  }
  const directory = Buffer.concat(centralParts);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(0, 4);
  end.writeUInt16LE(0, 6);
  end.writeUInt16LE(sorted.length, 8);
  end.writeUInt16LE(sorted.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(0, 20);
  return Buffer.concat([...localParts, directory, end]);
}

export async function packagePlugin(
  dir = ".",
  {
    outDir = "dist",
    releaseDir = "release",
    baseUrl = "https://example.invalid/archives/",
  } = {},
) {
  const built = await buildPlugin(dir, { outDir });
  const validation = validatePlugin(dir, { outDir });
  if (validation.errors.length > 0) {
    throw new Error(`validation failed:\n- ${validation.errors.join("\n- ")}`);
  }
  const manifest = validation.built.manifest;
  const entries = [
    {
      name: "package.json",
      data: fs.readFileSync(path.join(built.outputDir, "package.json")),
    },
    ...manifest.commands.map((command) => ({
      name: command.entry,
      data: fs.readFileSync(path.resolve(built.outputDir, command.entry)),
    })),
  ];
  const archive = deterministicZip(entries);
  const digest = sha256(archive);
  const targetDir = path.resolve(built.projectRoot, releaseDir);
  fs.mkdirSync(targetDir, { recursive: true });
  const fileName = `${manifest.id}-${manifest.version}.zip`;
  const archivePath = path.join(targetDir, fileName);
  atomicWrite(archivePath, archive);
  const archiveUrl = `${baseUrl.replace(/\/+$/, "")}/${fileName}`;
  const entry = registryEntryFor(manifest, {
    archiveUrl,
    sha256: digest,
    sizeBytes: archive.length,
  });
  const metadata = {
    schemaVersion: 1,
    extension: entry,
    archiveFile: fileName,
    sdk: "@flickdash/api",
    build: {
      entryNames: manifest.commands.map((command) => command.entry),
      external: [...EXTERNALS],
      reproducible: true,
    },
  };
  const metadataPath = path.join(targetDir, `${manifest.id}-${manifest.version}.json`);
  atomicWrite(metadataPath, `${JSON.stringify(metadata, null, 2)}\n`);
  return { archivePath, metadataPath, entry, metadata };
}
