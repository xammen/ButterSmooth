// What happens around adding the extension: a tab that is open already, a newer version, removing it. The browser is one of its
// own without a window, the page is the invented one, and this script stands in for ButterSmooth at the other end.
//   node extension/test/install.mjs <browser.exe> [folder with an older extension]
import { spawn } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { developer, pageOf, sleep } from './desk.mjs';

const [exe, older] = process.argv.slice(2);
const here = import.meta.dirname, ID = readFileSync(join(here, '../ID'), 'utf8').trim();
const dir = mkdtempSync(join(tmpdir(), 'smooth-ext-')), folder = join(dir, 'ButterSmooth');
const put = (from, version) => {
  cpSync(from, folder, { recursive: true, force: true, filter: f => !/[\\/]test([\\/]|$)/.test(f) });
  const m = JSON.parse(readFileSync(join(folder, 'manifest.json')));
  if (version) writeFileSync(join(folder, 'manifest.json'), JSON.stringify({ ...m, version }));
  writeFileSync(join(folder, 'worker.js'), SHIM + readFileSync(join(from, 'worker.js')));
  return version ?? m.version;
};
const p = spawn(resolve(exe), ['--headless=new', '--no-first-run', '--no-default-browser-check', '--disable-sync', '--mute-audio', '--remote-debugging-pipe', '--enable-unsafe-extension-debugging', `--user-data-dir=${join(dir, 'profile')}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
// In front of the worker, in place of `chrome.runtime.connectNative`. A minute without a tab is two seconds here.
const SHIM = `{ const wait = setTimeout; globalThis.setTimeout = (f, ms, ...a) => wait(f, ms === 60000 ? 2000 : ms, ...a);
  const ear = () => { const all = new Set(); return { addListener: f => all.add(f), all }; };
  Object.defineProperty(chrome.runtime, 'connectNative', { value: () => { const message = ear(), off = ear();
    globalThis.fromHost = m => message.all.forEach(f => f(m)); toHost(JSON.stringify({ t: 'line' }));
    return { onMessage: message, onDisconnect: off, postMessage: m => toHost(JSON.stringify(m)), disconnect: () => toHost(JSON.stringify({ t: 'end' })) }; } }); }`;
let n = 0, rest = '', worker, heard = [];
const waits = new Map();
const call = (method, params = {}, sessionId) => new Promise(ok => { waits.set(++n, ok); p.stdio[3].write(JSON.stringify({ id: n, method, params, sessionId }) + '\0'); });
const run = async (x, s) => {
  const { result: r, error } = await call('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true }, s);
  if (error || r.exceptionDetails) console.log('  ??  ', x.slice(0, 60), error?.message ?? r.exceptionDetails.exception?.description);
  return r?.result?.value;
};
async function told({ method, params: d, sessionId }) {
  if (method === 'Runtime.bindingCalled') heard.push(JSON.parse(d.payload));
  if (method === 'Fetch.requestPaused') {
    const own = new URL(d.request.url).pathname === '/';
    call('Fetch.fulfillRequest', { requestId: d.requestId, responseCode: own ? 200 : 404, responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body: own ? readFileSync(join(here, 'page.html')).toString('base64') : '' }, sessionId);
  }
  if (method === 'Target.attachedToTarget') {
    const { sessionId: s, targetInfo: t } = d;
    if (t.type === 'service_worker' && t.url.includes(ID)) {
      worker = s;
      await call('Runtime.enable', {}, s);
      await call('Runtime.addBinding', { name: 'toHost' }, s);
    }
    if (d.waitingForDebugger) await call('Runtime.runIfWaitingForDebugger', {}, s);
  }
}
p.stdio[4].on('data', b => {
  rest += b;
  for (let i; (i = rest.indexOf('\0')) >= 0; rest = rest.slice(i + 1)) {
    const m = JSON.parse(rest.slice(0, i));
    if (m.id) waits.get(m.id)(m); else told(m);
  }
});
const check = (ok, what) => {
  console.log(ok ? '  ok ' : '  NO ', what);
  if (!ok) { console.log(JSON.stringify(heard).slice(-1500)); throw new Error(what); }
};
const until = async f => { for (let i = 0; i < 60 && !f(); i++) await sleep(100); return !!f(); };
const said = t => heard.filter(m => m.t === t);
const tab = async () => {
  const { targetId } = (await call('Target.createTarget', { url: 'about:blank' })).result;
  const s = (await call('Target.attachToTarget', { targetId, flatten: true })).result.sessionId;
  await call('Fetch.enable', { patterns: [{ urlPattern: 'https://music.youtube.com/*' }] }, s);
  await call('Page.navigate', { url: 'https://music.youtube.com/' }, s);
  await sleep(700);
  await run('window.kept = 1', s);
  return { s, kept: () => run('window.kept', s), close: () => call('Target.closeTarget', { targetId }) };
};
const load = async () => { const r = await call('Extensions.loadUnpacked', { path: folder }); if (r.error) throw new Error(JSON.stringify(r.error)); };
const there = async () => (await call('Target.getTargets', { filter: [{}] })).result.targetInfos.some(t => t.url.includes(ID));
const order = m => run(`fromHost(${JSON.stringify(m)})`, worker);
// The page answers, and only one of it.
async function answers(what) {
  heard = heard.filter(m => m.t !== 'reply');
  await order({ do: 'search', q: 'rain', only: 'all', n: 7 });
  await until(() => said('reply').length);
  await sleep(500);
  check(said('reply').length === 1 && !said('reply')[0].no, `${what}: a question has one answer`);
}

await call('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
{
  // As it is for everybody who has added it by hand. Without developer mode Chrome does not start it again.
  const { targetId } = (await call('Target.createTarget', { url: pageOf(exe) })).result;
  const s = (await call('Target.attachToTarget', { targetId, flatten: true })).result.sessionId;
  await sleep(700);
  await developer({ run: x => run(x, s) }, true);
  await call('Target.closeTarget', { targetId });
}
try {
  let page;
  if (older) {
    const old = put(resolve(older)), v = JSON.parse(readFileSync(join(here, '../manifest.json'))).version;
    console.log(`from ${old} to ${v}`);
    await load();
    page = await tab();
    check(await until(() => said('now').length), 'the old one is connected');
    put(resolve(here, '..'));
    heard = [];
    order({ do: 'reload' });
    if (old === '1.0.1') {
      await sleep(500);
      check(!heard.length, 'the old one does not know the order, and nothing happens');
      run('chrome.runtime.reload()', worker);
    }
    check(await until(() => said('hello')[0]?.v === v && said('now').length), old === '1.0.1' ? 'after the round arrow the new one is connected' : 'it loads itself again, and the new one is connected');
    check(await page.kept() === 1, 'the page was not loaded again');
    await answers('new line, old page');
  } else {
    const v = put(resolve(here, '..'));
    console.log('a tab that was open before');
    page = await tab();
    await load();
    check(await until(() => said('now').length), 'connected');
    const h = said('hello');
    check(h.length === 1 && h[0].v === v && h[0].fresh && h[0].tabs === 1, `it said hello once: ${JSON.stringify(h)}`);
    check(await page.kept() === 1, 'the page was not loaded again');
    await answers('open tab');

    console.log('two tabs');
    const song = (t, n) => run(`document.querySelector('ytmusic-app').dispatchEvent(new CustomEvent('yt-navigate', { detail: { endpoint: { watchEndpoint: { videoId: 'song${n}', playlistId: 'RDAMVMsong${n}' } } } }))`, t.s);
    const last = () => said('play').at(-1);
    const shows = (n, playing) => until(() => last()?.song?.id === `song${n}` && last().on === playing);
    await song(page, 1);
    check(await shows(1, true), 'the one that plays is told of');
    const second = await tab();
    await sleep(700);
    check(last().song.id === 'song1', 'another that is only open changes nothing');
    await song(second, 2);
    await sleep(700);
    check(last().song.id === 'song1' && last().on, 'nor does one that begins while the first plays');
    await run('document.querySelector("#movie_player").pauseVideo()', page.s);
    check(await shows(2, true), 'the first is paused: now it is the second');
    await order({ do: 'on', on: false });
    check(await shows(2, false) && await run('document.querySelector("#movie_player").getPlayerState()', second.s) === 2, 'and orders go there');
    await second.close();
    check(await shows(1, false), 'it is closed: the first again, still paused');

    console.log('a newer version');
    put(resolve(here, '..'), '9.9.9');
    heard = [];
    order({ do: 'reload' });
    check(await until(() => said('hello')[0]?.v === '9.9.9' && said('now').length), 'it loads itself again and is connected');
    check(await page.kept() === 1, 'the page was not loaded again');
    await answers('after the change');
    await order({ do: 'refresh' });
    await sleep(1500);
    check(await page.kept() !== 1, 'the tab loads again when it is told to');

    console.log('removing it, and adding it without a tab');
    await order({ do: 'remove' });
    await sleep(1000);
    check(!await there(), 'it is gone');
    await page.close();
    heard = [];
    await load();
    check(await until(() => said('hello')[0]?.tabs === 0), 'it says hello without a tab');
    page = await tab();
    check(await until(() => said('now').length) && said('line').length === 1, 'the tab that is opened then uses the same line');
    await sleep(2200);
    check(!said('end').length, 'it stays while there is a tab');
    await page.close();
    check(await until(() => said('end').length), 'without a tab the line is closed');
    await order({ do: 'remove' }).catch(() => {});
    await sleep(700);
    heard = [];
    await load();
    check(await until(() => said('end').length), 'if nobody opens one it is closed, too');
    await order({ do: 'remove' }).catch(() => {});
    await sleep(700);
    heard = [];
    await load();
    page = await tab();
    await until(() => said('now').length);
    await page.close();
    check(await until(() => said('bye').length) && !said('end').length, 'a tab that is closed right after is told at once, though the line stays');
    check(await until(() => said('end').length), 'and then it is closed as well');
  }
} catch (e) {
  console.log(String(e));
  process.exitCode = 1;
} finally {
  await Promise.race([call('Browser.close'), sleep(1000)]);
  await sleep(500);
  rmSync(dir, { recursive: true, force: true, maxRetries: 8 });
  process.exit();
}
