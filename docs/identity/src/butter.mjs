// A - the butter. Everything is set on a 2:1 pixel slope.
import { Grid } from './px.mjs';
export const pal = {
  // butter: glint, top, edge, side, end, foot
  a: '#fffbe6', b: '#fff0b0', c: '#ffe58c', d: '#fdd96e', e: '#f2bf52', f: '#cc9033', g: '#dda543',
  // paper: the blues, and its white inside
  l: '#14309a', m: '#1f56d6', n: '#3b8cf5', o: '#74c0fc', p: '#b5d9f7', w: '#f4fbff',
};
/** A box: (x,y) is the left corner of its top; long and deep in steps of 2x1, high in pixels. */
export function box(g, x, y, long, deep, high, paint) {
  for (let z = high - 1; z >= 0; z--) {
    for (let v = 0; v < deep; v++) for (let i = 0; i < 2; i++) g.set(x + 2 * long + 2 * v + i, y + long - v + z, paint('end', v + i / 2, z));
    for (let u = 0; u < long; u++) for (let i = 0; i < 2; i++) g.set(x + 2 * u + i, y + u + 1 + z, paint('side', u + i / 2, z));
  }
  for (let X = 0; X < 2 * (long + deep); X++) for (let Y = -deep; Y <= long; Y++) {
    const s = X >> 1, lo = s < deep ? -s : s - 2 * deep, hi = s < long ? s : 2 * long - s - 1;
    if (Y >= lo && Y <= hi) g.set(x + X, y + Y, paint('top', (s + Y) / 2, (s - Y) / 2, Y == lo, Y == hi));
  }
}
const cream = (deep, high, foot, near) => (f, p, q, back, front) =>
  f == 'top' ? (back || front ? 'a' : 'b') : f == 'side' ? (q >= high - foot ? 'e' : q < 1 || p >= near ? 'c' : 'd') : q >= high - foot ? 'f' : q < 1 || (p < .5 && deep > 5) ? 'd' : 'e';
/** Every size has its own measures: long, deep, high, where the paper ends, slice, gap, squares of the paper (steps, and pixels down). */
const SET = {
  64: { x: 3, y: 15, L: 14, D: 9, H: 23, cut: 8, t: 3, gap: 2, sq: 3, sh: 5, foot: 2 },
  48: { x: 2, y: 11, L: 10, D: 7, H: 19, cut: 6, t: 2, gap: 2, sq: 3, sh: 4, foot: 1 },
  40: { x: 2, y: 9, L: 9, D: 6, H: 16, cut: 5, t: 2, gap: 1, sq: 2, sh: 4, foot: 1 },
  36: { x: 2, y: 9, L: 8, D: 5, H: 14, cut: 5, t: 2, gap: 1, sq: 2, sh: 4, foot: 1 },
  32: { x: 1, y: 7, L: 7, D: 5, H: 13, cut: 4, t: 2, gap: 1, sq: 2, sh: 4, foot: 1 },
  30: { x: 1, y: 7, L: 7, D: 5, H: 12, cut: 4, t: 1, gap: 1, sq: 2, sh: 4, foot: 1 },
};
/** The slice has letters of its own, so that it alone can have a colour. */
const LIVE = { a: 'A', b: 'B', c: 'C', d: 'D', e: 'E', f: 'F' };
for (const c in LIVE) pal[LIVE[c]] = pal[c];
/** open: how many steps further the slice has slid; whole: not cut yet. */
export function make(size, { open: state = 0, whole = false } = {}) {
  if (!SET[size]) return small(size, state);
  const open = Math.round(state * size / 24);
  const g = new Grid(size + 2 * open, size + open), { x, y, L, D, H, cut, t, gap, sq, sh, foot } = SET[size];
  const long = whole ? L + t : L, c = cream(D, H, foot, long - .5);
  box(g, x, y, long, D, H, (f, p, q, back, front) => {
    const tear = cut + [0, .5, 1, .5][(f == 'side' ? q >> 1 : Math.floor(q)) % 4];
    if (f == 'end' && !whole) return q >= H - foot ? 'f' : 'g'; // in the shade of the slice
    if (f == 'end' || p >= tear + .5) return p < tear + 1.5 && f != 'end' ? (f == 'top' ? 'c' : 'e') : c(f, p, q, back, front);
    if (p >= tear - (size > 32 ? 1 : .5)) return f == 'top' ? 'w' : 'p';
    if (f == 'top') return (Math.floor(p / sq) + Math.floor(q / sq)) % 2 ? 'n' : 'o';
    return (Math.floor(p / sq) + Math.floor(q / sh)) % 2 ? 'm' : 'l';
  });
  if (size == 64) g.set(x, y + 1, '.').set(x, y + H, '.');
  if (!whole) box(g, x + 2 * (L + gap + open), y + L + gap + open, t, D, H, (...a) => LIVE[cream(D, H, foot, t - .5)(...a)]);
  return g;
}
/** Below 30 pixels squares on the paper are only noise: a low stick, a plain blue wrapper, one slice. */
const SMALL = { 24: { x: 1, y: 6, L: 6, D: 4, H: 8, cut: 3, t: 1 }, 20: { x: 0, y: 5, L: 5, D: 3, H: 8, cut: 2, t: 1 }, 16: { x: 0, y: 4, L: 4, D: 2, H: 7, cut: 2, t: 1 } };
function small(size, state) {
  const open = Math.round(state * size / 24), g = new Grid(size + 2 * open, size + open), { x, y, L, D, H, cut, t } = SMALL[size];
  box(g, x, y, L, D, H, (f, p, q, back, front) => f == 'end' ? 'g' : p < cut ? (f == 'top' ? 'o' : q >= H - 1 ? 'l' : 'm') : f == 'top' ? (back || front ? 'a' : 'b') : q >= H - 1 ? 'e' : 'd');
  box(g, x + 2 * (L + 1 + open), y + L + 1 + open, t, D, H, (f, p, q) => f == 'top' ? 'A' : q >= H - 1 ? 'F' : f == 'side' ? 'D' : 'E');
  return g;
}
/** The quiet mark, for Start: the bare stick with two slices off it. What stays has small letters, the slice that
 *  slides has large ones. The left corner of the top, then long, deep, high, how thick a slice is, and the gap. */
