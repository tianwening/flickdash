#!/usr/bin/env node
// 从 SVG 母版重新生成 Flickdash 应用图标。
// - 标准母版 app-icon.svg：128 及以上尺寸
// - 小尺寸母版 app-icon-small.svg：16–64px，加粗笔画并放大断口
// - layers/*.svg：Icon Composer 分层包 icon.icon 的前景图层（满铺方角、无阴影）
// 临时产物写入 src-tauri/target/app-icons（已被 .gitignore 忽略）。
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const iconsDir = join(repoRoot, "src-tauri/icons");
const scratchDir = join(repoRoot, "src-tauri/target/app-icons");
const iconsetDir = join(scratchDir, "flickdash.iconset");
const packageDir = join(iconsDir, "icon.icon");

const STANDARD_SVG = join(iconsDir, "app-icon.svg");
const SMALL_SVG = join(iconsDir, "app-icon-small.svg");
const LAYER_DIR = join(iconsDir, "layers");
const LAYER_NAMES = ["art-light", "art-dark", "mono"];

function rasterize(svgPath, outDir, sizes) {
  mkdirSync(outDir, { recursive: true });
  execFileSync("npx", ["--no-install", "tauri", "icon", svgPath, "-o", outDir, "-p", sizes.join(",")], {
    cwd: repoRoot,
    stdio: "inherit",
  });
  return (size) => join(outDir, `${size}x${size}.png`);
}

function buildIco(entries) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);

  let offset = 6 + entries.length * 16;
  const directory = [];
  const payloads = [];
  for (const { size, data } of entries) {
    const entry = Buffer.alloc(16);
    entry[0] = size >= 256 ? 0 : size;
    entry[1] = size >= 256 ? 0 : size;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(data.length, 8);
    entry.writeUInt32LE(offset, 12);
    directory.push(entry);
    payloads.push(data);
    offset += data.length;
  }
  return Buffer.concat([header, ...directory, ...payloads]);
}

const standard = rasterize(STANDARD_SVG, join(scratchDir, "standard"), [128, 256, 512, 1024]);
const small = rasterize(SMALL_SVG, join(scratchDir, "small"), [16, 24, 32, 48, 64]);

mkdirSync(iconsetDir, { recursive: true });
const iconsetFiles = [
  ["icon_16x16.png", small(16)],
  ["icon_16x16@2x.png", small(32)],
  ["icon_32x32.png", small(32)],
  ["icon_32x32@2x.png", small(64)],
  ["icon_128x128.png", standard(128)],
  ["icon_128x128@2x.png", standard(256)],
  ["icon_256x256.png", standard(256)],
  ["icon_256x256@2x.png", standard(512)],
  ["icon_512x512.png", standard(512)],
  ["icon_512x512@2x.png", standard(1024)],
];
for (const [name, source] of iconsetFiles) {
  copyFileSync(source, join(iconsetDir, name));
}
execFileSync("iconutil", ["-c", "icns", iconsetDir, "-o", join(iconsDir, "icon.icns")], { stdio: "inherit" });

const icoEntries = [
  [16, small(16)],
  [24, small(24)],
  [32, small(32)],
  [48, small(48)],
  [64, small(64)],
  [256, standard(256)],
].map(([size, file]) => ({ size, data: readFileSync(file) }));
writeFileSync(join(iconsDir, "icon.ico"), buildIco(icoEntries));

const pngOutputs = [
  ["32x32.png", small(32)],
  ["64x64.png", small(64)],
  ["128x128.png", standard(128)],
  ["128x128@2x.png", standard(256)],
  ["icon.png", standard(512)],
];
for (const [name, source] of pngOutputs) {
  copyFileSync(source, join(iconsDir, name));
}

mkdirSync(join(packageDir, "Assets"), { recursive: true });
for (const name of LAYER_NAMES) {
  const layer = rasterize(join(LAYER_DIR, `${name}.svg`), join(scratchDir, `layer-${name}`), [1024]);
  copyFileSync(layer(1024), join(packageDir, "Assets", `${name}.png`));
}

console.log("应用图标已重新生成：icon.icns / icon.ico / PNG / icon.icon/Assets");
