// Archived study only. Rebuild in place with Node 24.
import { crc32, deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";

const { abs, min, max, hypot, sqrt, exp, pow } = Math;
const clamp = (v) => min(1, max(0, v));
const mix = (a, b, t) => a + (b - a) * t;
const bell = (t) => exp(-t * t);
function smooth(t) {
  t = clamp(t);
  return t * t * (3 - 2 * t);
}

// Distances on a 1024-unit tile. The superellipse is almost flat at the
// axes, with no visible join where each corner begins.
function body(x, y) {
  x = abs(x - 512);
  y = abs(y - 512);
  const r = pow(x ** 5.4 + y ** 5.4, 1 / 5.4);
  return (r - 491) / (hypot((x / r) ** 4.4, (y / r) ** 4.4) || 1);
}

function glyph(x, y) {
  y -= 506;
  x = x - 512 + y * 0.1584;
  const vertical = hypot(x + 132, max(0, abs(y) - 198)) - 63;
  const bar = hypot(max(0, abs(x - 3) - 135), y + 198) - 63;
  const dash = hypot(max(0, abs(x - 75) - 39), y - 1) - 60;
  const fillet = (35 * max(0, 1 - abs(vertical - bar) / 35) ** 2) / 4;
  return min(dash, min(vertical, bar) - (x > -132 && y > -198 ? fillet : 0));
}

// A rounded bevel blends into the nearly planar face. Use the gradient
// of its signed distance to orient the surface normal at each sample.
function normal(field, x, y, depth, bevel, radius) {
  const slope = 1 - clamp(depth / bevel);
  const k = (slope / sqrt(max(0.001, 1 - slope * slope))) * 0.5;
  const nx = (field(x + 1, y) - field(x - 1, y)) * k + (x - 512) / radius;
  const ny = (field(x, y + 1) - field(x, y - 1)) * k + (y - 512) / radius;
  const nz = 1 / hypot(1, nx, ny);
  return [nx * nz, ny * nz, nz];
}

// Softbox above the left shoulder, tall strip at the right, bounce below.
// The reflected light on the side of the letter is narrower than on the tile.
function studio([nx, ny, nz]) {
  const u = 2 * nz * nx,
    v = 2 * nz * ny,
    w = 2 * nz * nz - 1;
  return (
    1.15 * bell((u + 0.38) / 0.62) * bell((v + 0.61) / 0.24) * smooth(w + 0.3) +
    0.84 * bell((u + 0.81) / 0.15) * bell((v + 0.16) / 0.56) * smooth(w + 0.25) +
    0.68 * bell((u - 0.73) / 0.14) * bell((v + 0.38) / 0.34) * smooth(w + 0.35) +
    0.48 * bell((v - 0.76) / 0.13) * bell((u - 0.23) / 0.63) * smooth(w + 0.22)
  );
}

function base(x, y, d, dark, grain, compact) {
  const n = normal(body, x, y, d, 74, 5700);
  const [nx, ny, nz] = n;
  const sun = clamp(0.6 * nz - 0.32 * nx - 0.72 * ny);
  const height = (0.38 * x + 0.83 * y) / 1240;
  const roll = smooth(1 - d / 68);
  const gloss = studio(n);
  const frost = grain * (dark ? 6 : 3);
  const edgeLight = 30 * bell((d - 10) / 7) * (0.45 + 0.55 * abs(ny));
  const value =
    (dark
      ? (compact ? 30 : 20) +
        50 * (1 - height) ** 2 +
        25 * (sun - 0.6) +
        (compact ? 123 : 93) * gloss -
        12 * roll
      : 245 -
        (compact ? 39 : 32) * height +
        13 * bell((height - 0.32) / 0.33) +
        75 * (sun - 0.6) +
        47 * gloss -
        28 * roll) +
    frost +
    edgeLight -
    (dark ? 0 : 57) * bell(d / 7) +
    (dark ? 22 : 0) * bell(d / 5);
  const tint = dark ? 4 + value * 0.075 : 1 + 10 * height;
  return [value - tint * 0.28, value, value + tint];
}

function metal(x, y, d, dark, grain) {
  const n = normal(glyph, x, y, d, 19, 3900);
  const [nx, ny, nz] = n;
  const gloss = studio(n);
  const seam = smooth(1 - d / 17);
  const band = (x * 0.64 + y * 0.79 - 707) / 350;
  const reflection = dark
    ? 214 +
      43 * bell((band + 0.8) / 0.37) -
      66 * bell((band + 0.21) / 0.22) +
      46 * bell((band - 0.09) / 0.29) -
      46 * bell((band - 0.74) / 0.27)
    : 16 + 83 * bell((band + 0.89) / 0.42) - 8 * bell((band + 0.23) / 0.27) + 24 * bell((band - 0.42) / 0.32);
  const slope = -nx * 0.45 - ny * 0.82;
  const tone =
    mix(reflection, dark ? 110 + 95 * slope : 19 + 34 * slope, seam) +
    gloss * (dark ? 134 : 153) +
    grain * (dark ? 6 : 3) +
    12 * (1 - nz);
  const blue = dark ? 6 + 13 * bell((band + 0.21) / 0.27) : 5 + 6 * bell((band + 0.72) / 0.39);
  return [tone - blue * 0.44, tone, tone + blue];
}

function sample(x, y, dark, grain, compact) {
  const edge = -body(x, y);
  if (edge < 0) return null;
  // Optical correction for 22/28px: enlarge the F, shorten its shadow.
  const u = compact ? 512 + (x - 512) / 1.09 : x;
  const v = compact ? 512 + (y - 512) / 1.09 : y;
  const d = glyph(u, v);
  if (d <= 0) return metal(u, v, -d, dark, grain);
  // A short extrusion, ambient occlusion and an offset soft cast shadow.
  if (glyph(u, v - 8) < 0) {
    const tone = dark ? 115 + 54 * Math.cos(x / 24) : 14 + 23 * bell((x - 357) / 25);
    return [tone, tone + 2, tone + 10];
  }
  const rgb = base(x, y, edge, dark, grain, compact);
  const occlusion = 0.31 * exp(-d / 12);
  const cast =
    0.3 * smooth(0.5 - glyph(u - 7, v - 22) / 78) + 0.15 * smooth(0.5 - glyph(u - 10, v - 34) / 148);
  const shade = compact
    ? 1 - 0.16 * exp(-d / 10) - 0.19 * smooth(0.5 - glyph(u - 4, v - 14) / 50)
    : (1 - occlusion) * (1 - cast);
  return rgb.map((v, i) => mix(6 + i * 4, v, shade));
}

// An explicit seed keeps the microtexture identical across rebuilds.
function render(size, dark) {
  let seed = 129;
  function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  const steps = Math.ceil(860 / size);
  const pixels = Buffer.alloc(size * (1 + 4 * size));
  let pos = 0;
  for (let y = 0; y < size; y++) {
    pos++;
    for (let x = 0; x < size; x++) {
      const grain = random() + random() - 1;
      const rgb = [0, 0, 0];
      let coverage = 0;
      for (let j = 0; j < steps; j++)
        for (let i = 0; i < steps; i++) {
          const s = sample(
            ((x + (i + 0.5) / steps) * 1024) / size,
            ((y + (j + 0.5) / steps) * 1024) / size,
            dark,
            grain,
            size <= 112,
          );
          if (!s) continue;
          coverage++;
          for (let c = 0; c < 3; c++) rgb[c] += s[c];
        }
      for (const value of rgb) pixels[pos++] = Math.round(255 * clamp(value / (coverage || 1) / 255));
      pixels[pos++] = Math.round((255 * coverage) / (steps * steps));
    }
  }
  return png(size, pixels);
}

// RGBA PNG with one unfiltered scanline per row.
function u32(value) {
  const b = Buffer.alloc(4);
  b.writeUInt32BE(value);
  return b;
}
function chunk(type, data) {
  const bytes = Buffer.concat([Buffer.from(type), data]);
  return Buffer.concat([u32(data.length), bytes, u32(crc32(bytes))]);
}
function png(size, pixels) {
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([u32(size), u32(size), Buffer.from([8, 6, 0, 0, 0])])),
    chunk("IDAT", deflateSync(pixels, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
const out = new URL("./", import.meta.url);
mkdirSync(out, { recursive: true });
for (const dark of [false, true]) {
  const plate = dark ? "graphite" : "porcelain";
  writeFileSync(new URL(plate + "-compact.png", out), render(112, dark));
  writeFileSync(new URL(plate + ".png", out), render(256, dark));
}
