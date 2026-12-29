// The pictures of the bar and of some panels in these documents: node docs/pictures.mjs <ButterSmooth.exe> <empty folder>
// The icons and the wallpapers in them are the program's own stand-ins, see `stand.rs`.
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import { Pic } from './identity/src/px.mjs';
const [, , EXE, T] = process.argv, DOCS = fileURLToPath(new URL('.', import.meta.url)), run = promisify(execFile);
const todo = [];
let made = 0;
async function view(name, light, scale = 1.5) {
  const f = `${T}/${made++}.png`;
  await run(EXE, ['--render', name, f, 'fr', `scale=${scale}`, ...(light ? ['light'] : [])]);
  return Pic.load(f);
}
/** One below the other, or in `cols` columns; `cut` makes each smaller. */
function sheet(file, names, { light, scale, cols = 1, cut = p => p } = {}) {
  todo.push(async () => {
    const all = [];
    for (const n of names) all.push(cut(await view(n, light, scale)));
    const { w, h } = all[0], out = new Pic(w * cols, h * Math.ceil(all.length / cols));
    all.forEach((p, i) => out.draw(p, i % cols * w, Math.floor(i / cols) * h));
    out.save(DOCS + file);
  });
}
const both = (file, names, more) => [false, true].forEach(light => sheet(`${file}${file.endsWith('/') ? '' : '-'}${light ? 'light' : 'dark'}.png`, names, { ...more, light }));
const part = (x, y, w, h) => p => p.crop(x, y, w, h);

const limits = (size, more = '') => `widgets-w1574-status-music-ai.${size}-apps-limits.${more}`;
both('ai-limits/bar', [limits('compact', 'critical'), 'widgets-w1574-status-music-ai.normal-apps', limits('normal', 'critical'), limits('normal', 'critical-numbers'), limits('wide', 'critical')], { cut: part(0, 95, 2360, 100) });

const call = (size, state, more = '') => `widgets-w1440-music-apps-discord.${size}-status-call.${state}${more}`;
const states = ['on', 'muted', 'deafened', 'old'];
both('discord-widget/', [...['compact', 'normal', 'wide'].flatMap(s => states.map(k => call(s, k))), call('normal', 'none'), call('normal', 'none', '-unread'), call('wide', 'on', '-islands'), call('wide', 'muted', '-islands')], { cols: 4, cut: part(1095, 110, 760, 85) });
sheet('discord-widget/full-1440.png', ['widgets-w1440-music.wide-apps-discord.wide-system-status-call.on-people.5']);
sheet('discord-widget/full-1920-100.png', ['widgets-w1920-music.wide-ai.wide-discord.wide-system-status-apps-next-call.on'], { scale: 1 });
sheet('discord-widget/light-1440-100.png', ['widgets-w1440-music.wide-apps-discord.wide-status-call.on'], { scale: 1, light: true });
sheet('discord-widget/arrange.png', ['widgets-w1440-music-apps-discord.wide-status-call.on-arrange']);

sheet('focus/after-dock.png', ['dock-timer-w2560']);
sheet('focus/after-dock-1440.png', ['dock-some-timer-w1440']);

const row = 'widgets-apps-music-system-status', calm = 'dock-small';
both('join/separated', [`${calm}-music`, `${calm}-islands`]);
both('join/start-centre', [`${calm}-rest-join.start.status`, `${calm}-timer-count-join.start.status`, `${calm}-code-count-join.start.status`, `${calm}-timer-count-islands-join.start.status`]);
both('join/clock-music', [`${calm}-join.music.status`, `${calm}-timer-count-join.music.status`, `${calm}-islands-join.music.status`, `${calm}-rest-join.music.status`]);
both('join/preview', [`${row}-arrange-join.music.status`, `${row}-onto.status.music-held.status.1130`, `${row}-onto.status.start-held.status.800`, `${row}-islands-onto.status.music-held.status.1130`]);

both('youtube-music/bar', ['widgets-music.wide-status-apps-tube'], { scale: 1 });
sheet('search/calcualtrice.png', ['search:calcualtrice']);
sheet('search/resume.png', ['search:resume']);
sheet('upstream-0.6.0/bar-desktop-button.png', ['widgets-w1440-system-status-music-apps-showdesktop'], { cut: part(300, 90, 1560, 105) });
sheet('upstream-0.6.0/alt-tab.png', ['switcher']);
sheet('clipboard/selected-dark.png', ['clips-many-picked']);
sheet('clipboard/undo-dark.png', ['clips-many-deleted']);
sheet('clipboard/search-light.png', ['clips-many-search-picked'], { light: true });
sheet('clipboard/pictures-light.png', ['clips-many-pictures-picked'], { light: true });

// A few at a time, so that the computer stays usable. What cannot be made is said at the end.
const wrong = [];
await Promise.all([1, 2, 3, 4].map(async () => { for (let t; t = todo.shift();) await t().catch(e => wrong.push(String(e.stderr || e))); }));
wrong.forEach(w => console.error(w));
process.exitCode = wrong.length ? 1 : 0;
