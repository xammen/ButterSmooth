// Passes messages between the tab with YouTube Music and ButterSmooth on this computer, and does nothing else.
// While no such tab is open, nothing here runs. Only right after it was added or replaced it says so once, tab or not:
// ButterSmooth may be showing somebody the way just then.
// A name from before the program had its own. Copies of this extension that are already in a browser ask for it, so it stays.
const HOST = 'app.bettersmooth.music';
const SITE = 'https://music.youtube.com';
// How long to leave it alone after it was not there, in milliseconds. After an update it is back within seconds; if not,
// only something new in the tab is a reason to knock again.
const REST = 10_000;
const AGAIN = [3000, 8000, 15_000];
// How long the line stays without a tab after it was added. Time enough to open one.
const ALONE = 60_000;

const tabs = new Map(); // The port of each tab, and what it said last.
const louds = new Map(); // How loud each one is.
const plays = new Map(); // What the player of each one does.
let active = null;
let native = null;
let failed = 0;
let tries = 0;
let fresh = null; // Just added or replaced, and how many tabs with the site were open then.
let watch = null; // How much ButterSmooth wants to know. Whichever tab counts has to hear it.

const music = () => chrome.tabs.query({ url: `${SITE}/*` });
// What is asked of the extension and not of the page. Only ButterSmooth can: what a page says never gets here.
const OWN = {
  // A newer version of these files is on the disk.
  reload: () => chrome.runtime.reload(),
  remove: () => chrome.management.uninstallSelf().catch(() => {}),
  // For a tab that was open before and could not be reached.
  refresh: () => music().then(all => all.forEach(t => chrome.tabs.reload(t.id))),
};

function hear(m) {
  tries = 0;
  if (Object.hasOwn(OWN, m?.do)) return void OWN[m.do]();
  if (m?.do === 'watch') watch = m;
  active?.postMessage(m);
}
function connect(sure) {
  if (native || (!tabs.size && !fresh) || (!sure && Date.now() - failed < REST)) return;
  const line = chrome.runtime.connectNative(HOST);
  native = line;
  line.onMessage.addListener(hear);
  line.onDisconnect.addListener(() => {
    void chrome.runtime.lastError; // ButterSmooth does not run.
    if (native !== line) return;
    native = null;
    failed = Date.now();
    if (tries < AGAIN.length) setTimeout(connect, AGAIN[tries++], true);
  });
  line.postMessage({ t: 'hello', v: chrome.runtime.getManifest().version, ...fresh });
  for (const all of [tabs, plays, louds]) if (all.get(active)) line.postMessage(all.get(active));
}
function leave() {
  if (tabs.size || fresh) return;
  native?.disconnect();
  native = null;
}

function take(port) {
  if (active === port) return;
  active = port;
  if (watch) port.postMessage(watch);
  // What the tab before it said about that is not true any more.
  native?.postMessage(louds.get(port) ?? { t: 'loud' });
  native?.postMessage(plays.get(port) ?? { t: 'play' });
}
function choose(port) {
  if (active === port) return;
  take(port);
  const now = tabs.get(port);
  if (now) native?.postMessage(now);
}

chrome.runtime.onConnect.addListener(port => {
  if (port.sender?.origin !== SITE || port.sender.frameId !== 0) return port.disconnect();
  tabs.set(port, null);
  if (!active) take(port);
  port.onMessage.addListener(m => {
    if (m?.t === 'now') {
      tabs.set(port, m);
      // Of several tabs the one that plays counts.
      if (m.playing && !tabs.get(active)?.playing) take(port);
      // It stops, and another one plays: that one, unless this was only the moment between two songs.
      if (port === active && !m.playing) setTimeout(() => {
        const other = [...tabs.keys()].find(p => tabs.get(p)?.playing);
        if (port === active && other && !tabs.get(port)?.playing) choose(other);
      }, 1500);
    }
    if (m?.t === 'loud') louds.set(port, m);
    if (m?.t === 'play') plays.set(port, m);
    if (port !== active) return;
    if (native) native.postMessage(m);
    else connect();
  });
  port.onDisconnect.addListener(() => {
    tabs.delete(port);
    louds.delete(port);
    plays.delete(port);
    if (tabs.size === 0) {
      active = null;
      // The line may stay a while, so that has to be said.
      native?.postMessage({ t: 'bye' });
      leave();
    } else if (port === active) {
      const rest = [...tabs.keys()];
      choose(rest.find(p => tabs.get(p)?.playing) ?? rest[0]);
    }
  });
  connect();
});

// The browser puts our two files only into pages that load from now on. Those that are open get them here, so nobody has to
// reload a page and stop the music. Both files bear to be there twice.
chrome.runtime.onInstalled.addListener(async ({ reason }) => {
  if (reason !== 'install' && reason !== 'update') return;
  const open = await music();
  fresh = { fresh: true, tabs: open.length };
  setTimeout(() => { fresh = null; leave(); }, ALONE);
  connect(true);
  for (const { id: tabId } of open) {
    const put = (file, world) => chrome.scripting.executeScript({ target: { tabId }, files: [file], world });
    put('page.js', 'MAIN').then(() => put('link.js', 'ISOLATED')).catch(() => {}); // A tab that sleeps, or shows an error.
  }
});
