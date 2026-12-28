// A very small pixel studio: grids of palette letters, PNG in and out. No dependencies.
import { deflateSync, inflateSync } from 'node:zlib';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname } from 'node:path';

const T = new Uint32Array(256).map((_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
const crc = b => { let c = ~0; for (const x of b) c = T[(c ^ x) & 255] ^ (c >>> 8); return ~c >>> 0; };
const chunk = (t, d) => { const b = Buffer.alloc(12 + d.length); b.writeUInt32BE(d.length); b.write(t, 4); d.copy(b, 8); b.writeUInt32BE(crc(b.subarray(4, 8 + d.length)), 8 + d.length); return b; };

/** RGBA picture. */
export class Pic {
  constructor(w, h, d) { this.w = w; this.h = h; this.d = d ?? Buffer.alloc(w * h * 4); }
  static hex(s) { const n = s.slice(1); return [0, 2, 4, 6].map(i => i < n.length ? parseInt(n.slice(i, i + 2), 16) : 255); }
  fill(x0, y0, w, h, c) { const p = typeof c == 'string' ? Pic.hex(c) : c; for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) this.over(x, y, p); return this; }
  over(x, y, [r, g, b, a]) {
    if (x < 0 || y < 0 || x >= this.w || y >= this.h || !a) return;
    const i = (y * this.w + x) * 4, d = this.d, A = a / 255, B = d[i + 3] / 255 * (1 - A), o = A + B;
    d[i] = (r * A + d[i] * B) / o; d[i + 1] = (g * A + d[i + 1] * B) / o; d[i + 2] = (b * A + d[i + 2] * B) / o; d[i + 3] = o * 255;
  }
  draw(p, x0, y0, k = 1) { for (let y = 0; y < p.h * k; y++) for (let x = 0; x < p.w * k; x++) { const i = ((y / k | 0) * p.w + (x / k | 0)) * 4; this.over(x0 + x, y0 + y, p.d.subarray(i, i + 4)); } return this; }
  zoom(k) { return new Pic(this.w * k, this.h * k).draw(this, 0, 0, k); }
  crop(x0, y0, w, h) { const o = new Pic(w, h); for (let y = 0; y < h; y++) this.d.copy(o.d, y * w * 4, ((y + y0) * this.w + x0) * 4, ((y + y0) * this.w + x0 + w) * 4); return o; }
  png() { const r = Buffer.alloc(this.h * (this.w * 4 + 1)); for (let y = 0; y < this.h; y++) this.d.copy(r, y * (this.w * 4 + 1) + 1, y * this.w * 4, (y + 1) * this.w * 4);
    const h = Buffer.alloc(13); h.writeUInt32BE(this.w); h.writeUInt32BE(this.h, 4); h[8] = 8; h[9] = 6;
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', h), chunk('IDAT', deflateSync(r, { level: 9 })), chunk('IEND', Buffer.alloc(0))]); }
  save(f) { mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, this.png()); return this; }
  static load(f) { const b = readFileSync(f); let i = 8, z = [], w, h, ch; while (i < b.length) { const n = b.readUInt32BE(i), t = b.toString('latin1', i + 4, i + 8), d = b.subarray(i + 8, i + 8 + n); if (t == 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); ch = d[9] == 6 ? 4 : 3; } if (t == 'IDAT') z.push(d); i += 12 + n; }
    const r = inflateSync(Buffer.concat(z)), s = w * ch, q = Buffer.alloc(h * s);
    for (let y = 0; y < h; y++) { const f = r[y * (s + 1)]; for (let x = 0; x < s; x++) { const a = x >= ch ? q[y * s + x - ch] : 0, u = y ? q[(y - 1) * s + x] : 0, c = x >= ch && y ? q[(y - 1) * s + x - ch] : 0, p = a + u - c; const pa = Math.abs(p - a), pb = Math.abs(p - u), pc = Math.abs(p - c);
      q[y * s + x] = r[y * (s + 1) + 1 + x] + [0, a, u, (a + u) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? u : c][f]; } }
    if (ch == 4) return new Pic(w, h, q); const o = new Pic(w, h); for (let j = 0; j < w * h; j++) { q.copy(o.d, j * 4, j * 3, j * 3 + 3); o.d[j * 4 + 3] = 255; } return o; }
}

