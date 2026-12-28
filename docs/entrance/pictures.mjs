// Moving pictures and sheets from the films of the test `reel::coming::the_bar_comes`. The film is the bar alone; what is around
// it, in the file of the same name with .json, is drawn here: a desk, the taskbar of Windows and a maximised window.
//   node pictures.mjs <film.raw>[,<film.raw>…] <out.gif> [x y w h] [zoom]      one moving picture, one screen below the other
//   node pictures.mjs <film.raw>[,…] <out.png> [x y w h] [zoom] [ms, ms, …]    those moments, one below the other
//     `before=<film.raw>`: whose last picture is held while one copy makes way for the next
//     `cols=4`: so many moments beside each other, `step=30`: milliseconds from one moving picture to the next, `until=6000`: no further
// The films of the words of a song (`lyrics/film.rs`) have no desk around them, only a `ground`.
import { readFileSync, writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";

const [films, out, ...rest] = process.argv.slice(2);
const times = rest.find((a) => a.includes(",") && !a.includes("="))?.split(",").filter(Boolean).map(Number);
const n = rest.filter((a) => /^[\d.]+$/.test(a)).map(Number);
const read = (file) => {
  const b = readFileSync(file), [W, H, count] = [0, 4, 8].map((i) => b.readUInt32LE(i)), size = 4 + W * H * 4;
  const frames = Array.from({ length: count }, (_, i) => ({ ms: b.readFloatLE(12 + i * size), at: 16 + i * size }));
  return { b, W, H, frames, world: JSON.parse(readFileSync(file.replace(/raw$/, "json"), "utf8")) };
};
const screens = films.split(",").map(read);
const held = rest.find((a) => a.startsWith("before="))?.slice(7), before = held && read(held);
const { W, H } = screens[0], GAP = screens.length > 1 ? 10 : 0;
const [cx, cy, cw, ch] = n.length >= 4 ? n : [0, 0, W, H];
const option = (name, or) => Number(rest.find((a) => a.startsWith(name + "="))?.slice(name.length + 1) ?? or);
const zoom = n[4] ?? (n.length < 4 ? n[0] : 1) ?? 1;
const one = Math.floor(ch * zoom), [w, h] = [Math.floor(cw * zoom), (one + GAP) * screens.length - GAP];

// What a desk behind the bar might look like, a taskbar with some programs, and a page in a window.
const desk = (light, x, y) => {
  if (screens[0].world.ground) return screens[0].world.ground;
  const t = x / W, u = y / H;
  return light ? [206 - 24 * t, 219 - 12 * t - 6 * u, 232 - 4 * t] : [44 + 26 * t, 58 + 14 * t - 6 * u, 84 + 10 * t];
};
const APPS = [[90, 140, 240], [240, 170, 70], [110, 200, 140], [220, 100, 110], [150, 130, 220]];
const taskbar = (light, x, y) => {
  const at = (x - (W / 2 - 110)) / 44, i = Math.floor(at), inside = (at - i) * 44;
  if (y === 0) return light ? [214, 214, 214] : [58, 58, 58];
  if (i >= 0 && i < 5 && inside >= 10 && inside < 34 && y >= 12 && y < 36) return APPS[i];
  if (x > W - 60 && x < W - 16 && ((y > 14 && y < 18) || (y > 28 && y < 32))) return light ? [70, 70, 70] : [225, 225, 225];
  return light ? [238, 240, 243] : [28, 30, 34];
};
const page = (light, x, up) => {
  // Lines of text that move with its lower edge.
  const line = up % 16 >= 6 && up % 16 < 9 && x > 40 && x < 40 + 900 - ((Math.floor(up / 16) * 137) % 300);
  if (up === 0) return light ? [200, 200, 200] : [70, 74, 80];
  return line ? (light ? [170, 174, 180] : [96, 102, 112]) : light ? [252, 252, 252] : [38, 41, 47];
};
const opacity = (list, ms) => {
  const i = list.findLastIndex((p) => p[0] <= ms), [a, b] = [list[Math.max(i, 0)], list[i + 1]];
  return i < 0 || !b ? a[1] : a[1] + ((b[1] - a[1]) * (ms - a[0])) / (b[0] - a[0]);
};
// Where the bar goes it is there before.
const seen = ({ frames }, ms) => frames.findLast((f) => f.ms <= ms) ?? (frames[0].ms <= 1 ? frames[0] : undefined);
function paint(px, s, ms, top) {
  const { b, world } = s, f = seen(s, ms), { light } = world;
  const bar = opacity(world.taskbar, ms), room = world.room.findLast((r) => r[0] <= Math.max(ms, 0))[1];
  const old = before && ms < world.hold ? before.frames.at(-1) : null;
  for (let y = 0; y < one; y++)
    for (let x = 0; x < w; x++) {
      const [sx, sy] = [cx + Math.floor(x / zoom), cy + Math.floor(y / zoom)], up = H - 1 - sy;
      let c = world.window && up >= room ? page(light, sx, up - room) : desk(light, sx, sy);
      const over = (d, a) => (c = c.map((v, i) => v * (1 - a) + d[i] * a));
      const film = (b, f) => {
        const at = f.at + (sy * W + sx) * 4, k = 1 - b[at + 3] / 255;
        c = c.map((v, i) => Math.min(255, b[at + 2 - i] + v * k));
      };
      if (up < 48 && bar > 0) over(taskbar(light, sx, 47 - up), bar);
      if (old && up < 42) film(before.b, old);
      if (f) film(b, f);
      for (let i = 0; i < 3; i++) px[((top + y) * w + x) * 3 + i] = Math.round(c[i]);
    }
}
function picture(ms) {
  const px = new Uint8Array(w * h * 3).fill(screens[0].world.light ? 255 : 12);
  screens.forEach((s, i) => paint(px, s, ms, i * (one + GAP)));
  return px;
}

function png(w, h, rgb) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]), all = Buffer.alloc(body.length + 8);
    all.writeUInt32BE(data.length, 0), body.copy(all, 4), all.writeUInt32BE(crc32(body), body.length + 4);
    return all;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0), head.writeUInt32BE(h, 4), head.set([8, 2, 0, 0, 0], 8);
  const rows = Buffer.alloc(h * (w * 3 + 1));
  for (let y = 0; y < h; y++) rows.set(rgb.subarray(y * w * 3, (y + 1) * w * 3), y * (w * 3 + 1) + 1);
  return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), chunk("IHDR", head), chunk("IDAT", deflateSync(rows, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
}

/** 255 colours for all of the pictures, by halving the box with the longest side that matters. */
function palette(all) {
  const seen = new Map();
  for (const p of all) for (let i = 0; i < p.length; i += 3) {
    const k = ((p[i] >> 2) << 12) | ((p[i + 1] >> 2) << 6) | (p[i + 2] >> 2);
    seen.set(k, (seen.get(k) ?? 0) + 1);
  }
  const box = (list) => {
    const lo = [64, 64, 64], hi = [0, 0, 0];
    let many = 0;
    for (const c of list) {
      many += Math.sqrt(c.n);
      for (let i = 0; i < 3; i++) (lo[i] = Math.min(lo[i], c.v[i])), (hi[i] = Math.max(hi[i], c.v[i]));
    }
    const long = [0, 1, 2].reduce((a, i) => (hi[i] - lo[i] > hi[a] - lo[a] ? i : a), 0);
    return { list, long, worth: (hi[long] - lo[long]) * Math.sqrt(many) };
  };
  const boxes = [box([...seen].map(([k, n]) => ({ v: [k >> 12, (k >> 6) & 63, k & 63], n })))];
  while (boxes.length < 255) {
    const i = boxes.reduce((a, b, i) => (b.worth > boxes[a].worth ? i : a), 0), { list, long } = boxes[i];
    if (list.length < 2 || !boxes[i].worth) break;
    list.sort((a, b) => a.v[long] - b.v[long]);
    let half = list.reduce((s, c) => s + Math.sqrt(c.n), 0) / 2, cut = 0;
    while (cut < list.length - 1 && half > 0) half -= Math.sqrt(list[cut++].n);
    cut = Math.max(1, cut);
    boxes.splice(i, 1, box(list.slice(0, cut)), box(list.slice(cut)));
  }
  const colours = boxes.map(({ list }) => {
    const all = list.reduce((s, c) => s + c.n, 0);
    return [0, 1, 2].map((i) => Math.min(255, Math.round((list.reduce((s, c) => s + c.v[i] * c.n, 0) / all) * 4 + 2)));
  });
  const near = new Map();
  const find = (r, g, b) => {
    const k = (r << 16) | (g << 8) | b;
    if (!near.has(k)) {
      let best = 0, least = Infinity;
      colours.forEach((c, i) => {
        const d = 2 * (c[0] - r) ** 2 + 4 * (c[1] - g) ** 2 + 3 * (c[2] - b) ** 2;
        if (d < least) (least = d), (best = i);
      });
      near.set(k, best);
    }
    return near.get(k);
  };
  return { colours, find };
}
function lzw(px) {
  const out = [];
  let bits = 0, held = 0, wide = 9, next = 258, codes = new Map();
  const put = (c) => {
    held |= c << bits, bits += wide;
    while (bits >= 8) out.push(held & 255), (held >>= 8), (bits -= 8);
  };
  put(256);
  let now = px[0];
  for (let i = 1; i < px.length; i++) {
    const k = now * 256 + px[i], known = codes.get(k);
    if (known !== undefined) {
      now = known;
      continue;
    }
    put(now), codes.set(k, next);
    if (next++ === 1 << wide) wide++;
    if (next > 4095) put(256), (codes = new Map()), (next = 258), (wide = 9);
    now = px[i];
  }
  put(now), put(257);
  if (bits) out.push(held & 255);
  const parts = [8];
  for (let i = 0; i < out.length; i += 255) parts.push(Math.min(255, out.length - i), ...out.slice(i, i + 255));
  return [...parts, 0];
}
function gif() {
  // As fast as a GIF can be: fifty in a second. Before that it rests for a second as everything was, and at the end once more.
  const step = option("step", 20), last = Math.min(option("until", Infinity), Math.max(...screens.map((s) => s.frames.at(-1).ms)));
  const end = Math.ceil(last / step) * step, list = [picture(-1)];
  for (let ms = 0; ms <= end; ms += step) list.push(picture(ms));
  const { colours, find } = palette(list);
  const word = (v) => [v & 255, v >> 8], none = 255;
  const out = [...Buffer.from("GIF89a"), ...word(w), ...word(h), 0xf7, 0, 0];
  for (let i = 0; i < 256; i++) out.push(...(colours[i] ?? [0, 0, 0]));
  out.push(0x21, 0xff, 11, ...Buffer.from("NETSCAPE2.0"), 3, 1, 0, 0, 0);
  const parts = [Buffer.from(out)];
  let was = null, frame = null;
  const flush = () => {
    if (!frame) return;
    const { x0, y0, x1, y1, px, hold } = frame;
    parts.push(Buffer.from([0x21, 0xf9, 4, 0x05, ...word(hold), none, 0, 0x2c, ...word(x0), ...word(y0), ...word(x1 - x0), ...word(y1 - y0), 0, ...lzw(px)]));
  };
  list.forEach((p, i) => {
    const now = new Uint8Array(w * h);
    for (let j = 0; j < now.length; j++) now[j] = find(p[j * 3], p[j * 3 + 1], p[j * 3 + 2]);
    let [x0, y0, x1, y1] = was ? [w, h, 0, 0] : [0, 0, w, h];
    if (was) for (let j = 0; j < now.length; j++) if (now[j] !== was[j]) {
      const x = j % w, y = (j - x) / w;
      (x0 = Math.min(x0, x)), (y0 = Math.min(y0, y)), (x1 = Math.max(x1, x + 1)), (y1 = Math.max(y1, y + 1));
    }
    if (x1 <= x0) return void (frame.hold += step / 10);
    flush();
    const px = new Uint8Array((x1 - x0) * (y1 - y0));
    for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
      const j = y * w + x;
      px[(y - y0) * (x1 - x0) + x - x0] = was && now[j] === was[j] ? none : now[j];
    }
    frame = { x0, y0, x1, y1, px, hold: i ? step / 10 : 100 }, (was = now);
  });
  frame.hold = 180, flush();
  return Buffer.concat([...parts, Buffer.from([0x3b])]);
}

if (out.endsWith(".gif")) writeFileSync(out, gif());
else {
  const list = (times ?? screens[0].frames.map((f) => f.ms)).map(picture), cols = option("cols", 1), W = (w + 6) * cols - 6, H = (h + 6) * Math.ceil(list.length / cols);
  const all = new Uint8Array(W * H * 3).fill(255);
  list.forEach((p, i) => {
    for (let y = 0; y < h; y++) all.set(p.subarray(y * w * 3, (y + 1) * w * 3), ((Math.floor(i / cols) * (h + 6) + y) * W + (i % cols) * (w + 6)) * 3);
  });
  writeFileSync(out, png(W, H, all));
}
