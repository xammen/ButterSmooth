// Runs inside YouTube Music. It reads what the page itself has in hand (its queue, its player) and asks with the page's
// own requests, so there is no need for cookies, keys or passwords, and none of them is ever looked at.
//
// The inside of the page changes without notice. So every part stands on its own: what cannot be read is left out, what
// cannot be done is answered with "odd".
(() => {
  const attempt = (f, other = null) => { try { return f() ?? other; } catch { return other; } };
  if (window !== top) return;
  // The extension was added, or replaced, while this page was open: then there may be one of these already. It ends for this
  // one. The first versions cannot; they know the same words and go on until the page loads again.
  if (window.__buttersmooth === true) return;
  attempt(() => window.__buttersmooth?.());
  const over = new AbortController(), { signal } = over;
  window.__buttersmooth = () => over.abort();

  const $ = s => document.querySelector(s);
  const no = why => Object.assign(new Error(why), { why });

  // ---- What the page has in hand.

  const app = () => $('ytmusic-app');
  const player = () => $('#movie_player');
  const queue = () => attempt(() => $('ytmusic-player-queue').queue) ?? attempt(() => app().queue);
  const store = () => attempt(() => queue().store.store);
  const signed = () => attempt(() => window.ytcfg.get('LOGGED_IN') === true, false);
  const fetchPage = (path, body) => {
    if (!navigator.onLine) throw no('offline');
    return app().networkManager.fetch(path, body);
  };
  const go = endpoint => app().dispatchEvent(new CustomEvent('yt-navigate', { bubbles: true, composed: true, detail: { endpoint } }));

  // ---- Reading its answers. They are deep and move around; names of parts stay.

  function* all(o, name, depth = 0) {
    if (!o || typeof o !== 'object' || depth > 40) return;
    if (!Array.isArray(o) && o[name]) yield o[name];
    for (const x of Object.values(o)) yield* all(x, name, depth + 1);
  }
  const first = (o, name) => all(o, name).next().value;
  const text = t => (t?.runs ?? []).map(r => r.text).join('').trim();
  const target = r => r?.navigationEndpoint?.browseEndpoint;
  const pageOf = b => b?.browseEndpointContextSupportedConfigs?.browseEndpointContextMusicConfig?.pageType ?? '';
  const seconds = s => (/^\d+(:\d\d)+$/.test(s) ? s.split(':').reduce((n, x) => n * 60 + +x, 0) : 0);
  // "Song • Ada & Bo • Harbour • 3:20" in its parts, each with the links in it.
  const groups = runs => {
    const out = [[]];
    for (const r of runs ?? []) r.text?.trim() === '•' ? out.push([]) : out.at(-1).push(r);
    return out.filter(g => g.length);
  };
  const cover = o => {
    const t = (first(o, 'thumbnails') ?? []).filter(x => x.url);
    const best = t.find(x => x.width >= 200) ?? t.at(-1);
    return best?.url.replace(/=w\d+-h\d+/, '=w226-h226').replace(/=s\d+$/, '=s226');
  };
  // Who made it. `skip`: how many of the parts say something else first.
  const makers = (runs, skip = 0) => {
    const linked = (runs ?? []).filter(r => /^UC|^MPLA/.test(target(r)?.browseId ?? ''));
    if (linked.length) return linked.map(r => ({ name: r.text, id: target(r).browseId }));
    const g = groups(runs).slice(skip).map(g => g.map(r => r.text).join('').trim()).find(s => s && !seconds(s) && !/^\d{4}$/.test(s));
    return g ? [{ name: g }] : [];
  };
  const record = runs => {
    const r = (runs ?? []).find(r => /^MPREb/.test(target(r)?.browseId ?? ''));
    return r ? { id: target(r).browseId, name: r.text } : undefined;
  };
  const year = runs => groups(runs).map(g => text({ runs: g })).find(s => /^\d{4}$/.test(s));
  const explicit = o => [...all(o.badges, 'iconType')].includes('MUSIC_EXPLICIT_BADGE') || undefined;

  // A song in the queue. One that is also a video comes as a pair.
  const waiting = item => item?.playlistPanelVideoRenderer
    ?? item?.playlistPanelVideoWrapperRenderer?.primaryRenderer?.playlistPanelVideoRenderer;
  const queued = item => {
    const v = waiting(item);
    if (!v?.videoId) return null;
    const runs = v.longBylineText?.runs;
    return { id: v.videoId, name: text(v.title), by: makers(runs?.length ? runs : v.shortBylineText?.runs), album: record(runs), cover: cover(v.thumbnail), lasts: seconds(text(v.lengthText)), explicit: explicit(v) };
  };

  const column = (row, i) => row.flexColumns?.[i]?.musicResponsiveListItemFlexColumnRenderer?.text;
  const KINDS = { MUSIC_PAGE_TYPE_ALBUM: 'album', MUSIC_PAGE_TYPE_ARTIST: 'artist', MUSIC_PAGE_TYPE_PLAYLIST: 'playlist' };
  const cardKind = b => KINDS[pageOf(b)] ?? (/^MPREb/.test(b?.browseId ?? '') ? 'album' : null);
  // What a line is about, whatever the language. `named`: its second line begins with a word for what it is.
  const line = (row, { named = false, by, art } = {}) => {
    const b = row.navigationEndpoint?.browseEndpoint;
    const name = text(column(row, 0));
    const more = (row.flexColumns ?? []).slice(1).flatMap((_, i) => [...(column(row, i + 1)?.runs ?? []), { text: '•' }]);
    if (b) {
      const kind = cardKind(b);
      return kind && name ? { kind, id: b.browseId, name, by: kind === 'artist' ? [] : makers(more, +named), year: year(more), cover: cover(row.thumbnail) } : null;
    }
    const watch = column(row, 0)?.runs?.[0]?.navigationEndpoint?.watchEndpoint ?? first(row.overlay, 'watchEndpoint');
    const id = row.playlistItemData?.videoId ?? watch?.videoId;
    const sort = first(watch, 'musicVideoType') ?? '';
    if (!id || !name || /PODCAST/.test(sort) || /GREY_OUT/.test(row.musicItemRendererDisplayPolicy ?? '')) return null;
    const own = makers(more, +named);
    const times = [text(first(row.fixedColumns, 'text')), ...groups(more).map(g => text({ runs: g }))];
    return { id, name, by: own.some(m => m.id) || !by?.length ? own : by, album: record(more), cover: cover(row.thumbnail) ?? art, lasts: times.map(seconds).find(Boolean), explicit: explicit(row), video: !/ATV/.test(sort) };
  };
  const lines = (o, how) => [...all(o, 'musicResponsiveListItemRenderer')].map(r => attempt(() => line(r, how))).filter(Boolean);
  // One with its picture on top.
  const tile = t => {
    const b = t.navigationEndpoint?.browseEndpoint;
    const kind = cardKind(b);
    return kind ? { kind, id: b.browseId, name: text(t.title), by: makers(t.subtitle?.runs, 1).filter(m => m.id), year: year(t.subtitle?.runs), cover: cover(t.thumbnailRenderer) } : null;
  };
  const tiles = o => [...all(o, 'musicTwoRowItemRenderer')].map(t => attempt(() => tile(t))).filter(t => t?.name);
  const onwards = o => first(o, 'nextContinuationData')?.continuation ?? first(o, 'continuationCommand')?.token;

  // ---- Finding.

  // The filters above the results carry what is asked for in their number, in every language.
  const FILTERS = { songs: /^EgWKAQII/, albums: /^EgWKAQIY/, artists: /^EgWKAQIg/, playlists: /^EgeKAQQoAEAB/ };
  const filters = o => {
    const out = {};
    for (const c of all(o, 'chipCloudChipRenderer')) {
      const p = c.navigationEndpoint?.searchEndpoint?.params ?? '';
      for (const k in FILTERS) if (FILTERS[k].test(p)) out[k] ??= p;
    }
    return out;
  };
  const sorted = found => {
    const songs = found.filter(x => !x.kind);
    const of = k => found.filter(x => x.kind === k);
    // Records before videos.
    return { songs: [...songs.filter(s => !s.video), ...songs.filter(s => s.video)], albums: of('album'), artists: of('artist'), playlists: of('playlist') };
  };
  async function search({ q, only }) {
    const page = await fetchPage('/search', { query: q });
    if (only !== 'all') {
      const params = filters(page)[only];
      if (!params) return {};
      const r = await fetchPage('/search', { query: q, params });
      return { [only]: sorted(lines(r.contents))[only] };
    }
    const top = first(page.contents, 'musicCardShelfRenderer');
    let best;
    if (top) {
      const b = top.onTap?.browseEndpoint ?? target(top.title?.runs?.[0]);
      const watch = top.onTap?.watchEndpoint ?? top.title?.runs?.[0]?.navigationEndpoint?.watchEndpoint;
      const runs = top.subtitle?.runs;
      const kind = cardKind(b);
      const about = { name: text(top.title), by: kind === 'artist' ? [] : makers(runs, 1), cover: cover(top.thumbnail) };
      if (kind) best = { ...about, kind, id: b.browseId, year: year(runs) };
      else if (watch?.videoId) best = { ...about, id: watch.videoId, album: record(runs), lasts: groups(runs).map(g => seconds(text({ runs: g }))).find(Boolean) };
    }
    const under = top ? lines(top.contents, { named: true, by: best?.kind === 'artist' ? [{ name: best.name, id: best.id }] : best?.by }) : [];
    const list = first(page.contents, 'sectionListRenderer')?.contents ?? [];
    const rest = lines(list.filter(s => !s.musicCardShelfRenderer), { named: true });
    if (!list.length) throw no('odd');
    return { best, ...sorted([...under, ...rest]), more: Object.keys(filters(page)) };
  }

  // ---- Pages and the library.

  const tokens = new Map(); // Where the rest of a list begins.
  const keep = (key, o) => {
    const t = onwards(o);
    t ? tokens.set(key, t) : tokens.delete(key);
    return !!t;
  };
  // How a list is played mixed differs from one kind of list to the next. Each says it in its own menu.
  const mixes = new Map();
  const mixOf = (id, o) => {
    const e = [...all(first(o, 'musicResponsiveHeaderRenderer') ?? first(o, 'musicDetailHeaderRenderer'), 'watchPlaylistEndpoint')].find(e => `VL${e?.playlistId}` === id && /^wAEB8g/.test(e.params));
    if (e) mixes.set(id, e.params);
  };
  async function page({ id }) {
    if (id === 'VLLM' && !signed()) throw no('signin');
    const p = await fetchPage('/browse', { browseId: id });
    if (/^UC|^MPLA/.test(id)) {
      const head = first(p.header, 'musicImmersiveHeaderRenderer') ?? first(p.header, 'musicVisualHeaderRenderer');
      const shelf = first(p.contents, 'musicShelfRenderer');
      const by = [{ name: text(head?.title), id }];
      const albums = [...all(p.contents, 'musicCarouselShelfRenderer')].flatMap(c => {
        const single = /YIAh/.test(first(c.header, 'browseEndpoint')?.params ?? '');
        return tiles(c.contents).filter(t => t.kind === 'album').map(t => ({ ...t, by: t.by.length ? t.by : by, kind: single ? 'single' : 'album' }));
      });
      const seen = new Set();
      return { card: { kind: 'artist', id, name: by[0].name, cover: cover(head) }, songs: lines(shelf?.contents, { by }), albums: albums.filter(a => !seen.has(a.id) && seen.add(a.id)).slice(0, 60) };
    }
    const head = first(p, 'musicResponsiveHeaderRenderer') ?? first(p, 'musicDetailHeaderRenderer');
    const album = /^MPREb/.test(id);
    mixOf(id, p);
    const runs = [...(head?.straplineTextOne?.runs ?? []), { text: '•' }, ...(head?.subtitle?.runs ?? [])];
    const card = { kind: album ? 'album' : 'playlist', id, name: text(head?.title), by: album || head?.straplineTextOne ? makers(runs) : makers([{ text: text(first(head?.facepile, 'text')) || first(head?.facepile, 'content') || '' }]), year: album ? year(runs) : undefined, cover: cover(head?.thumbnail) };
    const shelf = first(p.contents, album ? 'musicShelfRenderer' : 'musicPlaylistShelfRenderer') ?? (album ? null : first(p.contents, 'musicShelfRenderer'));
    if (!head && !shelf) throw no(first(p, 'messageRenderer') ? 'gone' : 'odd');
    return { card, songs: lines(shelf?.contents, album ? { by: card.by, art: card.cover } : {}), more: keep(id, shelf) };
  }
  async function more({ id }) {
    const token = tokens.get(id);
    if (!token) return { songs: [] };
    const r = await fetchPage('/browse', { continuation: token });
    const o = r.continuationContents ?? r.onResponseReceivedActions;
    return { songs: lines(o), more: keep(id, o) };
  }
  async function library({ what, from }) {
    if (!signed()) throw no('signin');
    const key = `library ${what}`;
    const token = from > 0 && tokens.get(key);
    const r = await fetchPage('/browse', token ? { continuation: token } : { browseId: what === 'albums' ? 'FEmusic_liked_albums' : 'FEmusic_liked_playlists' });
    const o = token ? r.continuationContents ?? r.onResponseReceivedActions : r.contents;
    if (!o) throw no('odd');
    // The liked songs have a place of their own, and episodes are none of ours.
    const cards = tiles(o).filter(t => (what === 'albums') === (t.kind === 'album') && !/^VL(LM|SE)$/.test(t.id));
    return { cards, more: keep(key, first(o, 'gridRenderer') ?? o) };
  }

  // ---- Playing.

  const state = () => store()?.getState();
  // The page's own number for this is behind after another list was put in, so what is marked as playing counts.
  const place = q => {
    const i = q?.items?.findIndex(x => waiting(x)?.selected) ?? -1;
    return i >= 0 ? i : attempt(() => queue().getCurrentItemIndex(), -1);
  };
  const current = (q = state()?.queue) => q?.items?.[place(q)];
  const plays = id => attempt(() => player().getVideoData().video_id === id, false);
  // Wait until the page has got there. It tells whoever listens to its store.
  const until = (done, ms) => new Promise(ok => {
    if (attempt(done, false)) return ok(true);
    let stop = () => {};
    const end = v => { stop(); clearTimeout(clock); ok(v); };
    const clock = setTimeout(() => end(attempt(done, false)), ms);
    stop = store()?.subscribe(() => attempt(done, false) && end(true)) ?? stop;
  });
  async function listOf(id, mix) {
    if (id.startsWith('VL')) {
      if (mix && !mixes.has(id)) mixOf(id, await fetchPage('/browse', { browseId: id }));
      return { playlistId: id.slice(2), params: mix ? mixes.get(id) : undefined };
    }
    const p = await fetchPage('/browse', { browseId: id });
    if (/^UC|^MPLA/.test(id)) {
      const e = first(p.header, 'playButton')?.buttonRenderer?.navigationEndpoint ?? first(p.header, 'startRadioButton')?.buttonRenderer?.navigationEndpoint;
      const { playlistId, params } = e?.watchEndpoint ?? e?.watchPlaylistEndpoint ?? {};
      return { playlistId, params };
    }
    return { playlistId: first(p.contents, 'musicShelfRenderer') && [...all(p, 'playlistId')].find(x => /^OLAK/.test(x)) };
  }
  async function play({ id, song, mix }) {
    const was = state()?.queue.items;
    let e;
    if (song && !id) e = { watchEndpoint: { videoId: song, playlistId: `RDAMVM${song}` } };
    else {
      const list = await listOf(id, mix);
      if (!list.playlistId) throw no('gone');
      if (song) e = { watchEndpoint: { videoId: song, playlistId: list.playlistId } };
      else e = { watchPlaylistEndpoint: mix && !list.params ? { playlistId: list.playlistId, params: 'wAEB8gECKAE%3D' } : list };
    }
    go(e);
    // The list before this one may still be growing, so another list is not enough: it has to be this one.
    const from = v => v?.navigationEndpoint?.watchEndpoint?.playlistId;
    const list = (e.watchEndpoint ?? e.watchPlaylistEndpoint).playlistId;
    const done = () => (song ? waiting(current())?.videoId === song || plays(song) : state().queue.items !== was && from(waiting(current())) === list);
    let there = await until(done, 3000);
    // Now and then the page empties its queue and stops there. The second time it goes through.
    if (!there && !state().queue.items.length) go(e);
    there ||= await until(done, 6000);
    if (!there) throw no(navigator.onLine ? 'odd' : 'offline');
    if (state().player?.playerState === 2) player()?.playVideo?.();
  }
  async function jump({ song, at }) {
    const q = state().queue;
    const here = place(q);
    const near = q.items.map((x, i) => [waiting(x)?.videoId, i]).filter(([v, i]) => v === song && i > here);
    const to = near.sort((a, b) => Math.abs(a[1] - here - 1 - at) - Math.abs(b[1] - here - 1 - at))[0]?.[1];
    if (to !== undefined) store().dispatch({ type: 'SET_INDEX', payload: to });
    else {
      const e = q.automixItems.map(waiting).find(v => v?.videoId === song)?.navigationEndpoint;
      if (!e) throw no('gone');
      go(e);
    }
    if (!await until(() => waiting(current())?.videoId === song, 5000)) throw no('odd');
  }
  let after = []; // What was added here, so that a second song goes behind the first.
  async function add({ song }) {
    const q = state().queue;
    if (!q.items.length) return play({ song });
    const r = await fetchPage('/music/get_queue', { videoIds: [song], queueContextParams: q.queueContextParams });
    const items = (r.queueDatas ?? []).map(d => d.content).filter(waiting);
    if (!items.length) throw no('gone');
    const now = state().queue;
    let index = place(now) + 1;
    while (after.includes(waiting(now.items[index])?.videoId)) index++;
    store().dispatch({ type: 'ADD_ITEMS', payload: { nextQueueItemId: now.nextQueueItemId, index, items, shuffleEnabled: false, shouldAssignIds: true } });
    after = [...after.slice(-20), song];
    if (!state().queue.items.some(i => waiting(i)?.videoId === song)) throw no('odd');
  }
  const status = id => attempt(() => state().likeStatus.videos[id]);
  const heart = () => $('ytmusic-player-bar ytmusic-like-button-renderer');
  const likedNow = id => {
    const s = status(id) ?? attempt(() => heart().likeStatus);
    return !signed() || !s ? null : s === 'LIKE';
  };
  async function like({ song, on }) {
    if (!signed()) throw no('signin');
    const here = waiting(current())?.videoId === song || plays(song);
    if (here && likedNow(song) === on) return;
    // For the song that plays the page has a button, and keeps itself up to date.
    const button = here && heart()?.querySelector('#button-shape-like button');
    if (button) button.click();
    else await fetchPage(on ? '/like/like' : '/like/removelike', { target: { videoId: song } });
    if (button && !await until(() => likedNow(song) === on, 5000)) throw no('odd');
  }
  const press = (method, button) => {
    const bar = $('ytmusic-player-bar');
    if (typeof bar?.[method] === 'function') bar[method]();
    else if (bar?.querySelector(button)) bar.querySelector(button).click();
    else throw no('odd');
  };

  // ---- Telling what plays, when that changes.

  let most = 6;
  let last = '';
  const say = m => document.dispatchEvent(new CustomEvent('buttersmooth-say', { detail: JSON.stringify(m) }));
  function now() {
    const s = state();
    const q = s?.queue;
    if (!q) return { t: 'now' };
    const song = attempt(() => queued(current(q)));
    const next = [...q.items.slice(place(q) + 1), ...(q.autoplay ? q.automixItems ?? [] : [])];
    const meta = navigator.mediaSession?.metadata;
    return {
      t: 'now', song, title: meta?.title, by: meta?.artist, playing: navigator.mediaSession?.playbackState === 'playing' || s.player?.playerState === 1,
      signed: signed(), liked: song ? likedNow(song.id) : null,
      shuffle: attempt(() => q.shuffleEnabled), repeat: ['NONE', 'ALL', 'ONE'].indexOf(q.repeatMode),
      next: next.slice(0, most).map(i => attempt(() => queued(i))).filter(Boolean),
    };
  }
  function tell() {
    // Between two lists its queue is empty for a moment. That is no news.
    if (state()?.queue.items.length === 0 && attempt(() => player().getVideoData().video_id)) return;
    const m = attempt(now, { t: 'now' });
    const s = JSON.stringify(m);
    if (s !== last) { last = s; say(m); }
  }
  // How loud its player is, said on its own: a finger on the volume is no reason to tell the queue again.
  let lastLoud = '';
  function tellLoud() {
    const m = attempt(() => ({ t: 'loud', v: player().getVolume(), m: player().isMuted() === true }));
    const s = JSON.stringify(m);
    if (m && s !== lastLoud) { lastLoud = s; say(m); }
  }
  // What its player does, also said on its own. What the browser tells Windows may be about any other page, so ButterSmooth goes by
  // this. It is told when something changes; while a song plays, everybody can count along.
  let lastPlay = '', told = null, on = false, fresh = 0, slow = 0;
  const number = (f, other = 0) => { const n = attempt(f, other); return Number.isFinite(n) ? n : other; };
  function sung() {
    const s = attempt(() => queued(current()));
    if (s) return s;
    // Something that is not in the queue.
    const v = attempt(() => player().getVideoData());
    if (!v?.video_id || !v.title) return null;
    const art = [...navigator.mediaSession?.metadata?.artwork ?? []].at(-1)?.src;
    return { id: v.video_id, name: v.title, by: v.author ? [{ name: v.author }] : [], cover: art ?? `https://i.ytimg.com/vi/${v.video_id}/hq720.jpg` };
  }
  // While it shows an advertisement its player says nothing of itself, only that it is one.
  const advert = () => attempt(() => player().classList.contains('ad-showing'), false);
  function playing(sure) {
    const p = player();
    if (advert()) {
      clearTimeout(slow);
      slow = 0;
      const v = attempt(() => p.querySelector('video'));
      // One that is over makes room for the next one, or for the song.
      return on = !!v && (!v.paused || v.ended);
    }
    const now = attempt(() => p.getPlayerState()) ?? state()?.player?.playerState;
    if (now === 1) on = true;
    else if (now === 2) on = false;
    else if (on && now !== 3) {
      // Between two songs it does nothing for a moment. If that lasts, it has stopped.
      if (sure === 'late') on = false;
      else if (!slow) slow = setTimeout(() => { slow = 0; tellPlay('late'); }, 5000);
    }
    return on;
  }
  function play_now(sure) {
    const p = player(), song = sung();
    if (!song) return { t: 'play', song: null };
    const other = song.id !== told?.id;
    // The queue is at the next song before the player is. Until that one says something, it is at its beginning.
    if (other && told) fresh = Date.now() + 3000;
    const early = Date.now() < fresh, ad = advert();
    const { artist: by, title } = navigator.mediaSession?.metadata ?? {};
    const live = attempt(() => p.getVideoData().isLive === true, false);
    const long = early || ad ? song.lasts || 0 : number(() => p.getDuration());
    const q = state()?.queue, items = q?.items?.length ?? 0;
    return {
      t: 'play', song, title, by, on: playing(sure), at: early || ad ? 0 : number(() => p.getCurrentTime()), when: Date.now(), long, live,
      rate: number(() => p.getPlaybackRate(), 1) || 1, back: true, next: place(q) + 1 < items || q?.repeatMode === 'ALL' || !!q?.automixItems?.length, seek: !live && !ad && long > 0,
    };
  }
  function tellPlay(sure) {
    const m = attempt(() => play_now(sure));
    if (!m || state()?.queue.items.length === 0 && m.song === null && attempt(() => player().getVideoData().video_id)) return;
    const { at, when, ...rest } = m, s = JSON.stringify(rest);
    const due = told && told.at + (told.on ? (when - told.when) / 1000 * told.rate : 0);
    if (s === lastPlay && Math.abs(due - at) < 0.25) return;
    lastPlay = s;
    told = { id: m.song?.id, on: m.on, at, when, rate: m.rate };
    say(m);
  }
  const arrived = () => { fresh = 0; soon(); };
  // After something was asked of it: what came of it, also if that is nothing.
  let checks = 0;
  const check = () => { clearTimeout(checks); checks = setTimeout(() => { lastPlay = ''; tellPlay(); }, 700); };
  const act = (method, button, ...with_) => {
    const p = player(), b = button && $(`ytmusic-player-bar ${button}`);
    check();
    if (b) b.click();
    else if (typeof p?.[method] === 'function') p[method](...with_);
    else throw no('odd');
  };

  const loud = ({ v, m }) => {
    const p = player();
    if (typeof p?.setVolume !== 'function' || !Number.isFinite(v)) throw no('odd');
    p.setVolume(Math.min(100, Math.max(0, v)));
    m ? p.mute() : p.unMute();
    tellLoud();
  };
  let due = false;
  const soon = () => {
    if (due) return;
    due = true;
    queueMicrotask(() => { due = false; tell(); tellPlay(); });
  };
  // Its store speaks for every little thing. Only these are ours.
  let seen = [];
  const look = () => {
    const s = state();
    const q = s.queue;
    const v = [q.items, q.automixItems, q.selectedItemIndex, q.shuffleEnabled, q.repeatMode, q.autoplay, s.likeStatus, s.player?.playerState];
    if (v.some((x, i) => x !== seen[i])) { seen = v; soon(); }
  };

  const DO = {
    search, page, more, library, play, jump, add, like, loud,
    shuffle: () => press('onShuffleButtonClick', '.shuffle'),
    repeat: () => press('onRepeatButtonClick', '.repeat'),
    show: ({ id }) => go({ browseEndpoint: { browseId: id } }),
    watch: m => { most = Math.min(+m.most || 6, 200); tell(); },
    on: m => act(m.on === true ? 'playVideo' : 'pauseVideo'),
    next: () => act('nextVideo', '.next-button'),
    back: () => act('previousVideo', '.previous-button'),
    seek: ({ at }) => { if (Number.isFinite(at) && at >= 0) act('seekTo', null, at, true); },
    again: () => { last = lastLoud = lastPlay = ''; tell(); tellPlay(); tellLoud(); },
  };
  document.addEventListener('buttersmooth-ask', async e => {
    const m = attempt(() => JSON.parse(e.detail));
    if (!m || !Object.hasOwn(DO, m.do)) return;
    const answer = x => m.n !== undefined && say({ t: 'reply', n: m.n, ...x });
    try {
      answer({ is: (await DO[m.do](m)) ?? null });
    } catch (x) {
      answer({ no: x?.why ?? (navigator.onLine ? 'odd' : 'offline') });
    }
  }, { signal });

  // The page builds itself after it is loaded.
  const begin = () => {
    if (!store()) return false;
    const quiet = store().subscribe(look);
    signal.addEventListener('abort', () => attempt(quiet));
    // What it tells Windows follows a little after its queue.
    for (const what of ['pause', 'seeked', 'ratechange', 'durationchange', 'ended']) document.addEventListener(what, soon, { capture: true, signal });
    for (const what of ['playing', 'loadedmetadata']) document.addEventListener(what, arrived, { capture: true, signal });
    signal.addEventListener('abort', () => [slow, checks].forEach(clearTimeout));
    document.addEventListener('volumechange', () => queueMicrotask(tellLoud), { capture: true, signal });
    look();
    tellLoud();
    return true;
  };
  if (!begin()) {
    const watch = new MutationObserver(() => begin() && watch.disconnect());
    watch.observe(document.documentElement, { childList: true, subtree: true });
    signal.addEventListener('abort', () => watch.disconnect());
  }
})();
