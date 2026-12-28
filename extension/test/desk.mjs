// A browser of its own on a desktop nobody sees, with a profile that is thrown away, and a line to it. For the tests beside this file.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

export const sleep = ms => new Promise(ok => setTimeout(ok, ms));
export const pageOf = exe => (/edge/i.test(exe) ? 'edge' : 'chrome') + '://extensions/';
export async function open(exe, urls = ['about:blank'], { lang = 'fr', seconds = 60, extra = [] } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'smooth-throwaway-'));
  const desk = `smooth-test-${process.pid}-${Math.floor(Math.random() * 1e6)}`;
  // Nothing on this desktop is ever in front, and a browser stops painting what it believes to be covered.
  const line = `"${resolve(exe)}" --user-data-dir="${profile}" --no-first-run --no-default-browser-check --disable-sync --mute-audio --lang=${lang} --window-position=0,0 --window-size=1280,860 --remote-debugging-port=0 --disable-features=CalculateNativeWinOcclusion ${extra.join(' ')} `;
  const start = (what, s = seconds) => spawn('powershell', ['-NoProfile', '-File', 'desk.ps1', desk, String(s)], { env: { ...process.env, HIDDEN_CMD: line + what.join(' ') }, stdio: 'ignore', cwd: import.meta.dirname });
  start(urls);
  const door = join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 150 && !existsSync(door); i++) await sleep(100);
  await sleep(1500);
  const [port, path] = readFileSync(door, 'utf8').split('\n');
  const ws = new WebSocket(`ws://127.0.0.1:${port}${path}`);
  await new Promise(ok => { ws.onopen = ok; });
  let n = 0;
  const waits = new Map();
  ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) waits.get(m.id)(m); };
  const call = (method, params = {}, sessionId) => new Promise(ok => { waits.set(++n, ok); ws.send(JSON.stringify({ id: n, method, params, sessionId })); });
  const tabs = async () => (await call('Target.getTargets', { filter: [{}] })).result.targetInfos;
  const on = async id => {
    const s = (await call('Target.attachToTarget', { targetId: id, flatten: true })).result.sessionId;
    return {
      call: (m, p) => call(m, p, s),
      run: async x => {
        const r = await call('Runtime.evaluate', { expression: x, awaitPromise: true, returnByValue: true, userGesture: true }, s);
        if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description);
        return r.result?.result?.value;
      },
      picture: async to => writeFileSync(to, Buffer.from((await call('Page.captureScreenshot', { format: 'png' }, s)).result.data, 'base64')),
    };
  };
  const tab = async url => { const id = (await call('Target.createTarget', { url })).result.targetId; await sleep(900); return on(id); };
  return { desk, profile, start, call, tabs, on, tab, end: () => Promise.race([call('Browser.close'), sleep(800)]) };
}
// Our extension, as the browser's own page about extensions sees it.
export const ours = p => p.run(`new Promise(r => chrome.developerPrivate.getExtensionsInfo({}, l => r(JSON.stringify(l.filter(e => /ButterSmooth/.test(e.name)).map(e => [e.version, e.state])))))`);
export const developer = (p, on) => p.run(`new Promise(r => chrome.developerPrivate.updateProfileConfiguration({ inDeveloperMode: ${on} }, r))`);