/** Grid of letters; '.' is nothing. */
export class Grid {
  constructor(w, h = w) { this.w = w; this.h = h; this.a = Array.from({ length: h }, () => Array(w).fill('.')); }
  static of(s) { const l = s.trim().split('\n').map(x => x.trim()); const g = new Grid(Math.max(...l.map(x => x.length)), l.length); l.forEach((r, y) => [...r].forEach((c, x) => g.a[y][x] = c)); return g; }
  get(x, y) { return this.a[y]?.[x] ?? '.'; }
  set(x, y, c) { if (c && x >= 0 && y >= 0 && x < this.w && y < this.h) this.a[y][x] = c; return this; }
  put(x, y, s) { s.split('/').forEach((r, j) => [...r].forEach((c, i) => c != ' ' && this.set(x + i, y + j, c))); return this; }
  poly(pts, c) { for (let y = 0; y < this.h; y++) for (let x = 0; x < this.w; x++) { let on = false; const px = x + .5, py = y + .5; for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) { const [ax, ay] = pts[i], [bx, by] = pts[j]; if (ay > py != by > py && px < (bx - ax) * (py - ay) / (by - ay) + ax) on = !on; } if (on) this.set(x, y, typeof c == 'function' ? c(x, y) : c); } return this; }
  /** A band of a width along a curve; c may look at how far along (0-1) and how far aside (-1..1) a pixel is. */
  band(pts, w, c, n = 400) { const best = new Map(); const seg = pts.length - 1; const P = t => { const s = Math.min(seg - 1e-9, t * seg), i = s | 0, f = s - i, g = k => pts[Math.max(0, Math.min(seg, k))]; const [a, b, d, e] = [g(i - 1), g(i), g(i + 1), g(i + 2)]; return [0, 1].map(k => .5 * (2 * b[k] + (d[k] - a[k]) * f + (2 * a[k] - 5 * b[k] + 4 * d[k] - e[k]) * f * f + (3 * b[k] - a[k] - 3 * d[k] + e[k]) * f ** 3)); };
    for (let k = 0; k <= n; k++) { const t = k / n, [x, y] = P(t), [u, v] = P(Math.min(1, t + .002)), [q, s] = P(Math.max(0, t - .002)); const l = Math.hypot(u - q, v - s) || 1, nx = -(v - s) / l, ny = (u - q) / l; for (let Y = Math.floor(y - w); Y <= y + w; Y++) for (let X = Math.floor(x - w); X <= x + w; X++) { const dx = X + .5 - x, dy = Y + .5 - y, d = Math.hypot(dx, dy); if (d > w / 2) continue; const key = X + ',' + Y; if (!(best.get(key)?.[0] <= d)) best.set(key, [d, t, (dx * nx + dy * ny) / (w / 2)]); } }
    for (const [k, [, t, s]] of best) { const [x, y] = k.split(',').map(Number); this.set(x, y, typeof c == 'function' ? c(t, s, x, y) : c); } return this; }
  /** Puts a line around whatever is there. */
  rim(c, diag = false) { const s = this.a.map(r => r.slice()); for (let y = 0; y < this.h; y++) for (let x = 0; x < this.w; x++) if (s[y][x] == '.') { const n = [[1, 0], [-1, 0], [0, 1], [0, -1], ...(diag ? [[1, 1], [-1, 1], [1, -1], [-1, -1]] : [])].map(([i, j]) => s[y + j]?.[x + i] ?? '.').filter(v => v != '.'); if (n.length) this.set(x, y, typeof c == 'function' ? c(n[0], x, y) : c); } return this; }
  stamp(g, x0, y0) { g.a.forEach((r, y) => r.forEach((c, x) => c != '.' && this.set(x0 + x, y0 + y, c))); return this; }
  text() { return this.a.map(r => r.join('')).join('\n') + '\n'; }
  pic(pal) { const p = new Pic(this.w, this.h); this.a.forEach((r, y) => r.forEach((c, x) => { if (c == '.') return; if (!pal[c]) throw `no colour ${c}`; p.over(x, y, Pic.hex(pal[c])); })); return p; }
}