const MARK = { 16: [1, 5, 2, 2, 5, 1, 1], 20: [1, 6, 3, 2, 6, 1, 1], 24: [1, 7, 4, 3, 7, 1, 1], 30: [1, 8, 5, 4, 8, 1, 1], 36: [1, 9, 5, 4, 10, 2, 1], 48: [2, 12, 7, 6, 13, 2, 2] };
export const marks = Object.keys(MARK).map(Number);
/** state: how far the last slice has slid; 2 is all the way. */
export function mark(size, state = 0) {
  const open = Math.round(state * size / 24), g = new Grid(size + 2 * open, size + open), [x, y, L, D, H, t, gap] = MARK[size], n = L + 2 * gap + t;
  const c = (f, p, q, back, front) => f == 'top' ? (back || front ? 'a' : 'b') : f == 'side' ? (q >= H - 1 ? 'e' : 'd') : q >= H - 1 ? 'f' : 'g';
  box(g, x, y, L, D, H, c);
  box(g, x + 2 * (L + gap), y + L + gap, t, D, H, c);
  box(g, x + 2 * (n + open), y + n + open, t, D, H, (f, p, q) => f == 'top' ? 'A' : q >= H - 1 ? 'F' : f == 'side' ? 'D' : 'E');
  return g;
}
export const sizes = [64, 48, 40, 36, 32, 30, 24, 20, 16];
export const show = () => sizes.map(s => make(s));
/** What is left to look at where there is nothing: the stick not yet cut, one slice, and the empty dish. */
export function still(kind) {
  const g = new Grid(48, 32), butter = high => (f, p, q, back, front) => f == 'top' ? (back || front ? 'a' : 'b') : f == 'side' ? (q >= high - 1 ? 'e' : 'd') : q >= high - 1 ? 'f' : 'e';
  if (kind == 'whole') { // a long low stick, half out of its paper
    const c = butter(10);
    box(g, 3, 9, 13, 8, 10, (f, p, q, back, front) => {
      const tear = 6 + [0, .5, 1, .5][(f == 'side' ? q >> 1 : Math.floor(q)) % 4];
      if (f == 'end' || p >= tear + 1) return c(f, p, q, back, front);
      if (p >= tear) return f == 'top' ? 'w' : 'p';
      return (Math.floor(p / 2) + Math.floor(q / (f == 'top' ? 2 : 3))) % 2 ? (f == 'top' ? 'n' : 'm') : f == 'top' ? 'o' : 'l';
    });
    return g;
  }
  // The dish: a blue rim, white china inside, and the shade of the rim on it.
  box(g, 2, 15, 11, 11, 3, (f, p, q) => f == 'side' ? (q > 1 ? 'l' : 'm') : f == 'end' ? (q > 1 ? 'm' : 'n') : p < 1 || q < 1 || p >= 10 || q >= 10 ? 'o' : p < 2 || q >= 9 ? 'p' : 'w');
  if (kind == 'dish') for (const [x, y, c] of [[17, 17, 'bc/ee'], [28, 19, 'bc/ee'], [25, 12, 'bbc/ddg/eg.'], [22, 21, 'e'], [33, 15, 'e']]) g.put(x, y, c);
  else box(g, 11, 12, 6, 7, 5, butter(5));
  return g;
}
export const stills = ['whole', 'slice', 'dish'];
