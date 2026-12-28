// Films of the button as the program itself shows it, out of what `film::start_shown` leaves behind:
// node docs/identity/start-motion/built.mjs <SMOOTH_FILM>/shown
import { readdirSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Pic } from '../src/px.mjs';
import { gif } from './gif.mjs';
const from = process.argv[2], to = fileURLToPath(new URL('built/', import.meta.url)), TICK = 20, END = 3300;
mkdirSync(to, { recursive: true });
const take = async (way, scale, look) => {
  const names = readdirSync(from).filter(n => n.startsWith(`${way}-${scale}-${look}-`)).sort();
  return Promise.all(names.map(async n => [+n.slice(-8, -4), await Pic.load(`${from}/${n}`)]));
};
// One above the other, each pixel of the screen `zoom` times as large.
async function film(name, zoom, rows) {
  const all = [], frames = [];
  for (const r of rows) all.push(await take(...r));
  // The button and the two icons after it.
  const wide = all[0][0][1].w, w = Math.round(wide * 0.68), h = all.map(a => a[0][1].h);
  let was = '';
  for (let t = 0; t < END; t += TICK) {
    const at = all.map(a => Math.max(0, a.findLastIndex(f => f[0] <= t))), now = at.join();
    if (now == was) { frames.at(-1)[0] += TICK; continue; }
    was = now;
    const o = new Pic(w * zoom, h.reduce((a, b) => a + b) * zoom);
    let top = 0;
    all.forEach((a, k) => {
      const p = a[at[k]][1];
      for (let y = 0; y < p.h * zoom; y++) for (let x = 0; x < w * zoom; x++) {
        const i = ((y / zoom | 0) * wide + (x / zoom | 0)) * 4, j = ((top + y) * o.w + x) * 4;
        for (let c = 0; c < 4; c++) o.d[j + c] = p.d[i + c];
      }
      top += p.h * zoom;
    });
    frames.push([TICK, o]);
  }
  gif(to + name, frames, []);
}
await film('fonte-100.gif', 4, [['melt', 100, 'dark'], ['melt', 100, 'light']]);
await film('fonte-150.gif', 3, [['melt', 150, 'dark'], ['melt', 150, 'light']]);
await film('fonte-100-real-size.gif', 1, [['melt', 100, 'dark'], ['melt', 100, 'light']]);
await film('fonte-150-real-size.gif', 1, [['melt', 150, 'dark'], ['melt', 150, 'light']]);
await film('all-100.gif', 3, ['melt', 'paper', 'slice', 'soft', 'curl'].map(w => [w, 100, 'dark']));
