#!/usr/bin/env node
// Generates placeholder EchoSub icons (PNG / ICO / ICNS) with zero external deps.
// Usage: node scripts/gen-icons.mjs   (run from apps/desktop/src-tauri)
import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const outDir = join(here, "..", "icons");
mkdirSync(outDir, { recursive: true });

// ---------- PNG encoding ----------
const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function encodePng(width, height, rgba) {
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0; // filter: none
    rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const idat = deflateSync(raw, { level: 9 });
  return Buffer.concat([
    signature,
    chunk("IHDR", ihdr),
    chunk("IDAT", idat),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// ---------- icon artwork (drawn analytically, resolution independent) ----------
function roundedRectAlpha(x, y, x0, y0, x1, y1, r) {
  // returns coverage (0..1) of point (x,y) inside rounded rect
  const cx = Math.min(Math.max(x, x0 + r), x1 - r);
  const cy = Math.min(Math.max(y, y0 + r), y1 - r);
  const dx = x - cx;
  const dy = y - cy;
  const d = Math.hypot(dx, dy);
  const aa = 0.75;
  if (x < x0 - aa || x > x1 + aa || y < y0 - aa || y > y1 + aa) return 0;
  if (dx === 0 && dy === 0) {
    // inside core rect
    const ex = Math.min(x - x0, x1 - x);
    const ey = Math.min(y - y0, y1 - y);
    return clamp01(Math.min(ex, ey) + 0.5);
  }
  return clamp01(r - d + 0.5);
}

function clamp01(v) {
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

function mix(a, b, t) {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

function over(dst, src, alpha) {
  const a = clamp01(alpha);
  dst[0] = dst[0] * (1 - a) + src[0] * a;
  dst[1] = dst[1] * (1 - a) + src[1] * a;
  dst[2] = dst[2] * (1 - a) + src[2] * a;
  dst[3] = dst[3] + (1 - dst[3]) * a;
}

function drawIcon(size) {
  const rgba = Buffer.alloc(size * size * 4);
  const s = size;
  const pad = s * 0.055; // outer margin
  const corner = s * 0.225;
  const top = [37, 99, 235]; // blue-600
  const bottom = [99, 102, 241]; // indigo-500
  const accent = [56, 189, 248]; // sky-400
  const white = [255, 255, 255];

  // subtitle bars: [x0, x1, yCenter, thickness] in normalized units of content box
  const bars = [
    [0.2, 0.8, 0.4, 0.105],
    [0.2, 0.62, 0.6, 0.105],
  ];
  // small dot / "typing" accent after second bar
  const dot = { x: 0.7, y: 0.6, r: 0.055 };

  for (let y = 0; y < s; y++) {
    for (let x = 0; x < s; x++) {
      const px = x + 0.5;
      const py = y + 0.5;
      const i = (y * s + x) * 4;

      const bgA = roundedRectAlpha(px, py, pad, pad, s - pad, s - pad, corner);
      if (bgA <= 0) {
        rgba[i] = 0;
        rgba[i + 1] = 0;
        rgba[i + 2] = 0;
        rgba[i + 3] = 0;
        continue;
      }

      // background gradient (diagonal)
      const t = clamp01((px / s) * 0.45 + (py / s) * 0.55);
      const col = mix(top, bottom, t);
      // subtle top-left highlight
      const hl = clamp01(1 - Math.hypot(px - s * 0.25, py - s * 0.2) / (s * 0.55));
      const c3 = mix(col, accent, hl * 0.16);

      // subtitle bars (inside content box with 12% inset)
      const inset = s * 0.14;
      const cw = s - inset * 2;
      for (const [x0, x1, yc, th] of bars) {
        const bx0 = inset + x0 * cw;
        const bx1 = inset + x1 * cw;
        const by0 = inset + (yc - th / 2) * cw;
        const by1 = inset + (yc + th / 2) * cw;
        const r = (by1 - by0) / 2;
        const a = roundedRectAlpha(px, py, bx0, by0, bx1, by1, r);
        if (a > 0) over(c3, white, a * 0.97);
      }
      {
        const bx0 = inset + (dot.x - dot.r) * cw;
        const bx1 = inset + (dot.x + dot.r) * cw;
        const by0 = inset + (dot.y - dot.r) * cw;
        const by1 = inset + (dot.y + dot.r) * cw;
        const r = (bx1 - bx0) / 2;
        const a = roundedRectAlpha(px, py, bx0, by0, bx1, by1, r);
        if (a > 0) over(c3, accent, a * 0.95);
      }

      rgba[i] = Math.round(c3[0]);
      rgba[i + 1] = Math.round(c3[1]);
      rgba[i + 2] = Math.round(c3[2]);
      rgba[i + 3] = Math.round(bgA * 255);
    }
  }
  return rgba;
}

const pngCache = new Map();
function pngFor(size) {
  if (!pngCache.has(size)) pngCache.set(size, encodePng(size, size, drawIcon(size)));
  return pngCache.get(size);
}

// ---------- ICO (PNG-compressed entries; supported since Windows Vista) ----------
function encodeIco(sizes) {
  const images = sizes.map((sz) => ({ size: sz, data: pngFor(sz) }));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); // reserved
  header.writeUInt16LE(1, 2); // type: icon
  header.writeUInt16LE(images.length, 4);
  const dir = Buffer.alloc(16 * images.length);
  let offset = 6 + dir.length;
  images.forEach((img, idx) => {
    const base = idx * 16;
    dir[base] = img.size >= 256 ? 0 : img.size; // width
    dir[base + 1] = img.size >= 256 ? 0 : img.size; // height
    dir[base + 2] = 0; // palette
    dir[base + 3] = 0; // reserved
    dir.writeUInt16LE(1, base + 4); // planes
    dir.writeUInt16LE(32, base + 6); // bpp
    dir.writeUInt32LE(img.data.length, base + 8);
    dir.writeUInt32LE(offset, base + 12);
    offset += img.data.length;
  });
  return Buffer.concat([header, dir, ...images.map((i) => i.data)]);
}

// ---------- ICNS (PNG-based chunk types) ----------
function encodeIcns(entries) {
  const chunks = entries.map(([type, size]) => {
    const data = pngFor(size);
    const head = Buffer.alloc(8);
    head.write(type, 0, 4, "ascii");
    head.writeUInt32BE(data.length + 8, 4);
    return Buffer.concat([head, data]);
  });
  const body = Buffer.concat(chunks);
  const head = Buffer.alloc(8);
  head.write("icns", 0, 4, "ascii");
  head.writeUInt32BE(body.length + 8, 4);
  return Buffer.concat([head, body]);
}

// ---------- write files ----------
const outputs = {
  "32x32.png": pngFor(32),
  "128x128.png": pngFor(128),
  "128x128@2x.png": pngFor(256),
  "icon.png": pngFor(512),
  "Square30x30Logo.png": pngFor(30),
  "Square44x44Logo.png": pngFor(44),
  "Square71x71Logo.png": pngFor(71),
  "Square89x89Logo.png": pngFor(89),
  "Square107x107Logo.png": pngFor(107),
  "Square142x142Logo.png": pngFor(142),
  "Square150x150Logo.png": pngFor(150),
  "Square284x284Logo.png": pngFor(284),
  "Square310x310Logo.png": pngFor(310),
  "StoreLogo.png": pngFor(50),
  "icon.ico": encodeIco([16, 24, 32, 48, 64, 128, 256]),
  "icon.icns": encodeIcns([
    ["ic07", 128],
    ["ic08", 256],
    ["ic09", 512],
    ["ic11", 32],
    ["ic12", 64],
  ]),
};

for (const [name, buf] of Object.entries(outputs)) {
  writeFileSync(join(outDir, name), buf);
  console.log(`wrote icons/${name} (${buf.length} bytes)`);
}
