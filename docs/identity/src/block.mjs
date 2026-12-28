// The logo, the icon and the mark of Start: one closed block of butter, half still in its paper.
// Every size is set for itself; the three positions of the paper have the same outline, so one can fade into the next.
import { Grid } from './px.mjs';
import { box, pal } from './butter.mjs';
export { pal };
/** On light glass the lightest edge would be gone. */
export const onLight = { ...pal, a: '#ffe58c', w: '#d6e9fb' };
/** Paper steps, height of the checks, and how far the edge is torn, by size. */
const LOOK = n => ({ cut: Math.round(n / 26 * 7) / 2, sq: n < 34 ? 2 : n < 46 ? 3 : 4, high: n < 20 ? 3 : Math.round(n / 8), foot: n < 32 ? 1 : 2, torn: n < 20 ? [0] : n < 32 ? [0, 0, .5, .5] : n < 46 ? [0, .5, 1, .5] : [0, .5, 1, 1, .5, .5] });
export const SIZES = [16, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 48, 52, 56, 64];
/** state: 0 at rest, 1 pointed at, 2 open. The paper goes back a notch each time. */
export function block(n, state = 0) {
  const g = new Grid(n), half = n / 2, L = Math.ceil(half / 2), D = half - L, H = half, { cut, sq, high, foot, torn } = LOOK(n);
  const back = state * Math.max(1, Math.round(n / 26)) / 2;
  box(g, 0, D, L, D, H, (f, p, q, rear, front) => {
    if (f == 'end') return q >= H - foot ? 'f' : q < 1 ? 'c' : p < .5 ? 'd' : 'e';
    const tear = cut - back + torn[(f == 'side' ? n < 32 ? q : q >> 1 : Math.floor(q * (n < 32 ? 2 : 1))) % torn.length];
    if (p >= tear + .5) return f == 'top' ? (rear || front ? 'a' : 'b') : q >= H - foot ? 'e' : q < 1 ? 'c' : 'd';
    if (p >= tear - (n < 20 ? 0 : .5)) return f == 'top' ? 'w' : 'p';
    if (f == 'top') return (Math.floor((p + back) / sq) + Math.floor(q / sq)) & 1 ? 'n' : 'o';
    return (Math.floor((p + back) / sq) + Math.floor(q / high)) & 1 ? 'm' : 'l';
  });
  return g;
}
/** What is left to look at where there is nothing: the block, the block on its dish, and the empty dish. */
export function still(kind) {
  const g = new Grid(48, 32);
  if (kind == 'whole') return g.stamp(block(32), 8, 0);
  // The dish: a blue rim, white china inside, and the shade of the rim on it.
  box(g, 2, 17, 11, 11, 3, (f, p, q) => f == 'side' ? (q > 1 ? 'l' : 'm') : f == 'end' ? (q > 1 ? 'm' : 'n') : p < 1 || q < 1 || p >= 10 || q >= 10 ? 'o' : p < 2 || q >= 9 ? 'p' : 'w');
  if (kind == 'dish') for (const [x, y, c] of [[17, 19, 'bc/ee'], [28, 21, 'bc/ee'], [25, 14, 'bbc/ddg/eg '], [22, 23, 'e'], [33, 17, 'e']]) g.put(x, y, c);
  else g.stamp(block(22), 13, 1);
  return g;
}
export const stills = ['whole', 'slice', 'dish'];
