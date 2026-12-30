// The whole way: a browser of its own with an empty profile and nothing on the screen, our extension in it, and the program
// that carries the messages. Only the look into the registry is left out: this script starts the program in place of the
// browser. Whoever listens at the other end is a ButterSmooth that has the same SMOOTH_HOME.
//   SMOOTH_HOME=<folder> node extension/test/run.mjs <browser.exe> <ButterSmooth.exe> [real] [seconds]
// Windows hears nothing of what plays there, or it would show up in the bar of whoever sits in front of it.
// A file `video` in that folder opens another page in the same browser that plays a video, as X does; what that one does is in `video.txt`.
// EXTENSION=<folder> takes an older extension.
// It ends after so many seconds, or closes the tab once there is a file `close` in that folder, and ends with `end`.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const [browser, smooth, where = '', seconds = '60'] = process.argv.slice(2);
const home = process.env.SMOOTH_HOME;
if (!home) throw new Error('SMOOTH_HOME has to be a folder of its own');
const here = import.meta.dirname, extension = resolve(process.env.EXTENSION ?? resolve(here, '..')), ID = readFileSync(join(extension, 'ID'), 'utf8').trim();
const sleep = ms => new Promise(ok => setTimeout(ok, ms));
const profile = mkdtempSync(join(tmpdir(), 'smooth-throwaway-'));
const program = spawn(browser, ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check', '--mute-audio', '--disable-sync', '--lang=en-US', '--window-size=1400,900', '--autoplay-policy=no-user-gesture-required', '--disable-features=DisableLoadExtensionCommandLineSwitch,HardwareMediaKeyHandling', `--load-extension=${extension}`, 'about:blank'], { stdio: 'ignore' });
const door = join(profile, 'DevToolsActivePort');
for (let i = 0; i < 150 && !existsSync(door); i++) await sleep(100);
await sleep(100);
const [port, path] = readFileSync(door, 'utf8').split('\n');
const line = new WebSocket(`ws://127.0.0.1:${port}${path}`);
await new Promise(ok => { line.onopen = ok; });
let n = 0;
const waits = new Map(), relays = [];
const send = (method, params = {}, sessionId) => new Promise((ok, no) => { waits.set(++n, [ok, no]); line.send(JSON.stringify({ id: n, method, params, sessionId })); });
const run = (expression, session) => send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, session).then(r => { if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description); return r.result.value; });

// In place of `chrome.runtime.connectNative`: what goes in and out is what the browser itself would send.
const SHIM = `{ const ports = []; globalThis.fromHost = (i, m) => ports[i].hear(m); globalThis.hostGone = i => ports[i].gone();
  const ear = () => { const all = new Set(); return { addListener: f => all.add(f), all }; };
  Object.defineProperty(chrome.runtime, 'connectNative', { value: host => { const i = ports.length, message = ear(), off = ear(); let open = true;
    ports.push({ hear: m => open && message.all.forEach(f => f(m)), gone: () => { if (open) { open = false; off.all.forEach(f => f()); } } });
    toHost(JSON.stringify({ i, host })); return { onMessage: message, onDisconnect: off, postMessage: m => toHost(JSON.stringify({ i, m })), disconnect: () => { open = false; toHost(JSON.stringify({ i, end: true })); } }; } }); }`;
