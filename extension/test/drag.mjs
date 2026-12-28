// The real drag of our folder onto the extensions page, with developer mode off and on. Nothing is seen and no pointer moves.
//   cargo build -p smooth-platform --example onto_a_page
//   node extension/test/drag.mjs <browser.exe> <onto_a_page.exe> on|off [folder for pictures]
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { developer, open, ours, pageOf, sleep } from './desk.mjs';

const [exe, dragger, how, pictures] = process.argv.slice(2), name = pageOf(exe).split(':')[0];
const folder = join(mkdtempSync(join(tmpdir(), 'smooth-ext-')), 'ButterSmooth');
cpSync(resolve(import.meta.dirname, '..'), folder, { recursive: true, filter: f => !/[\\/]test([\\/]|$)/.test(f) });
const b = await open(exe);
const p = await b.tab(pageOf(exe));
const on = how !== 'off';
await developer(p, on);
await sleep(500);
const r = spawnSync(dragger, [b.desk, folder, '700', '560', 'Extensions'], { encoding: 'utf8' });
await sleep(1500);
const tabs = (await b.tabs()).filter(t => t.type === 'page').map(t => t.title);
// With developer mode off the browser opens the folder as a list of files instead, and our page may not answer any more.
const has = await Promise.race([ours(p).catch(() => null), sleep(1500).then(() => null)]);
console.log(`${name}, developer mode ${on ? 'on' : 'off'}:\n  ${(r.stdout + r.stderr).trim().replaceAll('\n', '\n  ')}\n  loaded: ${has}\n  tabs: ${tabs.join(' | ')}`);
if (pictures) await Promise.race([p.picture(join(pictures, `drag-${name}-${on ? 'on' : 'off'}.png`)).catch(() => {}), sleep(3000)]);
await b.end();
process.exit(on === /ENABLED/.test(has ?? '') ? 0 : 1);
