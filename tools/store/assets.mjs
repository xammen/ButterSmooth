// The pictures Windows and the Store want, all from the block in docs/identity. Every size has a drawing of its own there, up to 64;
// above that one of them is taken at a whole multiple, never smoothed, with air around it.
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import * as B from '../../docs/identity/src/block.mjs';
import { Pic } from '../../docs/identity/src/px.mjs';

/** The largest block that fits into `room`. If one with more in it is nearly as large, that one. */
function fit(room) {
  const all = B.SIZES.filter(s => s <= room).map(s => ({ s, k: Math.floor(room / s) }));
  const most = Math.max(...all.map(({ s, k }) => s * k));
  return all.filter(({ s, k }) => s * k >= .95 * most).at(-1);
}
function on(canvas, share, pal = B.pal) {
  const { s, k } = fit(Math.round(canvas * share));
  const at = Math.floor((canvas - s * k) / 2);
  return new Pic(canvas, canvas).draw(B.block(s).pic(pal), at, at, k);
}

const SCALES = [100, 125, 150, 200, 400];
/** In the list of apps and on the taskbar. */
const TARGETS = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256];

export function assets(dir) {
  mkdirSync(dir, { recursive: true });
  const save = (name, pic) => pic.save(join(dir, `${name}.png`));
  for (const scale of SCALES) {
    const px = base => Math.round(base * scale / 100);
    save(`AppList.scale-${scale}`, on(px(44), 1));
    save(`MedTile.scale-${scale}`, on(px(150), .66));
    save(`StoreLogo.scale-${scale}`, on(px(50), 1));
  }
  for (const n of TARGETS) {
    save(`AppList.targetsize-${n}`, on(n, 1));
    save(`AppList.targetsize-${n}_altform-unplated`, on(n, 1));
    save(`AppList.targetsize-${n}_altform-lightunplated`, on(n, 1, B.onLight));
  }
}
/** For the page in the Store, uploaded by hand and not in the package. */
export const listing = file => on(300, .9).save(file);