function host({ i, host, m, end }, session) {
  if (host) {
    const p = relays[i] = spawn(smooth, [`chrome-extension://${ID}/`, '--parent-window=0'], { stdio: ['pipe', 'pipe', 'ignore'] });
    let rest = Buffer.alloc(0);
    p.stdout.on('data', d => {
      rest = Buffer.concat([rest, d]);
      while (rest.length >= 4 && rest.length >= 4 + rest.readUInt32LE(0)) {
        const to = 4 + rest.readUInt32LE(0);
        run(`fromHost(${i}, ${rest.subarray(4, to).toString()})`, session).catch(() => {});
        rest = rest.subarray(to);
      }
    });
    p.on('exit', code => { console.log('the carrier ended', code); run(`hostGone(${i})`, session).catch(() => {}); });
    p.stdin.on('error', () => {});
  } else if (end) relays[i].stdin.end();
  else {
    const b = Buffer.from(JSON.stringify(m)), head = Buffer.alloc(4);
    head.writeUInt32LE(b.length);
    relays[i].stdin.write(Buffer.concat([head, b]));
  }
}
let page;
line.onmessage = async e => {
  const d = JSON.parse(e.data);
  if (d.id) { const w = waits.get(d.id); waits.delete(d.id); return d.error ? w[1](new Error(JSON.stringify(d.error))) : w[0](d.result); }
  if (d.method === 'Runtime.bindingCalled') return host(JSON.parse(d.params.payload), d.sessionId);
  if (d.method === 'Target.attachedToTarget') {
    const { sessionId, targetInfo: t } = d.params;
    if (t.type === 'service_worker' && t.url.includes(ID)) {
      await send('Runtime.enable', {}, sessionId);
      await send('Runtime.addBinding', { name: 'toHost' }, sessionId);
      // Stopped this early it may not have its `chrome` yet.
      for (let i = 0; i < 40 && !await run('!!globalThis.chrome?.runtime', sessionId); i++) await sleep(25);
      await run(SHIM, sessionId);
      console.log('the extension is in the browser');
    }
    if (d.params.waitingForDebugger) await send('Runtime.runIfWaitingForDebugger', {}, sessionId).catch(() => {});
  }
  if (d.method === 'Fetch.requestPaused') {
    const { requestId, request } = d.params;
    const own = new URL(request.url).pathname === '/';
    const body = own ? readFileSync(join(here, 'page.html')).toString('base64') : '';
    send('Fetch.fulfillRequest', { requestId, responseCode: own ? 200 : 404, responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body }, d.sessionId).catch(() => {});
  }
};
await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
({ sessionId: page } = await send('Target.attachToTarget', { targetId, flatten: true }));
if (where !== 'real') await send('Fetch.enable', { patterns: [{ urlPattern: 'https://music.youtube.com/*' }] }, page);
await send('Page.enable', {}, page);
await send('Page.navigate', { url: `https://music.youtube.com/${where.startsWith('?') ? where : ''}` }, page);
if (where === 'real') {
  await sleep(4000);
  // The question about cookies: none of them.
  await run(`location.host === 'music.youtube.com' || [...document.querySelectorAll('button')].find(b => /reject all/i.test(b.innerText))?.click()`, page);
}
const end = Date.now() + seconds * 1000;
// Another page of the same browser. What it plays is made here, and silent.
const VIDEO = `<title>Look at this dog</title><video loop></video><script>
  const n = 8000 * 30, b = new DataView(new ArrayBuffer(44 + n)), text = (at, s) => [...s].forEach((c, i) => b.setUint8(at + i, c.charCodeAt(0)));
  text(0, 'RIFF'); b.setUint32(4, 36 + n, true); text(8, 'WAVEfmt '); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true);
  b.setUint32(24, 8000, true); b.setUint32(28, 8000, true); b.setUint16(32, 1, true); b.setUint16(34, 8, true); text(36, 'data'); b.setUint32(40, n, true);
  for (let i = 0; i < n; i++) b.setUint8(44 + i, 128 + 20 * Math.sin(i / 5));
  navigator.mediaSession.metadata = new MediaMetadata({ title: 'Look at this dog', artist: 'Someone on X' });
  const v = document.querySelector('video'); v.src = URL.createObjectURL(new Blob([b], { type: 'audio/wav' })); v.play();
</script>`;
let film, filmed;
async function video() {
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  ({ sessionId: film } = await send('Target.attachToTarget', { targetId, flatten: true }));
  const { frameTree } = await send('Page.getFrameTree', {}, film);
  await send('Page.setDocumentContent', { frameId: frameTree.frame.id, html: VIDEO }, film);
}
let closed = false;
while (Date.now() < end && !existsSync(join(home, 'end'))) {
  if (!closed && existsSync(join(home, 'close'))) { closed = true; await send('Target.closeTarget', { targetId }); }
  if (!film && existsSync(join(home, 'video'))) { film = true; await video(); }
  if (typeof film === 'string') {
    const s = await run(`(v => v ? (v.paused ? 'paused ' : 'plays ') + v.currentTime : '')(document.querySelector('video'))`, film).catch(() => '');
    if (s !== filmed) writeFileSync(join(home, 'video.txt'), filmed = s);
  }
  await sleep(100);
}
await send('Browser.close').catch(() => {});
program.kill();
relays.forEach(p => p.kill());
await sleep(800);
rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
process.exit(0);
