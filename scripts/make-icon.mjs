import { deflateSync } from "node:zlib";
import { writeFileSync } from "node:fs";

const size = Number(process.argv[3] ?? 1024);
const output = process.argv[2] ?? "icon-source.png";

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

function insideRoundedRect(x, y, left, top, width, height, radius) {
  if (x < left || y < top || x > left + width || y > top + height) return false;
  const cornerX = Math.max(left + radius - x, x - (left + width - radius), 0);
  const cornerY = Math.max(top + radius - y, y - (top + height - radius), 0);
  return cornerX * cornerX + cornerY * cornerY <= radius * radius;
}

function mix(from, to, ratio) {
  return Math.round(from + (to - from) * ratio);
}

const header = Buffer.alloc(13);
header.writeUInt32BE(size, 0);
header.writeUInt32BE(size, 4);
header[8] = 8;
header[9] = 6;

const stride = size * 4 + 1;
const raw = Buffer.alloc(stride * size);
const radius = Math.round(size * 0.22);

for (let y = 0; y < size; y += 1) {
  const rowStart = y * stride;
  raw[rowStart] = 0;
  for (let x = 0; x < size; x += 1) {
    const offset = rowStart + 1 + x * 4;
    const inside = insideRoundedRect(x, y, 0, 0, size - 1, size - 1, radius);
    if (!inside) {
      raw[offset] = 0;
      raw[offset + 1] = 0;
      raw[offset + 2] = 0;
      raw[offset + 3] = 0;
      continue;
    }
    const ratio = y / size;
    let red = mix(43, 123, ratio);
    let green = mix(108, 63, ratio);
    let blue = mix(246, 242, ratio);

    const barOne = insideRoundedRect(
      x,
      y,
      size * 0.22,
      size * 0.36,
      size * 0.56,
      size * 0.11,
      size * 0.055,
    );
    const barTwo = insideRoundedRect(
      x,
      y,
      size * 0.22,
      size * 0.55,
      size * 0.38,
      size * 0.11,
      size * 0.055,
    );
    if (barOne || barTwo) {
      red = 255;
      green = 255;
      blue = 255;
    }

    raw[offset] = red;
    raw[offset + 1] = green;
    raw[offset + 2] = blue;
    raw[offset + 3] = 255;
  }
}

const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", header),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);

writeFileSync(output, png);
console.log(`wrote ${output} (${png.length} bytes)`);
