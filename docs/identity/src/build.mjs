// Builds what the program takes: the grids of the block and its icon, with a drawing of its own for every size.
// node build.mjs (needs nothing but node)
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import * as B from './block.mjs';
const res = fileURLToPath(new URL('../../../crates/shell/res/', import.meta.url));
{
  // Three in a file, below each other: at rest, pointed at, open.
  for (const s of B.SIZES) writeFileSync(`${res}pixel/block-${s}.txt`, [0, 1, 2].map(o => B.block(s, o).text()).join(''));
  for (const s of B.stills) writeFileSync(`${res}pixel/${s}.txt`, B.still(s).text());
  const all = [16, 20, 24, 32, 40, 48, 64, 256].map(s => [s, s == 256 ? B.block(64).pic(B.pal).zoom(4) : B.block(s).pic(B.pal)]);
  // The big one is a PNG, the others are what every reader of icons knows: upside down, blue first, with an empty mask.
  const body = all.map(([s, p]) => {
    if (s == 256) return p.png();
    const h = Buffer.alloc(40), px = Buffer.alloc(s * s * 4), row = Math.ceil(s / 32) * 4, mask = Buffer.alloc(row * s);
    h.writeUInt32LE(40); h.writeInt32LE(s, 4); h.writeInt32LE(2 * s, 8); h.writeUInt16LE(1, 12); h.writeUInt16LE(32, 14); h.writeUInt32LE(px.length + mask.length, 20);
    for (let y = 0; y < s; y++) for (let x = 0; x < s; x++) { const i = (y * s + x) * 4, o = ((s - 1 - y) * s + x) * 4, [r, g, b, a] = p.d.subarray(i, i + 4); px.set([b, g, r, a], o); if (!a) mask[(s - 1 - y) * row + (x >> 3)] |= 128 >> (x & 7); }
    return Buffer.concat([h, px, mask]);
  });
  const head = Buffer.alloc(6 + 16 * all.length); head.writeUInt16LE(1, 2); head.writeUInt16LE(all.length, 4);
  let at = head.length; all.forEach(([s], i) => { const o = 6 + 16 * i; head[o] = head[o + 1] = s & 255; head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6); head.writeUInt32LE(body[i].length, o + 8); head.writeUInt32LE(at, o + 12); at += body[i].length; });
  writeFileSync(res + 'buttersmooth.ico', Buffer.concat([head, ...body]));
}
