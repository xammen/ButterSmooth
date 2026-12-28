// A looping GIF from pictures of one size. `keep` are colours that must stay exact; the rest takes the commonest that fit.
import { writeFileSync } from 'node:fs';
export function gif(file, frames, keep) {
  const { w, h } = frames[0][1], id = (d, i) => d[i] << 16 | d[i + 1] << 8 | d[i + 2], count = new Map();
  for (const [, p] of frames) for (let i = 0; i < p.d.length; i += 4) count.set(id(p.d, i), (count.get(id(p.d, i)) ?? 0) + 1);
  const table = [...new Set(keep.map(c => parseInt(c.slice(1), 16)))], apart = (a, b) => Math.abs((a >> 16) - (b >> 16)) + Math.abs((a >> 8 & 255) - (b >> 8 & 255)) + Math.abs((a & 255) - (b & 255));
  const often = [...count].sort((a, b) => b[1] - a[1]).map(c => c[0]);
  for (const gap of [24, 14, 8, 0]) for (const c of often) if (table.length < 256 && table.every(t => apart(t, c) > gap)) table.push(c);
  while (table.length < 256) table.push(0);
  const near = new Map(often.map(c => [c, table.reduce((b, t, i) => apart(t, c) < apart(table[b], c) ? i : b, 0)]));
  const out = [Buffer.from('GIF89a'), Buffer.from([w & 255, w >> 8, h & 255, h >> 8, 0xf7, 0, 0]), Buffer.from(table.flatMap(c => [c >> 16, c >> 8 & 255, c & 255])), Buffer.from([0x21, 0xff, 11, ...Buffer.from('NETSCAPE2.0'), 3, 1, 0, 0, 0])];
  let last;
  for (const [ms, p] of frames) {
    const px = new Uint8Array(w * h); for (let i = 0; i < px.length; i++) px[i] = near.get(id(p.d, i * 4));
    // Only what has changed.
    let x0 = w, y0 = h, x1 = 0, y1 = 0; for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (!last || last[y * w + x] != px[y * w + x]) { x0 = Math.min(x0, x); x1 = Math.max(x1, x + 1); y0 = Math.min(y0, y); y1 = Math.max(y1, y + 1); }
    if (x1 <= x0) [x0, y0, x1, y1] = [0, 0, 1, 1];
    last = px; const cs = ms / 10, W = x1 - x0, H = y1 - y0, two = v => [v & 255, v >> 8];
    out.push(Buffer.from([0x21, 0xf9, 4, 4, ...two(cs), 0, 0, 0x2c, ...two(x0), ...two(y0), ...two(W), ...two(H), 0, 8]));
    const bytes = []; let acc = 0, bits = 0, size = 9, next = 258, dict = new Map(); const put = c => { acc |= c << bits; bits += size; while (bits >= 8) { bytes.push(acc & 255); acc >>>= 8; bits -= 8; } };
    put(256); let cur = -1;
    for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) { const c = px[y * w + x]; if (cur < 0) { cur = c; continue; } const key = cur << 8 | c, hit = dict.get(key); if (hit != null) { cur = hit; continue; } put(cur); if (next < 4096) { dict.set(key, next++); if (next > 1 << size && size < 12) size++; } else { put(256); dict = new Map(); next = 258; size = 9; } cur = c; }
    put(cur); put(257); if (bits) bytes.push(acc & 255);
    for (let i = 0; i < bytes.length; i += 255) { const b = bytes.slice(i, i + 255); out.push(Buffer.from([b.length, ...b])); } out.push(Buffer.from([0]));
  }
  out.push(Buffer.from([0x3b])); writeFileSync(file, Buffer.concat(out));
}
