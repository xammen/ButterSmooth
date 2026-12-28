// Between the page, which has the player, and the extension, which may talk to ButterSmooth. Only text goes across.
(() => {
  if (window !== top) return;
  // The extension was added, or replaced, while this page was open: then there may be one of these already, and the last one counts.
  document.dispatchEvent(new CustomEvent('buttersmooth-link'));
  const over = new AbortController(), { signal } = over;
  let port = null;
  document.addEventListener('buttersmooth-link', () => {
    over.abort();
    try { port?.disconnect(); } catch { /* Its extension is gone. */ }
    port = null;
  }, { signal });

  const tell = m => document.dispatchEvent(new CustomEvent('buttersmooth-ask', { detail: JSON.stringify(m) }));
  const open = () => {
    try {
      port = chrome.runtime.connect();
    } catch {
      return; // The extension was removed or replaced while this page was open.
    }
    port.onMessage.addListener(tell);
    port.onDisconnect.addListener(() => { port = null; });
    tell({ do: 'again' });
  };
  document.addEventListener('buttersmooth-say', e => {
    if (typeof e.detail !== 'string') return;
    if (!port) return open(); // It asks the page to say everything once more.
    port.postMessage(JSON.parse(e.detail));
  }, { signal });
  // A page that comes back from the browser's memory has lost its way out.
  addEventListener('pageshow', e => { if (e.persisted && !port) open(); }, { signal });
  open();
})();
