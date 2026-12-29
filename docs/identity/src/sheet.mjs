// The icon of the program as Windows gets it, on the dark and the light ground of Task Manager: at its true size, and enlarged.
// node sheet.mjs out.png
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Pic } from './px.mjs';
const d = readFileSync(fileURLToPath(new URL('../../../crates/shell/res/buttersmooth.ico', import.meta.url)));
const all = Array.from({ length: d.readUInt16LE(4) }, (_, i) => {
  const at = d.readUInt32LE(18 + 16 * i), s = d[6 + 16 * i] || 256;
  if (s == 256) { const f = join(mkdtempSync(join(tmpdir(), 'buttersmooth-icon-')), 'i.png'); writeFileSync(f, d.subarray(at)); return Pic.load(f); }
  const p = new Pic(s, s);
  for (let y = 0; y < s; y++) for (let x = 0; x < s; x++) { const o = at + 40 + ((s - 1 - y) * s + x) * 4; p.d.set([d[o + 2], d[o + 1], d[o], d[o + 3]], (y * s + x) * 4); }
  return p;
});
const shown = all.filter(p => [16, 20, 24, 32, 48, 256].includes(p.w)), W = 1500, H = 560, out = new Pic(W, 2 * H);
['#191919', '#f3f3f3'].forEach((ground, n) => {
  out.fill(0, n * H, W, H, ground);
  let x = 30;
  for (const p of shown) { out.draw(p, x, n * H + 20 + (p.w == 256 ? 0 : 24 - (p.w >> 1))); x += p.w + 30; }
  x = 30;
  for (const p of shown.filter(p => p.w < 256)) { const k = Math.floor(240 / p.w); out.draw(p, x, n * H + 300, k); x += p.w * k + 40; }
});
out.save(process.argv[2]);
