import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { execFileSync } from "node:child_process";

const args = process.argv.slice(2);
const outDir = resolve(args[0] ?? "src-tauri/icons");
const iconsetDir = resolve(args[1] ?? "src-tauri/target/flickdash.iconset");

const crcTable = new Uint32Array(256).map((_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) {
    value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  }
  return value >>> 0;
});

function crc32(buffer) {
  let value = 0xffffffff;
  for (const byte of buffer) {
    value = crcTable[(value ^ byte) & 0xff] ^ (value >>> 8);
  }
  return (value ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const typeBuffer = Buffer.from(type, "ascii");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuffer, data])));
  return Buffer.concat([length, typeBuffer, data, crc]);
}

function clamp(value, min = 0, max = 1) {
  return Math.max(min, Math.min(max, value));
}

function mix(from, to, ratio) {
  return from + (to - from) * ratio;
}

function smoothstep(edge0, edge1, x) {
  const t = clamp((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

function sdRoundedBox(px, py, cx, cy, halfW, halfH, radius) {
  const qx = Math.abs(px - cx) - halfW + radius;
  const qy = Math.abs(py - cy) - halfH + radius;
  const outsideX = Math.max(qx, 0);
  const outsideY = Math.max(qy, 0);
  return Math.hypot(outsideX, outsideY) + Math.min(Math.max(qx, qy), 0) - radius;
}

function sdCircle(px, py, cx, cy, radius) {
  return Math.hypot(px - cx, py - cy) - radius;
}

function sampleIcon(u, v) {
  const bgDist = sdRoundedBox(u, v, 0.5, 0.5, 0.44, 0.44, 0.21);
  const bgAlpha = 1 - smoothstep(-0.008, 0.008, bgDist);
  if (bgAlpha <= 0) {
    return [0, 0, 0, 0];
  }

  const diag = clamp(u * 0.42 + v * 0.58);
  let red = mix(34, 118, diag);
  let green = mix(128, 68, diag);
  let blue = mix(252, 246, diag);

  const glowDist = sdCircle(u, v, 0.28, 0.22, 0.46);
  const glow = (1 - smoothstep(-0.18, 0.32, glowDist)) * 0.24;
  red = mix(red, 125, glow);
  green = mix(green, 226, glow);
  blue = mix(blue, 255, glow);

  const border = (1 - smoothstep(0.0, 0.022, Math.abs(bgDist + 0.012))) * 0.22;
  red = mix(red, 255, border);
  green = mix(green, 255, border);
  blue = mix(blue, 255, border);

  const barOneShadow = sdRoundedBox(u, v - 0.018, 0.49, 0.39, 0.25, 0.064, 0.064);
  const barTwoShadow = sdRoundedBox(u, v - 0.018, 0.41, 0.60, 0.17, 0.064, 0.064);
  const dotShadow = sdCircle(u, v - 0.018, 0.695, 0.60, 0.064);
  const shadowDist = Math.min(barOneShadow, barTwoShadow, dotShadow);
  const shadowAlpha = (1 - smoothstep(-0.015, 0.032, shadowDist)) * 0.26;
  red = mix(red, 18, shadowAlpha);
  green = mix(green, 28, shadowAlpha);
  blue = mix(blue, 74, shadowAlpha);

  const barOneDist = sdRoundedBox(u, v, 0.49, 0.39, 0.25, 0.062, 0.062);
  const barTwoDist = sdRoundedBox(u, v, 0.41, 0.60, 0.17, 0.062, 0.062);
  const markDist = Math.min(barOneDist, barTwoDist);
  const markAlpha = 1 - smoothstep(-0.008, 0.008, markDist);
  if (markAlpha > 0) {
    const sheen = clamp(1 - (v - 0.32) * 0.85);
    const markR = mix(236, 255, sheen);
    const markG = mix(244, 255, sheen);
    const markB = 255;
    red = mix(red, markR, markAlpha);
    green = mix(green, markG, markAlpha);
    blue = mix(blue, markB, markAlpha);
  }

  const dotDist = sdCircle(u, v, 0.695, 0.60, 0.062);
  const dotAlpha = 1 - smoothstep(-0.008, 0.008, dotDist);
  if (dotAlpha > 0) {
    red = mix(red, 112, dotAlpha);
    green = mix(green, 240, dotAlpha);
    blue = mix(blue, 255, dotAlpha);
  }

  return [
    Math.round(clamp(red, 0, 255)),
    Math.round(clamp(green, 0, 255)),
    Math.round(clamp(blue, 0, 255)),
    Math.round(clamp(bgAlpha * 255, 0, 255)),
  ];
}

function renderPng(size) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 6;

  const stride = size * 4 + 1;
  const raw = Buffer.alloc(stride * size);
  const samples = size <= 64 ? 4 : 2;
  const invSamples = 1 / (samples * samples);

  for (let y = 0; y < size; y += 1) {
    const rowStart = y * stride;
    raw[rowStart] = 0;
    for (let x = 0; x < size; x += 1) {
      let accR = 0;
      let accG = 0;
      let accB = 0;
      let accA = 0;
      for (let sy = 0; sy < samples; sy += 1) {
        for (let sx = 0; sx < samples; sx += 1) {
          const u = (x + (sx + 0.5) / samples) / size;
          const v = (y + (sy + 0.5) / samples) / size;
          const [sr, sg, sb, sa] = sampleIcon(u, v);
          accR += sr * sa;
          accG += sg * sa;
          accB += sb * sa;
          accA += sa;
        }
      }
      const offset = rowStart + 1 + x * 4;
      const alpha = Math.round(accA * invSamples);
      if (alpha === 0) {
        raw[offset] = 0;
        raw[offset + 1] = 0;
        raw[offset + 2] = 0;
        raw[offset + 3] = 0;
      } else {
        raw[offset] = Math.round(accR / accA);
        raw[offset + 1] = Math.round(accG / accA);
        raw[offset + 2] = Math.round(accB / accA);
        raw[offset + 3] = alpha;
      }
    }
  }

  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function buildIco(entries) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);

  let offset = 6 + entries.length * 16;
  const directory = [];
  const buffers = [];
  for (const { size, data } of entries) {
    const entry = Buffer.alloc(16);
    entry[0] = size >= 256 ? 0 : size;
    entry[1] = size >= 256 ? 0 : size;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(data.length, 8);
    entry.writeUInt32LE(offset, 12);
    directory.push(entry);
    buffers.push(data);
    offset += data.length;
  }
  return Buffer.concat([header, ...directory, ...buffers]);
}

mkdirSync(outDir, { recursive: true });

const cache = new Map();
function getPng(size) {
  if (!cache.has(size)) {
    cache.set(size, renderPng(size));
  }
  return cache.get(size);
}

const pngOutputs = [
  ["32x32.png", 32],
  ["64x64.png", 64],
  ["128x128.png", 128],
  ["128x128@2x.png", 256],
  ["icon.png", 512],
];
for (const [name, size] of pngOutputs) {
  const data = getPng(size);
  const target = join(outDir, name);
  writeFileSync(target, data);
  console.log(`wrote ${target} (${data.length} bytes, ${size}x${size})`);
}

const icoSizes = [16, 24, 32, 48, 64, 256];
const icoData = buildIco(icoSizes.map((size) => ({ size, data: getPng(size) })));
const icoPath = join(outDir, "icon.ico");
writeFileSync(icoPath, icoData);
console.log(`wrote ${icoPath} (${icoData.length} bytes, ${icoSizes.join("/")})`);

mkdirSync(iconsetDir, { recursive: true });
const iconsetFiles = [
  ["icon_16x16.png", 16],
  ["icon_16x16@2x.png", 32],
  ["icon_32x32.png", 32],
  ["icon_32x32@2x.png", 64],
  ["icon_128x128.png", 128],
  ["icon_128x128@2x.png", 256],
  ["icon_256x256.png", 256],
  ["icon_256x256@2x.png", 512],
  ["icon_512x512.png", 512],
  ["icon_512x512@2x.png", 1024],
];
for (const [name, size] of iconsetFiles) {
  writeFileSync(join(iconsetDir, name), getPng(size));
}

const icnsPath = join(outDir, "icon.icns");
execFileSync("iconutil", ["-c", "icns", iconsetDir, "-o", icnsPath], { stdio: "inherit" });
console.log(`wrote ${icnsPath} via iconutil`);
