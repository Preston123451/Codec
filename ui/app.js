'use strict';
/* Codec — free, ad-free music. Sources:
 *   local   → your own files (scanned by the Rust side)
 *   preview → official 30-second previews from the iTunes Search API
 *   cc      → Creative-Commons / free-to-share music on the Internet Archive
 *             (netlabel releases + live concerts from taper-friendly bands)
 *   radio   → 50k+ live stations from radio-browser.info
 */

// Set by the Windows version (src/win.rs): { os, data, music }. Absent on Linux.
const ENV = window.CODEC_ENV || {};
const WIN = ENV.os === 'windows';
const MUSIC_DIR = ENV.music || '~/Music';

// ───────────────────────── helpers ─────────────────────────
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const SVGNS = 'http://www.w3.org/2000/svg';

function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  if (props) for (const [k, v] of Object.entries(props)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k === 'style') el.style.cssText = v;
    else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (typeof v !== 'string' && k in el) el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of kids.flat(Infinity)) if (c != null && c !== false) el.append(c instanceof Node ? c : String(c));
  return el;
}

const ICONS = {
  home: '<path d="M3 11l9-7 9 7"/><path d="M5 10v10h14V10"/>',
  files: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/>',
  library: '<rect x="3" y="4" width="4" height="16" rx="1"/><rect x="9" y="4" width="4" height="16" rx="1"/><path d="M15.5 5.2l3.9-1 3.6 15.5-3.9 1z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>',
  radio: '<circle cx="12" cy="12" r="2"/><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.6 5.6a9 9 0 0 0 0 12.8M18.4 5.6a9 9 0 0 1 0 12.8"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>',
  queue: '<path d="M4 6h12M4 12h12M4 18h7"/><path d="M16 15v6l5-3z"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1"/>',
  play: '<path d="M7 4.5v15a.8.8 0 0 0 1.2.7l12-7.5a.8.8 0 0 0 0-1.4l-12-7.5A.8.8 0 0 0 7 4.5z"/>',
  pause: '<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>',
  next: '<path d="M5 5.5v13a.7.7 0 0 0 1.1.6l9.4-6.5a.7.7 0 0 0 0-1.2L6.1 4.9A.7.7 0 0 0 5 5.5z"/><rect x="17" y="5" width="2.5" height="14" rx="1"/>',
  prev: '<path d="M19 5.5v13a.7.7 0 0 1-1.1.6l-9.4-6.5a.7.7 0 0 1 0-1.2l9.4-6.6A.7.7 0 0 1 19 5.5z"/><rect x="4.5" y="5" width="2.5" height="14" rx="1"/>',
  shuffle: '<path d="M3 7h3c4 0 6 10 10 10h5M3 17h3c1.7 0 3-1.5 4.2-3.3M13.8 10.3C15 8.5 16.3 7 18 7h3M18 4l3 3-3 3M18 14l3 3-3 3"/>',
  repeat: '<path d="M17 2l3 3-3 3"/><path d="M4 11V9a4 4 0 0 1 4-4h12"/><path d="M7 22l-3-3 3-3"/><path d="M20 13v2a4 4 0 0 1-4 4H4"/>',
  vol: '<path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12"/>',
  mute: '<path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M17 9l5 6M22 9l-5 6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  chev: '<path d="M8 10l4 4 4-4"/>',
  star: '<path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z"/>',
  listplus: '<path d="M4 6h11M4 12h11M4 18h7"/><path d="M18 14v8M14 18h8"/>',
  bolt: '<path d="M13 2L4 14h7l-1 8 9-12h-7z"/>',
  refresh: '<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>',
  folder: '<path d="M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
  ext: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
  music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',
  trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
  download: '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.4 3.6-7 8-7s8 2.6 8 7"/>',
  disc: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/>',
};
function ic(name, cls = '') {
  const s = document.createElementNS(SVGNS, 'svg');
  s.setAttribute('viewBox', '0 0 24 24');
  const filled = ['play', 'pause', 'next', 'prev'].includes(name);
  s.setAttribute('class', `ico ${filled ? 'fill' : ''} ${cls}`);
  s.innerHTML = ICONS[name] || '';
  return s;
}

const fmt = s => {
  if (!isFinite(s) || s <= 0) return '–:––';
  s = Math.round(s);
  const hh = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), ss = String(s % 60).padStart(2, '0');
  return hh ? `${hh}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
};
const fmtLong = s => { const m = Math.round(s / 60); return m >= 60 ? `${Math.floor(m / 60)} hr ${m % 60} min` : `${m} min`; };
const slug = s => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'untitled';
const norm = s => (s || '').toLowerCase()
  .replace(/\s*[\(\[][^\)\]]*(feat|ft\.|with|remaster|live|version|edit|mix)[^\)\]]*[\)\]]/g, '')
  .replace(/\s+-\s+.*(remaster|version|live|edit|mix).*$/g, '')
  .replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
const artistMatch = (field, name) => {
  const f = (field || '').toLowerCase(), n = name.toLowerCase().trim();
  if (!n) return false;
  if (f === n) return true;
  return f.split(/\s*(?:,|&|\bx\b|\band\b|\bfeat\.?|\bft\.?|\bwith\b|;|\/)\s*/).some(p => p.trim() === n);
};
const uid = () => Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const httpsify = u => (u || '').replace(/^http:\/\//, 'https://');

function post(cmd, extra = {}) {
  const msg = JSON.stringify({ cmd, ...extra });
  try { WIN ? window.ipc.postMessage(msg) : window.webkit.messageHandlers.codec.postMessage(msg); } catch (e) { /* not in app */ }
}
window.addEventListener('error', e => post('log', { msg: `${e.message} @${e.lineno}` }));
window.addEventListener('unhandledrejection', e => post('log', { msg: `unhandled: ${e.reason}` }));

function toast(msg, err = false) {
  const t = h('div', { class: 'toast' + (err ? ' err' : '') }, msg);
  $('#toasts').append(t);
  setTimeout(() => t.remove(), 3200);
}

async function getJSON(url, { timeout = 15000, headers } = {}) {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), timeout);
  try {
    const r = await fetch(url, { signal: ctl.signal, headers });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return await r.json();
  } finally { clearTimeout(timer); }
}

// ───────────────────────── state ─────────────────────────
const S = {
  playlists: [], favStations: [], recent: [], featured: ['Laufey', 'beabadoobee'],
  volume: 0.8, muted: false, shuffle: false, repeat: 'off', seeded: {}, fullOnly: true,
  ui: null, // panel layout (see "panels")
};
let USER = null;
let LIB = { tracks: [], folders: [], loading: true };
let saveTimer = 0;
function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, 300);
}
function saveNow() {
  clearTimeout(saveTimer); saveTimer = 0;
  post('save', { data: JSON.stringify(S, null, 1) });
}
// the Windows version calls this as the window closes, so the last change isn't lost
window.codecFlush = () => { if (saveTimer) saveNow(); post('flushed'); };
const getPlaylist = id => S.playlists.find(p => p.id === id);

// ───────────────────────── sources ─────────────────────────
const IT = 'https://itunes.apple.com';
const itCache = new Map();
async function itGet(path) {
  if (itCache.has(path)) return itCache.get(path);
  const p = getJSON(IT + path).then(d => d.results || []);
  itCache.set(path, p);
  p.catch(() => itCache.delete(path));
  return p;
}
const bigArt = u => (u || '').replace(/\/\d+x\d+bb\./, '/600x600bb.');
function itTrack(r) {
  return {
    id: 'it:' + r.trackId, kind: 'preview', title: r.trackName, artist: r.artistName,
    album: r.collectionName || '', art: bigArt(r.artworkUrl100), src: r.previewUrl,
    duration: 30, full: (r.trackTimeMillis || 0) / 1000, page: r.trackViewUrl,
    artistId: r.artistId, collectionId: r.collectionId, year: (r.releaseDate || '').slice(0, 4),
    genre: r.primaryGenreName,
  };
}
const itSearchSongs = (q, limit = 25) =>
  itGet(`/search?term=${encodeURIComponent(q)}&media=music&entity=song&limit=${limit}`)
    .then(rs => rs.filter(r => r.previewUrl).map(itTrack));
const itSearchArtists = (q, limit = 8) =>
  itGet(`/search?term=${encodeURIComponent(q)}&media=music&entity=musicArtist&limit=${limit}`);
async function itFindArtist(name) {
  const rs = await itSearchArtists(name, 10);
  return rs.find(r => r.artistName.toLowerCase() === name.toLowerCase()) || rs[0] || null;
}
const ALT_VERSION = /\b(instrumental|karaoke|sped up|slowed|acapella|a cappella)\b/i;
async function itArtistSongs(artistId) {
  const rs = await itGet(`/lookup?id=${artistId}&entity=song&limit=200&sort=recent`);
  const seen = new Set();
  return rs.filter(r => r.wrapperType === 'track' && r.previewUrl)
    .map(itTrack)
    .filter(t => !ALT_VERSION.test(t.title))
    .filter(t => { const k = norm(t.title); if (seen.has(k)) return false; seen.add(k); return true; });
}
async function itArtistAlbums(artistId) {
  const rs = await itGet(`/lookup?id=${artistId}&entity=album&limit=200&sort=recent`);
  const seen = new Set();
  return rs.filter(r => r.wrapperType === 'collection')
    .filter(a => { const k = norm(a.collectionName); if (seen.has(k)) return false; seen.add(k); return true; })
    .sort((a, b) => (b.releaseDate || '').localeCompare(a.releaseDate || ''));
}
async function itAlbumTracks(collectionId) {
  const rs = await itGet(`/lookup?id=${collectionId}&entity=song&limit=200`);
  return rs.filter(r => r.wrapperType === 'track' && r.previewUrl).map(itTrack);
}

// radio-browser.info — try mirrors in order
const RB_HOSTS = ['https://de1.api.radio-browser.info', 'https://de2.api.radio-browser.info', 'https://fi1.api.radio-browser.info', 'https://nl1.api.radio-browser.info'];
let rbIdx = 0;
async function rb(path) {
  for (let i = 0; i < RB_HOSTS.length; i++) {
    const host = RB_HOSTS[(rbIdx + i) % RB_HOSTS.length];
    try { const d = await getJSON(host + path, { timeout: 9000 }); rbIdx = (rbIdx + i) % RB_HOSTS.length; return d; }
    catch (e) { /* next mirror */ }
  }
  throw new Error('radio directory unreachable');
}
function stationTrack(s) {
  const tags = (s.tags || '').split(',').filter(Boolean).slice(0, 3).join(', ');
  return {
    id: 'radio:' + s.stationuuid, kind: 'radio', uuid: s.stationuuid, title: s.name.trim(),
    artist: tags || s.country || 'Live radio', album: [s.country, s.codec && `${s.codec} ${s.bitrate ? s.bitrate + 'k' : ''}`].filter(Boolean).join(' · '),
    art: httpsify(s.favicon), src: s.url_resolved || s.url, duration: 0, page: s.homepage,
  };
}
const rbQ = '&hidebroken=true&order=clickcount&reverse=true&limit=';
const radioByTag = (tag, n = 48) => rb(`/json/stations/search?tag=${encodeURIComponent(tag)}${rbQ}${n}`).then(a => a.map(stationTrack));
const radioByName = (q, n = 48) => rb(`/json/stations/search?name=${encodeURIComponent(q)}${rbQ}${n}`).then(a => a.map(stationTrack));
const radioTop = (n = 48) => rb(`/json/stations/topclick/${n}?hidebroken=true`).then(a => a.map(stationTrack));

function parseDur(v) {
  if (v == null) return 0;
  if (typeof v === 'number') return v;
  const p = String(v).split(':').map(Number);
  return p.length === 1 ? p[0] : p.reduce((a, b) => a * 60 + b, 0);
}

// Internet Archive netlabels (Creative Commons releases)
// collection: 'netlabels' (CC releases) or 'etree' (live concerts, trade-friendly bands)
async function iaSearch(q, rows = 40, collection = 'netlabels') {
  const query = `(${q}) AND collection:(${collection}) AND mediatype:(audio OR etree) AND NOT access-restricted-item:(true)`;
  const url = `https://archive.org/advancedsearch.php?q=${encodeURIComponent(query)}&fl[]=identifier&fl[]=title&fl[]=creator&fl[]=date&sort[]=downloads+desc&rows=${rows}&output=json`;
  const d = await getJSON(url);
  return (d.response?.docs || []).map(x => ({
    id: x.identifier, title: x.title || x.identifier,
    creator: Array.isArray(x.creator) ? x.creator.join(', ') : (x.creator || 'Various'),
    year: (x.date || '').slice(0, 4), art: `https://archive.org/services/img/${x.identifier}`,
  }));
}
async function iaAlbum(id) {
  const d = await getJSON(`https://archive.org/metadata/${encodeURIComponent(id)}`);
  const md = d.metadata || {};
  const files = (d.files || []).filter(f => /mp3/i.test(f.format || '') && !/_64kb|_vbr\.m3u/i.test(f.name) && !(parseDur(f.length) > 0 && parseDur(f.length) < 15));
  // prefer one MP3 flavour to avoid duplicates
  const pick = ['VBR MP3', '128Kbps MP3', 'MP3', '320Kbps MP3', '64Kbps MP3'].find(fm => files.some(f => f.format === fm));
  const creator = Array.isArray(md.creator) ? md.creator.join(', ') : (md.creator || 'Various');
  const tracks = files.filter(f => !pick || f.format === pick)
    .sort((a, b) => (parseInt(a.track) || 0) - (parseInt(b.track) || 0) || a.name.localeCompare(b.name, undefined, { numeric: true }))
    .map(f => ({
      id: `ia:${id}/${f.name}`, kind: 'cc', title: f.title || f.name.replace(/\.[^.]+$/, '').replace(/^\d+[\s._-]*/, ''),
      artist: f.artist || f.creator || creator, album: md.title || id,
      art: `https://archive.org/services/img/${id}`,
      src: `https://archive.org/download/${encodeURIComponent(id)}/${f.name.split('/').map(encodeURIComponent).join('/')}`,
      duration: parseDur(f.length), page: `https://archive.org/details/${id}`,
    }));
  const restricted = String(md['access-restricted-item']) === 'true';
  return { title: md.title || id, creator, year: (md.date || '').slice(0, 4), license: md.licenseurl || '', restricted, tracks: restricted ? [] : tracks };
}

// ───────────────────────── full-song resolution ─────────────────────────
// Catalog entries (kind "preview") are a song list. With "full songs only" they
// never play as clips: they play the matching file from your library instead,
// or are skipped if you don't own that song yet.
let LOCAL_INDEX = new Map();
const songKey = (artist, title) => norm((artist || '').split(/,|&| feat\.? | x /i)[0]) + '|' + norm(title);
function indexLibrary() {
  LOCAL_INDEX = new Map();
  for (const t of LIB.tracks) {
    LOCAL_INDEX.set(songKey(t.artist, t.title), t);
  }
}
// Playlists brought over from Linux name files by their old Linux path. Point
// those entries at the same song (artist + title) in this PC's library. Entries
// without a match are left alone, so they relink once the file is added.
function relinkMoved() {
  const have = new Set(LIB.tracks.map(t => t.id));
  let n = 0;
  const fix = t => {
    if (t.kind !== 'local' || have.has(t.id)) return t;
    const m = localFor(t);
    if (m) n++;
    return m || t;
  };
  for (const p of S.playlists) p.tracks = p.tracks.map(fix);
  S.recent = S.recent.map(fix);
  if (n) { save(); if (active?.startsWith('pl:')) renderView(); }
}
const localFor = t => LOCAL_INDEX.get(songKey(t.artist, t.title)) || null;
function playable(t) {
  if (!t) return null;
  if (t.kind !== 'preview') return t;
  return localFor(t) || (S.fullOnly ? null : t);
}

// ───────────────────────── player ─────────────────────────
const audio = $('#audio');
const P = { base: [], list: [], pos: -1, cur: null, errors: 0, ctx: null }; // ctx: 'library' | 'pl:<id>' | null — what the queue was started from

function shuffled(a) {
  a = a.slice();
  for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; }
  return a;
}
function playList(tracks, i = 0, ctx = null) {
  const target = playable(tracks[i]);
  tracks = tracks.map(playable).filter(t => t && t.src);
  if (!tracks.length) return toast(S.fullOnly ? `None of these songs are in your library yet — add the files to ${LIB.folders[0] || MUSIC_DIR} to play them in full` : 'Nothing playable here', true);
  i = target ? Math.max(0, tracks.indexOf(target)) : 0;
  P.base = tracks.slice();
  if (S.shuffle) {
    const first = tracks[i];
    P.list = [first, ...shuffled(tracks.filter((_, k) => k !== i))];
    P.pos = 0;
  } else { P.list = tracks.slice(); P.pos = i; }
  P.errors = 0; P.ctx = ctx;
  startCurrent();
}
const playOne = t => playList([t], 0);
function startCurrent() {
  const t = P.list[P.pos];
  if (!t) return;
  P.cur = t;
  audio.src = t.src;
  audio.play().catch(err => { if (err.name !== 'AbortError') post('log', { msg: 'play(): ' + err }); });
  S.recent = [t, ...S.recent.filter(x => x.id !== t.id)].slice(0, 40);
  save();
  if (t.kind === 'radio' && t.uuid) rb(`/json/url/${t.uuid}`).catch(() => {});
  onTrackChange();
}
function next(auto = false) {
  if (!P.list.length) return;
  if (auto && S.repeat === 'one') { audio.currentTime = 0; audio.play(); return; }
  if (P.pos + 1 < P.list.length) P.pos++;
  else if (S.repeat === 'all' || !auto) {
    if (S.repeat !== 'all' && !auto && P.list.length === 1) return;
    P.pos = 0;
    if (S.shuffle) P.list = shuffled(P.list);
  } else { audio.pause(); return; }
  startCurrent();
}
function prev() {
  if (!P.list.length) return;
  if (audio.currentTime > 3 && P.cur?.kind !== 'radio') { audio.currentTime = 0; return; }
  P.pos = P.pos > 0 ? P.pos - 1 : (S.repeat === 'all' ? P.list.length - 1 : 0);
  startCurrent();
}
function toggle() {
  if (!P.cur) {
    const fallback = S.recent.length ? S.recent : LIB.tracks;
    if (fallback.length) playList(fallback, 0); else openView('search');
    return;
  }
  audio.paused ? audio.play() : audio.pause();
}
function playNext(t) {
  t = playable(t);
  if (!t) return toast('Not in your library yet', true);
  if (!P.cur) return playOne(t);
  P.list.splice(P.pos + 1, 0, t); P.base.push(t);
  toast(`Playing next: ${t.title}`); refreshQueueView();
}
function enqueue(tracks) {
  tracks = [].concat(tracks).map(playable).filter(t => t && t.src);
  if (!tracks.length) return toast('None of these are in your library yet', true);
  if (!P.cur) return playList(tracks, 0);
  P.list.push(...tracks); P.base.push(...tracks);
  toast(tracks.length === 1 ? `Queued: ${tracks[0].title}` : `Queued ${tracks.length} tracks`); refreshQueueView();
}
function setShuffle(on) {
  S.shuffle = on; save();
  if (P.cur && P.list.length > 1) {
    if (on) P.list = [P.cur, ...shuffled(P.list.filter((_, k) => k !== P.pos))], P.pos = 0;
    else { P.list = P.base.slice(); P.pos = Math.max(0, P.list.findIndex(t => t.id === P.cur.id)); }
  }
  renderPlayerState(); refreshQueueView();
}
function cycleRepeat() { S.repeat = { off: 'all', all: 'one', one: 'off' }[S.repeat]; save(); renderPlayerState(); }
// loop the song that's playing (button beside play/pause)
function toggleLoopOne() {
  S.repeat = S.repeat === 'one' ? 'off' : 'one'; save(); renderPlayerState();
  toast(S.repeat === 'one' ? 'Looping this song' : 'Loop off');
}
// loop a whole library / playlist: starts it if it isn't what's playing
const loopingCtx = ctx => S.repeat === 'all' && P.ctx === ctx;
function toggleLoopCtx(ctx, tracks, label) {
  if (loopingCtx(ctx)) { S.repeat = 'off'; save(); renderPlayerState(); return toast('Loop off'); }
  if (P.ctx !== ctx || !P.cur) {
    playList(tracks, S.shuffle ? Math.floor(Math.random() * tracks.length) : 0, ctx);
    if (P.ctx !== ctx) return; // nothing playable
  }
  S.repeat = 'all'; save(); renderPlayerState(); toast(`Looping ${label}`);
}
function loopBtn(ctx, tracks, label) {
  return h('button', { class: 'btn loop' + (loopingCtx(ctx) ? ' on' : ''), 'data-loop': ctx, title: `Loop ${label}`, onclick: () => toggleLoopCtx(ctx, tracks(), label) }, ic('repeat', 'xs'), 'loop');
}
function setVolume(v) {
  S.volume = Math.max(0, Math.min(1, v)); S.muted = S.volume === 0 ? S.muted : false;
  audio.volume = S.volume; audio.muted = S.muted; save(); renderVolume();
}

audio.addEventListener('ended', () => next(true));
audio.addEventListener('playing', () => { P.errors = 0; });
audio.addEventListener('error', () => {
  if (!P.cur || !audio.getAttribute('src')) return;
  P.errors++;
  toast(`Can't play "${P.cur.title}"${P.cur.kind === 'radio' ? ' — station offline?' : ''}`, true);
  if (P.errors < 5 && P.list.length > 1) setTimeout(() => next(true), 900);
});
for (const ev of ['play', 'pause']) audio.addEventListener(ev, () => {
  document.body.classList.toggle('paused', audio.paused);
  renderPlayerState();
  if ('mediaSession' in navigator) navigator.mediaSession.playbackState = audio.paused ? 'paused' : 'playing';
});
audio.addEventListener('timeupdate', renderProgress);
audio.addEventListener('durationchange', renderProgress);

if ('mediaSession' in navigator) {
  const ms = navigator.mediaSession;
  const set = (a, f) => { try { ms.setActionHandler(a, f); } catch (e) { } };
  set('play', () => audio.play());
  set('pause', () => audio.pause());
  set('nexttrack', () => next());
  set('previoustrack', () => prev());
  set('seekto', d => { if (isFinite(audio.duration)) { audio.currentTime = d.seekTime; syncPositionState(); } });
  // MPRIS Seek (playerctl position 5+ / 5-) arrives here with the offset in seekOffset
  set('seekforward', d => { audio.currentTime = Math.min(audio.currentTime + (d?.seekOffset || 10), audio.duration || Infinity); syncPositionState(); });
  set('seekbackward', d => { audio.currentTime = Math.max(0, audio.currentTime - (d?.seekOffset || 10)); syncPositionState(); });
}

// Tell the media session where we are. WebKit's MPRIS bridge needs this for SetPosition
// (playerctl position 42 / clicking a widget's progress bar). Radio streams have no duration: skip.
let lastPosSync = 0;
function syncPositionState(force = true) {
  if (!('mediaSession' in navigator) || !navigator.mediaSession.setPositionState) return;
  const now = performance.now();
  if (!force && now - lastPosSync < 1000) return;
  lastPosSync = now;
  try {
    const d = audio.duration;
    if (isFinite(d) && d > 0) navigator.mediaSession.setPositionState({ duration: d, playbackRate: audio.playbackRate || 1, position: Math.min(audio.currentTime, d) });
    else navigator.mediaSession.setPositionState();
  } catch (e) { }
}
audio.addEventListener('timeupdate', () => syncPositionState(false));
for (const ev of ['durationchange', 'seeked', 'ratechange', 'play', 'pause']) audio.addEventListener(ev, () => syncPositionState());

// MPRIS lives in the Rust process (src/mpris.rs) so the taskbar can tie it to
// Codec's window. Report the player state; commands come back via codecMpris.
let mprisTimer = 0;
function mprisSync(seeked = false) {
  clearTimeout(mprisTimer);
  mprisTimer = setTimeout(() => {
    const t = P.cur, d = audio.duration;
    post('mpris', {
      status: !t ? 'Stopped' : audio.paused ? 'Paused' : 'Playing',
      id: t?.id || '', title: t?.title || '', artist: t?.artist || '', album: t?.album || '', art: t?.art || '',
      length: isFinite(d) ? d : 0, position: audio.currentTime || 0,
      seekable: !!t && t.kind !== 'radio' && isFinite(d) && d > 0,
      volume: audio.volume, seeked,
    });
  }, seeked ? 0 : 60);
}
for (const ev of ['play', 'pause', 'playing', 'durationchange', 'loadedmetadata', 'ratechange', 'volumechange', 'emptied']) audio.addEventListener(ev, () => mprisSync());
audio.addEventListener('seeked', () => mprisSync(true));
window.codecMpris = ({ action, value }) => {
  const seekable = P.cur && P.cur.kind !== 'radio' && isFinite(audio.duration);
  switch (action) {
    case 'play': if (P.cur) audio.play(); else toggle(); break;
    case 'pause': audio.pause(); break;
    case 'playpause': toggle(); break;
    case 'stop': audio.pause(); if (seekable) audio.currentTime = 0; break;
    case 'next': next(); break;
    case 'previous': prev(); break;
    case 'seek': if (seekable) audio.currentTime = Math.max(0, Math.min(audio.currentTime + value, audio.duration)); break;
    case 'setpos': if (seekable && value <= audio.duration) audio.currentTime = value; break;
    case 'volume': audio.volume = value; break;
  }
};

function onTrackChange() {
  mprisSync();
  const t = P.cur;
  if ('mediaSession' in navigator && t) {
    const art = /^https?:/.test(t.art) ? [{ src: t.art, sizes: '600x600' }] : [];
    navigator.mediaSession.metadata = new MediaMetadata({ title: t.title, artist: t.artist, album: t.album || '', artwork: art });
  }
  document.title = t ? `${t.title} · ${t.artist} — Codec` : 'Codec';
  $$('tr.tr').forEach(r => r.classList.toggle('playing', r.dataset.id === t?.id));
  renderNowPlaying(); renderStatus(); refreshQueueView(); renderSidebarPlaying();
  showNowPlaying(t);
  if (t) post('nowPlaying', { title: t.title, artist: t.artist, art: t.art || '' });
}

// Small glass popup, bottom-right: now playing "<song>" by <artist>. Shown on every track change.
let npTimer = 0;
function showNowPlaying(t) {
  const el = $('#nowplaying');
  if (!el || !t) return;
  const eq = h('span', { class: 'eqbars' }, h('i'), h('i'), h('i'));
  const txt = h('span', { class: 'np-txt' },
    h('span', { class: 'np-kw' }, 'now playing '),
    h('span', { class: 'np-str' }, `"${t.title || 'Unknown'}"`),
    h('span', { class: 'np-kw' }, ' by '),
    h('span', { class: 'np-fn' }, t.artist || 'Unknown'),
    h('span', { class: 'np-caret' }));
  el.replaceChildren(eq, txt);
  el.title = `${t.title} by ${t.artist}`;
  el.classList.add('on'); document.body.classList.add('np-on');
  clearTimeout(npTimer);
  npTimer = setTimeout(() => { el.classList.remove('on'); document.body.classList.remove('np-on'); }, 4500);
}

// ───────────────────────── player UI ─────────────────────────
let barDrag = null;
function makeBar(onSet, cls = '') {
  const fill = h('div', { class: 'fill' }), knob = h('div', { class: 'knob' });
  const bar = h('div', { class: 'bar ' + cls }, h('div', { class: 'track' }, fill), knob);
  const at = e => { const r = bar.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); };
  bar.addEventListener('mousedown', e => { barDrag = { bar, onSet, at }; onSet(at(e), false); e.preventDefault(); });
  bar.set = f => { fill.style.width = (f * 100) + '%'; knob.style.left = (f * 100) + '%'; };
  return bar;
}
window.addEventListener('mousemove', e => { if (barDrag) barDrag.onSet(barDrag.at(e), false); });
window.addEventListener('mouseup', e => { if (barDrag) { barDrag.onSet(barDrag.at(e), true); barDrag = null; } });

const PL = {};
function buildPlayer() {
  PL.cover = h('div', { class: 'cover' }, ic('music'));
  PL.t1 = h('div', { class: 't1' }, 'Nothing playing');
  PL.t2 = h('div', { class: 't2', onclick: () => P.cur && P.cur.kind !== 'radio' && openArtist(P.cur.artist.split(/,|&| feat/)[0].trim()) }, '// press play');
  PL.add = h('button', { class: 'pbtn', title: 'Add to playlist', onclick: e => P.cur && addToPlaylistMenu(e, [P.cur]) }, ic('listplus', 'sm'));
  PL.shuffle = h('button', { class: 'pbtn', title: 'Shuffle', onclick: () => setShuffle(!S.shuffle) }, ic('shuffle', 'sm'));
  PL.prev = h('button', { class: 'pbtn', title: 'Previous (Ctrl+←)', onclick: prev }, ic('prev', 'sm'));
  PL.play = h('button', { class: 'pbtn main', title: 'Play / Pause (Space)', onclick: toggle }, ic('play', 'sm'));
  PL.next = h('button', { class: 'pbtn', title: 'Next (Ctrl+→)', onclick: () => next() }, ic('next', 'sm'));
  PL.repeat = h('button', { class: 'pbtn', title: 'Loop this song (Ctrl+R cycles repeat modes)', onclick: toggleLoopOne }, ic('repeat', 'sm'));
  PL.cur = h('span', { class: 'tm' }, '0:00');
  PL.dur = h('span', { class: 'tm' }, '–:––');
  PL.bar = makeBar((f, done) => {
    if (!isFinite(audio.duration) || P.cur?.kind === 'radio') return;
    PL.bar.set(f); PL.cur.textContent = fmt(f * audio.duration);
    if (done) audio.currentTime = f * audio.duration;
  });
  PL.mute = h('button', { class: 'pbtn', title: 'Mute (M)', onclick: () => { S.muted = !S.muted; audio.muted = S.muted; save(); renderVolume(); } }, ic('vol', 'sm'));
  PL.vol = makeBar(f => setVolume(f), 'vol');
  PL.queue = h('button', { class: 'pbtn', title: 'Queue', onclick: () => openView('queue') }, ic('queue', 'sm'));
  // widgets for the panels (see "panels" below)
  PL.npEl = h('div', { class: 'np' }, PL.cover, h('div', { class: 'txt' }, PL.t1, PL.t2), PL.add);
  PL.btnsEl = h('div', { class: 'btns' }, PL.shuffle, PL.prev, PL.play, PL.repeat, PL.next);
  PL.progEl = h('div', { class: 'prog' }, PL.cur, PL.bar, PL.dur);
  PL.ctlEl = h('div', { class: 'ctl' });
  PL.volEl = h('div', { class: 'right' }, PL.mute, PL.vol);
}
function artEl(src, fallback = 'music') {
  if (!src) return ic(fallback);
  const img = h('img', { src, loading: 'lazy', alt: '' });
  img.addEventListener('error', () => img.replaceWith(ic(fallback)));
  return img;
}
function renderNowPlaying() {
  const t = P.cur;
  PL.cover.replaceChildren(artEl(t?.art, t?.kind === 'radio' ? 'radio' : 'music'));
  PL.t1.textContent = t ? t.title : 'Nothing playing';
  PL.t2.textContent = t ? (t.kind === 'radio' ? `● LIVE · ${t.artist}` : t.artist + (t.kind === 'preview' ? '  · 30s preview' : '')) : '// press play';
  PL.bar.classList.toggle('live', t?.kind === 'radio');
  renderProgress();
}
function renderPlayerState() {
  PL.play.replaceChildren(ic(audio.paused ? 'play' : 'pause', 'sm'));
  PL.shuffle.classList.toggle('on', S.shuffle);
  PL.repeat.classList.toggle('on', S.repeat === 'one');
  PL.repeat.replaceChildren(ic('repeat', 'sm'), h('span', { class: 'one' }, '1'));
  for (const b of document.querySelectorAll('.btn[data-loop]')) b.classList.toggle('on', loopingCtx(b.dataset.loop));
  renderStatus();
}
function renderProgress() {
  if (barDrag?.bar === PL.bar) return;
  if (P.cur?.kind === 'radio') { PL.cur.textContent = fmt(audio.currentTime); PL.dur.textContent = 'LIVE'; return; }
  const d = audio.duration;
  PL.cur.textContent = fmt(audio.currentTime || 0).replace('–:––', '0:00');
  PL.dur.textContent = fmt(isFinite(d) ? d : P.cur?.duration);
  PL.bar.set(isFinite(d) && d > 0 ? audio.currentTime / d : 0);
}
function renderVolume() {
  PL.vol.set(S.muted ? 0 : S.volume);
  PL.mute.replaceChildren(ic(S.muted || S.volume === 0 ? 'mute' : 'vol', 'sm'));
  renderStatus();
}

// ───────────────────────── panels (Plasma-style, customizable) ─────────────────────────
// Each panel is a row of widgets. Right-click a panel → "Edit panels" to move, add and
// remove widgets, drag its edge to change the height, move it to the top, or make it float.
const si = (content, title, onclick) => h('div', { class: 'si', title, onclick }, content);
let themeName = 'MIDNIGHT';
const fmtClock = () => new Date().toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
// el: one persistent element (moved between panels) · render: rebuilt on every refresh (null = hidden)
// parts: things a widget shows; two widgets that share a part can't both be placed.
const WIDGETS = {
  nowplaying: { group: 'player', name: 'Now playing', icon: 'music', desc: 'Cover art, title and artist, add to playlist', el: () => PL.npEl },
  controls: { group: 'player', name: 'Player controls', icon: 'play', desc: 'Transport buttons above the seek bar', parts: ['transport', 'seek'], el: () => { PL.ctlEl.replaceChildren(PL.btnsEl, PL.progEl); return PL.ctlEl; } },
  transport: { group: 'player', name: 'Transport buttons', icon: 'next', desc: 'Shuffle, previous, play/pause, loop song, next', parts: ['transport'], el: () => PL.btnsEl },
  seek: { group: 'player', name: 'Seek bar', icon: 'disc', desc: 'Elapsed time, progress, duration', parts: ['seek'], el: () => PL.progEl },
  volume: { group: 'player', name: 'Volume', icon: 'vol', desc: 'Mute button and volume slider', el: () => PL.volEl },
  queuebtn: { group: 'player', name: 'Queue button', icon: 'queue', desc: 'Opens the play queue', el: () => PL.queue },
  playstate: { group: 'status', name: 'Playback state', icon: 'music', desc: 'playing / paused · opens the queue', render: () => si([ic('music', 'xs'), P.cur ? (audio.paused ? 'paused' : 'playing') : 'codec'], 'Now playing', () => P.cur && openView('queue')) },
  source: { group: 'status', name: 'Source', icon: 'globe', desc: 'Where the current song comes from', render: () => si(P.cur ? { local: 'full song · local', preview: 'preview · 30s', cc: 'full song · archive', radio: 'radio · LIVE' }[P.cur.kind] : 'idle', 'Source') },
  queuepos: { group: 'status', name: 'Queue position', icon: 'queue', desc: 'Track number in the queue', render: () => P.list.length ? si(`${P.pos + 1}/${P.list.length}`, 'Queue position', () => openView('queue')) : null },
  modes: { group: 'status', name: 'Shuffle & repeat', icon: 'shuffle', desc: 'Shows when shuffle or repeat is on', render: () => {
    const a = [S.shuffle ? si('shuffle', 'Shuffle on', () => setShuffle(false)) : null, S.repeat !== 'off' ? si(`repeat:${S.repeat}`, 'Repeat', cycleRepeat) : null].filter(Boolean);
    return a.length ? a : null;
  } },
  library: { group: 'status', name: 'Library count', icon: 'library', desc: 'Number of local songs', render: () => si(LIB.loading ? 'scanning…' : `${LIB.tracks.length.toLocaleString()} local`, 'Library', () => openView('library')) },
  playlists: { group: 'status', name: 'Playlist count', icon: 'listplus', desc: 'Number of playlists', render: () => si(`${S.playlists.length} playlists`, 'Playlists') },
  voltext: { group: 'status', name: 'Volume level', icon: 'vol', desc: 'Volume as text', render: () => si(`vol ${S.muted ? 'muted' : Math.round(S.volume * 100) + '%'}`, 'Volume') },
  account: { group: 'status', name: 'Account', icon: 'user', desc: 'Who is signed in · account menu', render: () => USER ? si([ic('user', 'xs'), USER], 'Account', e => accountMenu(e)) : null },
  theme: { group: 'status', name: 'Theme', icon: 'gear', desc: 'Current SYNTAX theme · opens settings', render: () => si(`SYNTAX · ${themeName}`, 'Theme follows heat-mode', () => openView('settings')) },
  palette: { group: 'status', name: 'Command palette', icon: 'search', desc: 'Opens the command palette (Ctrl+P)', render: () => si([ic('search', 'xs'), 'Ctrl+P'], 'Command palette', () => openPalette()) },
  search: { group: 'status', name: 'Search button', icon: 'search', desc: 'Opens search everything (Ctrl+L)', render: () => si([ic('search', 'xs'), 'search'], 'Search everything', () => openView('search')) },
  clock: { group: 'status', name: 'Digital clock', icon: 'refresh', desc: 'The current time', render: () => si(fmtClock(), new Date().toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' })) },
  encoding: { group: 'status', name: 'Encoding', icon: 'files', desc: 'UTF-8 — purely decorative', render: () => si('UTF-8', '') },
  spacer: { group: 'layout', name: 'Panel spacer', icon: 'x', desc: 'Flexible space that pushes widgets apart', multi: true, render: () => '' },
  sep: { group: 'layout', name: 'Separator', icon: 'chev', desc: 'A thin divider line', multi: true, render: () => '' },
};
const partsOf = w => WIDGETS[w].parts || [w];
const PANEL_IDS = ['player', 'status'];
const PANEL_NAMES = { player: 'Player panel', status: 'Status bar' };
const PANEL_LIMITS = { player: [34, 160], status: [18, 48] };
const DEFAULT_UI = () => ({
  panels: {
    player: { pos: 'bottom', height: 76, floating: false, hidden: false, widgets: ['nowplaying', 'controls', 'spacer', 'queuebtn', 'volume'] },
    status: { pos: 'bottom', height: 24, floating: false, hidden: false, widgets: ['playstate', 'source', 'queuepos', 'modes', 'spacer', 'library', 'playlists', 'voltext', 'account', 'theme', 'encoding', 'palette'] },
  },
});
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
function sanitizeUI() {
  const d = DEFAULT_UI(), u = S.ui && typeof S.ui === 'object' ? S.ui : {};
  const out = { panels: {} };
  const used = new Set();
  for (const id of PANEL_IDS) {
    const p = (u.panels && u.panels[id]) || {}, dp = d.panels[id], [lo, hi] = PANEL_LIMITS[id];
    const widgets = [];
    for (const w of Array.isArray(p.widgets) ? p.widgets : dp.widgets) {
      if (!WIDGETS[w]) continue;
      if (!WIDGETS[w].multi) { if (partsOf(w).some(x => used.has(x))) continue; partsOf(w).forEach(x => used.add(x)); }
      widgets.push(w);
    }
    out.panels[id] = { pos: p.pos === 'top' ? 'top' : 'bottom', height: clamp(+p.height || dp.height, lo, hi), floating: !!p.floating, hidden: !!p.hidden, widgets };
  }
  S.ui = out;
}
function usedParts() {
  const used = new Set();
  for (const id of PANEL_IDS) for (const w of S.ui.panels[id].widgets) if (!WIDGETS[w].multi) partsOf(w).forEach(x => used.add(x));
  return used;
}
const widgetAvailable = w => WIDGETS[w].multi || !partsOf(w).some(x => usedParts().has(x));

let editing = false, selPanel = 'player', dragW = null;
function layoutPanels() {
  for (const id of PANEL_IDS) {
    const cfg = S.ui.panels[id], el = $('#' + id);
    el.className = 'panel';
    el.classList.toggle('top', cfg.pos === 'top');
    el.classList.toggle('floating', cfg.floating);
    el.classList.toggle('hidden', cfg.hidden);
    el.classList.toggle('compact', cfg.height < 62);
    el.classList.toggle('tiny', cfg.height < 44);
    el.classList.toggle('sel', editing && selPanel === id);
    el.style.setProperty('--h', cfg.height + 'px');
    // outermost panel is the status bar, both at the top and the bottom
    el.style.order = (cfg.pos === 'top' ? -1 : 1) * (id === 'status' ? 2 : 1);
    const slots = cfg.widgets.map((w, i) => makeSlot(id, w, i));
    el.replaceChildren(...slots, ...(editing ? [h('div', { class: 'p-tag' }, PANEL_NAMES[id] + (cfg.hidden ? ' · hidden' : '')), panelGrip(id)] : []));
  }
  refreshPanels();
  const bottom = PANEL_IDS.filter(id => S.ui.panels[id].pos === 'bottom' && !S.ui.panels[id].hidden).reduce((n, id) => n + S.ui.panels[id].height + (S.ui.panels[id].floating ? 10 : 0), 0);
  document.documentElement.style.setProperty('--toast-b', (bottom + 12) + 'px');
  renderEditbar();
  if ($('#drawer').classList.contains('on')) renderDrawer();
}
function makeSlot(panel, w, i) {
  const W = WIDGETS[w];
  const slot = h('div', { class: 'w', dataset: { w, i: String(i) } }, h('div', { class: 'wc' }, W.el ? W.el() : null));
  if (editing) {
    slot.draggable = true;
    slot.title = W.name + ' — drag to move';
    slot.append(h('button', { class: 'w-x', title: 'Remove ' + W.name, onclick: e => { e.stopPropagation(); removeWidget(panel, i); } }, ic('x')));
    slot.addEventListener('dragstart', e => {
      dragW = { panel, i };
      e.dataTransfer.setData('application/x-codec-widget', w);
      e.dataTransfer.effectAllowed = 'move';
      slot.classList.add('dragging');
    });
    slot.addEventListener('dragend', endWidgetDrag);
  }
  return slot;
}
// re-render the text widgets (status bar items, clock…)
function refreshPanels() {
  for (const slot of $$('.panel > .w')) {
    const W = WIDGETS[slot.dataset.w];
    if (!W.render) continue;
    let c = W.render();
    const empty = c == null;
    if (empty && editing) c = h('span', { class: 'ghost' }, W.name);
    slot.firstChild.replaceChildren(...[c ?? []].flat());
    slot.classList.toggle('empty', empty && !W.multi);
  }
  $('#status').classList.toggle('live', P.cur?.kind === 'radio' && !audio.paused);
}
function renderStatus() { refreshPanels(); }
setInterval(() => { for (const s of $$('.panel > .w[data-w=clock] .si')) s.textContent = fmtClock(); }, 10000);

function setUI(fn) { fn(S.ui); save(); layoutPanels(); }
function removeWidget(panel, i) { setUI(u => u.panels[panel].widgets.splice(i, 1)); }
function addWidget(w, panel = selPanel, at) {
  if (!widgetAvailable(w)) { toast(`${WIDGETS[w].name} is already on a panel`); return; }
  setUI(u => { const ws = u.panels[panel].widgets; ws.splice(at ?? ws.length, 0, w); });
}
function endWidgetDrag() {
  dragW = null;
  $$('.drop-mark').forEach(m => m.remove());
  $$('.w.dragging').forEach(s => s.classList.remove('dragging'));
  $('#drawer').classList.remove('droptarget');
}
function dropIndex(panelEl, x) {
  const slots = $$(':scope > .w', panelEl);
  for (let i = 0; i < slots.length; i++) { const r = slots[i].getBoundingClientRect(); if (x < r.left + r.width / 2) return { i, x: r.left }; }
  const last = slots[slots.length - 1]?.getBoundingClientRect();
  return { i: slots.length, x: last ? last.right : panelEl.getBoundingClientRect().left + 10 };
}
for (const id of PANEL_IDS) {
  const el = $('#' + id);
  el.addEventListener('dragover', e => {
    if (!editing || !e.dataTransfer.types.includes('application/x-codec-widget')) return;
    e.preventDefault();
    const { x } = dropIndex(el, e.clientX);
    let m = $(':scope > .drop-mark', el);
    if (!m) { $$('.drop-mark').forEach(o => o.remove()); m = h('div', { class: 'drop-mark' }); el.append(m); }
    m.style.left = (x - el.getBoundingClientRect().left) + 'px';
  });
  el.addEventListener('dragleave', e => { if (!el.contains(e.relatedTarget)) $(':scope > .drop-mark', el)?.remove(); });
  el.addEventListener('drop', e => {
    if (!editing || !e.dataTransfer.types.includes('application/x-codec-widget')) return;
    e.preventDefault();
    let { i } = dropIndex(el, e.clientX);
    const w = e.dataTransfer.getData('application/x-codec-widget');
    const from = dragW;
    endWidgetDrag();
    selPanel = id;
    if (from) setUI(u => {
      const [moved] = u.panels[from.panel].widgets.splice(from.i, 1);
      if (from.panel === id && from.i < i) i--;
      u.panels[id].widgets.splice(i, 0, moved);
    });
    else if (WIDGETS[w]) addWidget(w, id, i);
  });
  el.addEventListener('click', e => { if (editing && selPanel !== id) { selPanel = id; layoutPanels(); } }, true);
}
// right-click anywhere on a panel → panel menu (capture phase, so nothing inside can swallow it)
document.addEventListener('contextmenu', e => {
  const path = e.composedPath();
  if (path.some(n => n.matches?.('input, textarea, #menu'))) return;
  const panel = path.find(n => n.classList?.contains('panel'));
  if (panel) panelMenu(e, panel.dataset.panel);
}, true);
function panelMenu(e, id) {
  const cfg = S.ui.panels[id];
  showMenu(e, [
    { header: PANEL_NAMES[id].toLowerCase() },
    editing ? { label: 'Done editing', icon: 'x', action: () => setEditing(false) } : { label: 'Edit panels…', icon: 'edit', action: () => { selPanel = id; setEditing(true); } },
    { label: 'Add widgets…', icon: 'plus', action: () => { selPanel = id; openDrawer(); } },
    'sep',
    { label: cfg.pos === 'top' ? 'Move to bottom' : 'Move to top', icon: 'chev', action: () => setUI(u => { u.panels[id].pos = cfg.pos === 'top' ? 'bottom' : 'top'; }) },
    { label: cfg.floating ? 'Attach to edge' : 'Floating panel', icon: 'disc', action: () => setUI(u => { u.panels[id].floating = !cfg.floating; }) },
    ...PANEL_IDS.filter(o => o !== id || !cfg.hidden).map(o => ({ label: (S.ui.panels[o].hidden ? 'Show ' : 'Hide ') + PANEL_NAMES[o].toLowerCase(), icon: 'files', action: () => togglePanel(o) })),
  ]);
}
function togglePanel(id) { setUI(u => { u.panels[id].hidden = !u.panels[id].hidden; }); }
function setEditing(on) {
  editing = on;
  document.body.classList.toggle('editing', on);
  if (!on) closeDrawer();
  hideMenu();
  layoutPanels();
}

// drag the panel's edge to change its height
function panelGrip(id) {
  const g = h('div', { class: 'p-grip', title: 'Drag to change the height' });
  g.addEventListener('pointerdown', e => {
    e.preventDefault(); e.stopPropagation();
    g.setPointerCapture(e.pointerId);
    const cfg = S.ui.panels[id], y0 = e.clientY, h0 = cfg.height, [lo, hi] = PANEL_LIMITS[id];
    const el = $('#' + id);
    document.body.classList.add('resizing');
    const move = ev => {
      cfg.height = Math.round(clamp(h0 + (cfg.pos === 'top' ? ev.clientY - y0 : y0 - ev.clientY), lo, hi));
      el.style.setProperty('--h', cfg.height + 'px');
      el.classList.toggle('compact', cfg.height < 62);
      el.classList.toggle('tiny', cfg.height < 44);
      const v = $('#editbar .val'); if (v && selPanel === id) v.textContent = cfg.height + 'px';
    };
    const up = () => {
      g.removeEventListener('pointermove', move); g.removeEventListener('pointerup', up); g.removeEventListener('pointercancel', up);
      document.body.classList.remove('resizing');
      save(); layoutPanels();
    };
    g.addEventListener('pointermove', move); g.addEventListener('pointerup', up); g.addEventListener('pointercancel', up);
  });
  return g;
}

// floating toolbar shown while editing (like Plasma's panel configuration bar)
function renderEditbar() {
  const bar = $('#editbar');
  if (!editing) { bar.replaceChildren(); return; }
  const id = selPanel, cfg = S.ui.panels[id], [lo, hi] = PANEL_LIMITS[id];
  const seg = (opts, cur, set) => h('div', { class: 'seg' }, opts.map(([v, l]) => h('div', { class: v === cur ? 'on' : '', onclick: () => set(v) }, l)));
  const chk = (label, val, set) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: val, onchange: e => set(e.target.checked) }), label);
  const step = d => setUI(u => { u.panels[id].height = clamp(cfg.height + d, lo, hi); });
  bar.replaceChildren(
    seg(PANEL_IDS.map(p => [p, PANEL_NAMES[p]]), id, v => { selPanel = v; layoutPanels(); }),
    h('div', { class: 'vr' }),
    h('div', { class: 'grp' }, h('span', { class: 'lbl' }, 'height'),
      h('button', { class: 'iconbtn', title: 'Thinner', onclick: () => step(-2) }, '−'),
      h('span', { class: 'val' }, cfg.height + 'px'),
      h('button', { class: 'iconbtn', title: 'Thicker', onclick: () => step(2) }, '+')),
    h('div', { class: 'grp' }, h('span', { class: 'lbl' }, 'position'), seg([['top', 'top'], ['bottom', 'bottom']], cfg.pos, v => setUI(u => { u.panels[id].pos = v; }))),
    chk('floating', cfg.floating, v => setUI(u => { u.panels[id].floating = v; })),
    chk('visible', !cfg.hidden, v => setUI(u => { u.panels[id].hidden = !v; })),
    h('div', { class: 'vr' }),
    h('button', { class: 'btn', onclick: openDrawer }, ic('plus', 'xs'), 'add widgets'),
    h('button', { class: 'btn ghost', title: 'Put both panels back the way they were', onclick: resetPanels }, ic('refresh', 'xs'), 'reset'),
    h('button', { class: 'btn pri', onclick: () => setEditing(false) }, 'done'),
  );
  // sit just inside the screen, next to the selected panel
  const r = $('#' + id).getBoundingClientRect();
  bar.style.top = bar.style.bottom = '';
  if (cfg.pos === 'top') bar.style.top = Math.min(innerHeight - 60, r.bottom + 14) + 'px';
  else bar.style.bottom = Math.min(innerHeight - 60, innerHeight - r.top + 14) + 'px';
}
function resetPanels() {
  const d = DEFAULT_UI();
  setUI(u => { u.panels = d.panels; });
  toast('Panels reset to default');
}
addEventListener('resize', () => editing && renderEditbar());

// "Add widgets" drawer: drag a widget onto a panel, or click it to add it to the selected panel
let drawerQuery = '';
function openDrawer() {
  if (!editing) setEditing(true);
  $('#drawer').classList.add('on');
  renderDrawer();
  setTimeout(() => $('#drawer .ds')?.focus(), 50);
}
function closeDrawer() { $('#drawer').classList.remove('on'); }
function renderDrawer() {
  const d = $('#drawer');
  const q = drawerQuery.toLowerCase();
  const card = ([w, W]) => {
    const ok = widgetAvailable(w);
    const c = h('div', { class: 'wcard' + (ok ? '' : ' used'), draggable: ok, title: ok ? `Drag onto a panel, or click to add to the ${PANEL_NAMES[selPanel].toLowerCase()}` : 'Already on a panel',
      onclick: () => ok && addWidget(w) },
      h('div', { class: 'wi' }, ic(W.icon, 'sm')), h('div', null, h('div', { class: 'wn' }, W.name), h('div', { class: 'wd' }, W.desc)));
    if (ok) {
      c.addEventListener('dragstart', e => { dragW = null; e.dataTransfer.setData('application/x-codec-widget', w); e.dataTransfer.effectAllowed = 'copy'; });
      c.addEventListener('dragend', endWidgetDrag);
    }
    return c;
  };
  const list = h('div', { class: 'dl' });
  for (const [g, label] of [['player', 'player'], ['status', 'status & info'], ['layout', 'layout']]) {
    const items = Object.entries(WIDGETS).filter(([w, W]) => W.group === g && (!q || (W.name + ' ' + W.desc).toLowerCase().includes(q)));
    if (items.length) list.append(h('div', { class: 'dgrp' }, label), ...items.map(card));
  }
  const search = h('input', { class: 'input ds', placeholder: 'search widgets…', value: drawerQuery, oninput: e => { drawerQuery = e.target.value; const pos = e.target.selectionStart; renderDrawer(); const s = $('#drawer .ds'); s.focus(); s.setSelectionRange(pos, pos); } });
  d.replaceChildren(
    h('div', { class: 'dh' }, ic('plus', 'sm'), 'Add widgets', h('div', { class: 'spacer' }), h('button', { class: 'iconbtn', title: 'Close', onclick: closeDrawer }, ic('x', 'xs'))),
    search,
    h('div', { class: 'dhint' }, `// drag onto a panel · click adds to the ${PANEL_NAMES[selPanel].toLowerCase()} · drop a panel widget here to remove it`),
    list,
  );
}
{
  const d = $('#drawer');
  d.addEventListener('dragover', e => { if (dragW && e.dataTransfer.types.includes('application/x-codec-widget')) { e.preventDefault(); d.classList.add('droptarget'); } });
  d.addEventListener('dragleave', e => { if (!d.contains(e.relatedTarget)) d.classList.remove('droptarget'); });
  d.addEventListener('drop', e => { if (!dragW) return; e.preventDefault(); const f = dragW; endWidgetDrag(); removeWidget(f.panel, f.i); });
}

// ───────────────────────── tabs / views ─────────────────────────
const VIEWS = {
  welcome: { label: 'welcome', ext: '.md', fi: 'M↓', cls: 'md', icon: 'home', crumbs: ['codec'], render: renderWelcome },
  library: { label: 'library', ext: '.ts', fi: 'TS', cls: 'lib', icon: 'library', crumbs: ['codec'], render: renderLibrary },
  search: { label: 'search', ext: '.sh', fi: '$', cls: 'st', icon: 'search', crumbs: ['codec'], render: renderSearch },
  radio: { label: 'radio', ext: '.fm', fi: '))', cls: 'ar', icon: 'radio', crumbs: ['codec', 'sources'], render: renderRadio },
  free: { label: 'free', ext: '.cc', fi: 'cc', cls: 'pl', icon: 'globe', crumbs: ['codec', 'sources'], render: renderFree },
  queue: { label: 'queue', ext: '.log', fi: '≡', cls: 'md', icon: 'queue', crumbs: ['codec'], render: renderQueue },
  settings: { label: 'settings', ext: '.json', fi: '{}', cls: 'lib', icon: 'gear', crumbs: ['codec'], render: renderSettings },
};
let TABS = [];
let active = null;

function openTab(tab) {
  let t = TABS.find(x => x.key === tab.key);
  if (!t) { t = tab; const i = TABS.findIndex(x => x.key === active); TABS.splice(i + 1, 0, t); }
  else Object.assign(t, tab);
  active = t.key;
  renderTabs(); renderView();
}
function openView(name, extra = {}) {
  const v = VIEWS[name];
  openTab({ key: name, ...v, ...extra, render: el => v.render(el, extra) });
}
function openArtist(name) {
  openTab({ key: 'artist:' + name.toLowerCase(), label: slug(name), ext: '.artist', fi: '@', cls: 'ar', icon: 'user', crumbs: ['codec', 'artists'], render: el => renderArtist(el, name) });
}
function openPlaylist(id) {
  const p = getPlaylist(id); if (!p) return;
  openTab({ key: 'pl:' + id, label: slug(p.name), ext: '.playlist', fi: '♪', cls: 'pl', icon: 'files', crumbs: ['codec', 'playlists'], render: el => renderPlaylist(el, id) });
}
function openAlbum(spec) {
  openTab({ key: `album:${spec.kind}:${spec.id}`, label: slug(spec.title).slice(0, 28), ext: '.album', fi: '◉', cls: 'lib', icon: 'disc', crumbs: ['codec', 'albums'], render: el => renderAlbum(el, spec) });
}
function closeTab(key) {
  const i = TABS.findIndex(t => t.key === key);
  if (i < 0) return;
  TABS.splice(i, 1);
  if (active === key) active = TABS[Math.min(i, TABS.length - 1)]?.key || null;
  if (!TABS.length) return openView('welcome');
  renderTabs(); renderView();
}
function renderTabs() {
  $('#tabs').replaceChildren(...TABS.map(t => h('div', {
    class: 'tab' + (t.key === active ? ' on' : ''), title: t.label + t.ext,
    onclick: () => { active = t.key; renderTabs(); renderView(); },
    onauxclick: e => { if (e.button === 1) closeTab(t.key); },
  }, h('span', { class: 'fi ' + t.cls }, t.fi), h('span', { class: 't' }, t.label + t.ext),
    h('button', { class: 'iconbtn x', onclick: e => { e.stopPropagation(); closeTab(t.key); } }, ic('x', 'xs')))));
  $('.tab.on')?.scrollIntoView({ inline: 'nearest' });
  const t = TABS.find(x => x.key === active);
  $('#crumbs').replaceChildren(...(t ? [...t.crumbs.flatMap(c => [c, h('span', { class: 'sep' }, '›')]), h('b', null, t.label + t.ext)] : []));
  $$('#activity button').forEach(b => b.classList.toggle('on', b.dataset.view === active));
  renderSidebarActive();
}
let renderSeq = 0;
function renderView() {
  const t = TABS.find(x => x.key === active);
  const el = h('div', { class: 'page' });
  $('#view').replaceChildren(el);
  $('#view').scrollTop = 0;
  renderSeq++;
  if (t) t.render(el);
}
const stillHere = seq => seq === renderSeq;
function refreshQueueView() { if (active === 'queue') renderView(); }
function rerenderIf(prefix) { if (active && active.startsWith(prefix)) renderView(); }

// ───────────────────────── activity + sidebar ─────────────────────────
function buildActivity() {
  const b = (view, title) => h('button', { title, dataset: { view }, onclick: () => openView(view) }, ic(VIEWS[view].icon));
  $('#activity').append(
    b('welcome', 'Welcome'), b('library', 'Library — your files'), b('search', 'Search everything (Ctrl+L)'),
    b('radio', 'Live radio'), b('free', 'Free music (Creative Commons)'), b('queue', 'Queue'),
    h('div', { class: 'grow' }), h('button', { title: 'Account', onclick: e => accountMenu(e) }, ic('user')), b('settings', 'Settings'),
  );
}
const closedSecs = new Set(JSON.parse(localStorage.getItem('codec.closed') || '["artists"]'));
function sec(id, title, acts, body) {
  const s = h('div', { class: 'sec' + (closedSecs.has(id) ? ' closed' : '') });
  const head = h('div', { class: 'sec-h', onclick: () => {
    s.classList.toggle('closed');
    s.classList.contains('closed') ? closedSecs.add(id) : closedSecs.delete(id);
    localStorage.setItem('codec.closed', JSON.stringify([...closedSecs]));
  } }, ic('chev', 'xs chev'), title, h('div', { class: 'acts', onclick: e => e.stopPropagation() }, acts));
  s.append(head, h('div', { class: 'sec-b' }, body));
  return s;
}
function sideItem({ key, fi, cls, name, ext = '', count, onclick, oncontextmenu, drop }) {
  const el = h('div', { class: 'item', dataset: { key }, onclick, oncontextmenu },
    h('span', { class: 'fi ' + cls }, fi), h('span', { class: 'name' }, name, h('span', { class: 'ext' }, ext)),
    count != null ? h('span', { class: 'count' }, count) : '');
  if (drop) {
    el.addEventListener('dragover', e => { if (e.dataTransfer.types.includes('application/x-codec-tracks')) { e.preventDefault(); el.classList.add('drop'); } });
    el.addEventListener('dragleave', () => el.classList.remove('drop'));
    el.addEventListener('drop', e => { e.preventDefault(); el.classList.remove('drop'); try { drop(JSON.parse(e.dataTransfer.getData('application/x-codec-tracks'))); } catch (_) { } });
  }
  return el;
}
function renderSidebar() {
  const sb = $('#sidebar');
  const files = Object.entries(VIEWS).map(([k, v]) => sideItem({ key: k, fi: v.fi, cls: v.cls, name: v.label, ext: v.ext, onclick: () => openView(k) }));
  const pls = S.playlists.map(p => sideItem({
    key: 'pl:' + p.id, fi: '♪', cls: 'pl', name: slug(p.name), ext: '.playlist', count: p.tracks.length,
    onclick: () => openPlaylist(p.id), oncontextmenu: e => playlistMenu(e, p),
    drop: tracks => addToPlaylist(p.id, tracks),
  }));
  const feat = S.featured.map(a => sideItem({
    key: 'artist:' + a.toLowerCase(), fi: '@', cls: 'ar', name: slug(a), ext: '.artist', onclick: () => openArtist(a),
    oncontextmenu: e => showMenu(e, [{ label: 'Open', icon: 'user', action: () => openArtist(a) }, { label: 'Unpin from featured', icon: 'x', action: () => toggleFeatured(a) }]),
  }));
  const stations = S.favStations.map(s => sideItem({
    key: s.id, fi: '))', cls: 'st', name: s.title, onclick: () => playOne(s),
    oncontextmenu: e => trackMenu(e, s, {}),
  }));
  const localArtists = topLocalArtists(60).map(([a, n]) => sideItem({ key: 'artist:' + a.toLowerCase(), fi: '@', cls: 'ar', name: a, count: n, onclick: () => openArtist(a) }));
  sb.replaceChildren(
    h('div', { class: 'side-title' }, 'Explorer', h('button', { class: 'iconbtn', title: 'Command palette (Ctrl+P)', onclick: () => openPalette() }, ic('search', 'xs'))),
    sec('codec', 'codec', [], files),
    sec('playlists', 'playlists', [
      h('button', { class: 'iconbtn', title: 'New playlist from artists', onclick: () => fromArtistsModal() }, ic('bolt', 'xs')),
      h('button', { class: 'iconbtn', title: 'New playlist (Ctrl+N)', onclick: newPlaylist }, ic('plus', 'xs')),
    ], pls.length ? pls : h('div', { class: 'side-empty' }, '// no playlists yet — click + or ⚡')),
    sec('featured', 'featured artists', [h('button', { class: 'iconbtn', title: 'Pin an artist', onclick: pinArtistPrompt }, ic('plus', 'xs'))], feat),
    sec('stations', 'saved stations', [], stations.length ? stations : h('div', { class: 'side-empty' }, '// ★ a station to save it')),
    sec('artists', 'local artists', [h('button', { class: 'iconbtn', title: 'Rescan library', onclick: () => loadLibrary(true) }, ic('refresh', 'xs'))],
      localArtists.length ? localArtists : h('div', { class: 'side-empty' }, LIB.loading ? 'scanning…' : '// no local files')),
  );
  renderSidebarActive(); renderSidebarPlaying();
}
function renderSidebarActive() { $$('#sidebar .item').forEach(i => i.classList.toggle('on', i.dataset.key === active)); }
function renderSidebarPlaying() {
  $$('#sidebar .item .eqbars').forEach(e => e.remove());
  if (P.cur?.kind === 'radio') $$(`#sidebar .item[data-key="${CSS.escape(P.cur.id)}"]`).forEach(i => i.append(h('span', { class: 'eqbars', style: 'margin-left:auto' }, h('i'), h('i'), h('i'))));
}
function topLocalArtists(n) {
  const m = new Map();
  for (const t of LIB.tracks) if (t.artist && t.artist !== 'Unknown Artist') m.set(t.artist, (m.get(t.artist) || 0) + 1);
  return [...m].sort((a, b) => a[0].localeCompare(b[0])).slice(0, n);
}

// ───────────────────────── track table ─────────────────────────
function trackTable(tracks, opts = {}) {
  const { playlistId, showAlbum = true, showKind = true, numbered = true, onRemove } = opts;
  const body = h('tbody');
  const table = h('table', { class: 'tracks' },
    h('thead', null, h('tr', null,
      h('th', { class: 'c-ln' }, '#'), h('th', { class: 'c-title' }, '// title'), h('th', { class: 'c-artist' }, 'artist'),
      showAlbum ? h('th', { class: 'c-album' }, 'album') : '', showKind ? h('th', { class: 'c-kind' }, 'src') : '',
      h('th', { class: 'c-dur' }, 'time'), h('th', { class: 'c-x' }))),
    body);
  let selected = -1;
  tracks.forEach((t, i) => {
    const res = playable(t);
    const shown = res && res.kind === 'local' ? res : t;
    const missing = !res;
    const row = h('tr', {
      class: 'tr' + (P.cur?.id === shown.id ? ' playing' : '') + (missing ? ' na' : ''), dataset: { id: shown.id }, draggable: 'true',
      title: missing ? `Not in your library — add this song to ${LIB.folders[0] || MUSIC_DIR} to play it in full` : null,
      ondblclick: () => playList(tracks, i),
      onclick: () => { $$('tr.sel', body).forEach(r => r.classList.remove('sel')); row.classList.add('sel'); selected = i; },
      oncontextmenu: e => trackMenu(e, t, { tracks, index: i, playlistId }),
    },
      h('td', { class: 'c-ln' }, h('span', { class: 'n' }, numbered ? i + 1 : ''),
        h('span', { class: 'p', onclick: e => { e.stopPropagation(); P.cur?.id === shown.id ? toggle() : playList(tracks, i); } },
          P.cur?.id === shown.id && !audio.paused ? h('span', { class: 'eqbars' }, h('i'), h('i'), h('i')) : ic('play', 'xs'))),
      h('td', { class: 'c-title' }, h('div', { class: 'tt' }, t.art ? h('img', { class: 'thumb', src: t.art, loading: 'lazy', onerror: e => e.target.style.visibility = 'hidden' }) : h('span', { class: 'thumb' }), h('span', null, t.title))),
      h('td', { class: 'c-artist' }, t.kind === 'radio' ? t.artist : h('a', { onclick: e => { e.stopPropagation(); openArtist(t.artist.split(/,|&| feat\.? /)[0].trim()); } }, t.artist)),
      showAlbum ? h('td', { class: 'c-album' }, t.album || '') : '',
      showKind ? h('td', { class: 'c-kind' }, missing ? h('span', { class: 'badge na' }, 'not owned') : h('span', { class: 'badge ' + shown.kind }, shown.kind)) : '',
      h('td', { class: 'c-dur' }, t.kind === 'radio' ? 'live' : fmt(shown.kind === 'preview' ? (t.full || t.duration) : shown.duration)),
      h('td', { class: 'c-x' }, onRemove
        ? h('button', { class: 'iconbtn', title: 'Remove', onclick: e => { e.stopPropagation(); onRemove(i); } }, ic('x', 'xs'))
        : h('button', { class: 'iconbtn', title: 'Add to playlist', onclick: e => { e.stopPropagation(); addToPlaylistMenu(e, [t]); } }, ic('listplus', 'xs'))),
    );
    row.addEventListener('dragstart', e => {
      e.dataTransfer.setData('application/x-codec-tracks', JSON.stringify([t]));
      if (playlistId) e.dataTransfer.setData('application/x-codec-index', String(i));
      e.dataTransfer.effectAllowed = 'copyMove';
    });
    if (playlistId) {
      row.addEventListener('dragover', e => { if (e.dataTransfer.types.includes('application/x-codec-index')) { e.preventDefault(); row.classList.add('dragover'); } });
      row.addEventListener('dragleave', () => row.classList.remove('dragover'));
      row.addEventListener('drop', e => {
        e.preventDefault(); row.classList.remove('dragover');
        const from = parseInt(e.dataTransfer.getData('application/x-codec-index'));
        if (isNaN(from) || from === i) return;
        const p = getPlaylist(playlistId); const [m] = p.tracks.splice(from, 1); p.tracks.splice(from < i ? i - 1 : i, 0, m);
        save(); renderView();
      });
    }
    body.append(row);
  });
  table.addEventListener('keydown', e => { if (e.key === 'Enter' && selected >= 0) playList(tracks, selected); });
  return table;
}
const loading = (msg = 'loading') => h('div', { class: 'empty' }, h('span', { class: 'spin' }), msg + '…');
const failed = (what, err) => h('div', { class: 'empty' }, `// ${what} failed: ${err.message || err}`);

function card({ art, title, sub, onclick, onplay, station, oncontextmenu, fallback = 'music' }) {
  return h('div', { class: 'card' + (station ? ' station' : ''), onclick, oncontextmenu },
    h('div', { class: 'art' }, artEl(art, fallback)),
    onplay ? h('button', { class: 'play', title: 'Play', onclick: e => { e.stopPropagation(); onplay(); } }, ic('play', 'sm')) : '',
    h('div', { class: 'ct' }, title), h('div', { class: 'cs' }, sub || ''));
}
function stationCard(s, list) {
  const fav = S.favStations.some(x => x.id === s.id);
  const c = card({
    art: s.art, title: s.title, sub: s.artist, station: true, fallback: 'radio',
    onclick: () => playOne(s), onplay: () => playOne(s),
    oncontextmenu: e => trackMenu(e, s, {}),
  });
  c.append(h('button', {
    class: 'iconbtn', title: fav ? 'Unsave station' : 'Save station', style: `position:absolute;top:14px;right:14px;${fav ? 'color:var(--warmtext)' : ''}`,
    onclick: e => { e.stopPropagation(); toggleFavStation(s); renderView(); },
  }, ic('star', 'sm')));
  return c;
}
function toggleFavStation(s) {
  const i = S.favStations.findIndex(x => x.id === s.id);
  if (i >= 0) { S.favStations.splice(i, 1); toast(`Removed ${s.title}`); }
  else { S.favStations.push(s); toast(`Saved ${s.title}`); }
  save(); renderSidebar();
}

// ───────────────────────── menus ─────────────────────────
function showMenu(e, items) {
  e.preventDefault(); e.stopPropagation();
  const m = $('#menu');
  const mk = it => {
    if (it === 'sep') return h('div', { class: 'sep' });
    if (it.header) return h('div', { class: 'hd' }, it.header);
    if (it.group) return h('div', { class: 'scroll' }, it.group.map(mk));
    return h('div', { class: 'mi', onclick: () => { hideMenu(); it.action(); } }, it.icon ? ic(it.icon, 'xs') : h('span', { style: 'width:13px' }), it.label, it.k ? h('span', { class: 'k' }, it.k) : '');
  };
  m.replaceChildren(...items.filter(Boolean).map(mk));
  m.classList.add('on');
  const r = m.getBoundingClientRect();
  m.style.left = Math.min(e.clientX, innerWidth - r.width - 8) + 'px';
  m.style.top = Math.min(e.clientY, innerHeight - r.height - 8) + 'px';
}
function hideMenu() { $('#menu').classList.remove('on'); }
document.addEventListener('mousedown', e => { if (e.button !== 2 && !e.target.closest?.('#menu')) hideMenu(); });

function playlistTargets(tracks) {
  return [
    { header: 'add to playlist' },
    { label: 'New playlist…', icon: 'plus', action: async () => { const p = await newPlaylist(); if (p) addToPlaylist(p.id, tracks); } },
    S.playlists.length ? { group: S.playlists.map(p => ({ label: p.name, icon: 'files', action: () => addToPlaylist(p.id, tracks) })) } : null,
  ];
}
function addToPlaylistMenu(e, tracks) { showMenu(e, playlistTargets(tracks)); }
function trackMenu(e, t, { tracks, index, playlistId }) {
  const isRadio = t.kind === 'radio';
  const fav = isRadio && S.favStations.some(x => x.id === t.id);
  showMenu(e, [
    { label: 'Play', icon: 'play', action: () => tracks ? playList(tracks, index) : playOne(t) },
    { label: 'Play next', icon: 'next', action: () => playNext(t) },
    { label: 'Add to queue', icon: 'queue', action: () => enqueue(t) },
    isRadio ? { label: fav ? 'Unsave station' : 'Save station', icon: 'star', action: () => { toggleFavStation(t); renderView(); } } : null,
    !isRadio ? { label: 'Go to artist', icon: 'user', action: () => openArtist(t.artist.split(/,|&| feat\.? /)[0].trim()) } : null,
    t.kind === 'preview' && t.collectionId ? { label: 'Go to album', icon: 'disc', action: () => openAlbum({ kind: 'it', id: t.collectionId, title: t.album, artist: t.artist, art: t.art }) } : null,
    t.page ? { label: isRadio ? 'Open station website' : 'Open source page', icon: 'ext', action: () => post('openExternal', { url: t.page }) } : null,
    t.shared && t.addedBy ? { header: `added by ${t.addedBy}${t.addedAt ? ' · ' + t.addedAt.slice(0, 10) : ''}` } : null,
    t.kind === 'local' ? { label: 'Show in folder', icon: 'folder', action: () => post('openFolder', { path: t.path.replace(WIN ? /[\\/][^\\/]*$/ : /\/[^/]*$/, '') }) } : null,
    playlistId ? { label: 'Remove from playlist', icon: 'trash', action: () => removeFromPlaylist(playlistId, index) } : null,
    'sep',
    ...playlistTargets([t]),
  ]);
}
function playlistMenu(e, p) {
  showMenu(e, [
    { label: 'Play', icon: 'play', action: () => playList(p.tracks, 0, 'pl:' + p.id) },
    { label: 'Shuffle play', icon: 'shuffle', action: () => { setShuffle(true); playList(p.tracks, Math.floor(Math.random() * p.tracks.length), 'pl:' + p.id); } },
    { label: 'Loop playlist', icon: 'repeat', action: () => toggleLoopCtx('pl:' + p.id, p.tracks, 'playlist') },
    { label: 'Add to queue', icon: 'queue', action: () => enqueue(p.tracks) },
    'sep',
    { label: 'Add artists…', icon: 'bolt', action: () => fromArtistsModal(p.id) },
    { label: 'Rename…', icon: 'edit', action: () => renamePlaylist(p.id) },
    { label: 'Export JSON', icon: 'download', action: () => exportPlaylist(p) },
    { label: 'Delete', icon: 'trash', action: () => deletePlaylist(p.id) },
  ]);
}

// ───────────────────────── playlists ─────────────────────────
async function newPlaylist(name) {
  name = name || await promptModal('new playlist', 'name', `playlist ${S.playlists.length + 1}`);
  if (!name) return null;
  const p = { id: uid(), name: name.trim(), tracks: [], created: Date.now() };
  S.playlists.push(p); save(); renderSidebar(); renderStatus();
  openPlaylist(p.id);
  return p;
}
function addToPlaylist(id, tracks) {
  const p = getPlaylist(id); if (!p) return;
  const have = new Set(p.tracks.map(t => t.id));
  const add = [].concat(tracks).filter(t => !have.has(t.id));
  p.tracks.push(...add); save(); renderSidebar();
  toast(add.length ? `Added ${add.length === 1 ? `"${add[0].title}"` : add.length + ' tracks'} → ${p.name}` : `Already in ${p.name}`);
  rerenderIf('pl:' + id);
}
function removeFromPlaylist(id, index) {
  const p = getPlaylist(id); if (!p) return;
  p.tracks.splice(index, 1); save(); renderSidebar(); rerenderIf('pl:' + id);
}
async function renamePlaylist(id) {
  const p = getPlaylist(id); if (!p) return;
  const name = await promptModal('rename playlist', 'name', p.name);
  if (!name) return;
  p.name = name.trim(); save(); renderSidebar();
  const t = TABS.find(x => x.key === 'pl:' + id); if (t) t.label = slug(p.name);
  renderTabs(); rerenderIf('pl:' + id);
}
async function deletePlaylist(id) {
  const p = getPlaylist(id); if (!p) return;
  if (!await confirmModal(`delete ${slug(p.name)}.playlist?`, `${p.tracks.length} tracks — this can't be undone.`)) return;
  S.playlists = S.playlists.filter(x => x.id !== id); save(); renderSidebar(); renderStatus();
  closeTab('pl:' + id);
}
function exportPlaylist(p) {
  const a = h('a', { href: URL.createObjectURL(new Blob([JSON.stringify(p, null, 2)], { type: 'application/json' })), download: slug(p.name) + '.playlist.json' });
  document.body.append(a); a.click(); a.remove();
}

// Build a playlist from a list of artists: every local track + every official
// preview + matching Creative Commons uploads.
async function collectArtists(names, opts, log) {
  const out = [], seenIds = new Set(), seenTitles = new Set();
  const add = (t, preferLocal) => {
    const k = norm(t.artist.split(/,|&/)[0]) + '|' + norm(t.title);
    if (seenIds.has(t.id) || (!preferLocal && seenTitles.has(k))) return false;
    seenIds.add(t.id); seenTitles.add(k); out.push(t); return true;
  };
  for (const name of names) {
    log(`<span class="p">→</span> ${escapeHtml(name)}`);
    if (opts.local) {
      const loc = LIB.tracks.filter(t => artistMatch(t.artist, name))
        .sort((a, b) => a.album.localeCompare(b.album) || a.track - b.track || a.title.localeCompare(b.title));
      const n = loc.filter(t => add(t, true)).length;
      log(`  local files ......... <span class="ok">${n}</span>`);
    }
    if (opts.preview) {
      try {
        const a = await itFindArtist(name);
        if (!a) log(`  previews ............ <span class="err">artist not found</span>`);
        else {
          const songs = await itArtistSongs(a.artistId);
          const n = songs.filter(t => add(t, false)).length;
          log(`  catalog songs ....... <span class="ok">${n}</span>  <span style="opacity:.6">as "${escapeHtml(a.artistName)}"</span>`);
        }
      } catch (e) { log(`  previews ............ <span class="err">${escapeHtml(e.message)}</span>`); }
    }
    if (opts.cc) {
      try {
        const q = `creator:("${name.replace(/"/g, '')}")`;
        const albums = [...await iaSearch(q, 8, 'netlabels'), ...await iaSearch(q, 4, 'etree')].filter(a => artistMatch(a.creator, name));
        let n = 0;
        for (const a of albums) { try { n += (await iaAlbum(a.id)).tracks.filter(t => add(t, false)).length; } catch (_) { } }
        log(`  creative commons .... <span class="ok">${n}</span>`);
      } catch (e) { log(`  creative commons .... <span class="err">${escapeHtml(e.message)}</span>`); }
    }
  }
  return out;
}
function escapeHtml(s) { return String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c])); }

function fromArtistsModal(existingId) {
  const existing = existingId && getPlaylist(existingId);
  const name = h('input', { class: 'input', value: existing ? existing.name : '', placeholder: 'late night jazz', disabled: !!existing });
  const artists = h('textarea', { class: 'input', rows: 5, placeholder: 'Laufey\nbeabadoobee\nClairo' });
  const ck = (label, on) => { const i = h('input', { type: 'checkbox', checked: on }); return [i, h('label', { class: 'check' }, i, label)]; };
  const [cLocal, lLocal] = ck('my files (full songs)', true);
  const [cPrev, lPrev] = ck('full catalog (plays once you own it)', true);
  const [cCC, lCC] = ck('free archive releases', true);
  const term = h('div', { class: 'term' }, h('span', { class: 'cmt' }, '# every song by each artist.\n# songs you own play in full; the rest show as "not owned" until you add the files.'));
  const go = h('button', { class: 'btn pri' }, ic('bolt', 'xs'), existing ? 'add to playlist' : 'build playlist');
  const cancel = h('button', { class: 'btn ghost', onclick: closeOverlay }, 'cancel');
  const m = h('div', { class: 'modal' },
    h('div', { class: 'mh' }, h('span', { class: 'kw' }, existing ? 'append' : 'new'), h('span', { class: 'fn' }, 'playlist'), h('span', { class: 'cmt' }, '--from-artists')),
    h('div', { class: 'mb' },
      h('label', null, 'playlist name'), name,
      h('label', null, 'artists — one per line or comma separated'), artists,
      h('div', { class: 'row', style: 'gap:18px' }, lLocal, lPrev, lCC),
      term),
    h('div', { class: 'mf' }, cancel, go));
  openOverlay(m);
  (existing ? artists : name).focus();
  go.addEventListener('click', async () => {
    const list = artists.value.split(/[\n,]+/).map(s => s.trim()).filter(Boolean);
    const nm = existing ? existing.name : name.value.trim();
    if (!nm) return name.focus();
    if (!list.length) return artists.focus();
    go.disabled = true; cancel.disabled = true;
    term.replaceChildren();
    const log = html => { term.insertAdjacentHTML('beforeend', html + '\n'); term.scrollTop = term.scrollHeight; };
    log(`<span class="cmt">$ codec playlist --name "${escapeHtml(nm)}" --artists ${list.length}</span>`);
    const tracks = await collectArtists(list, { local: cLocal.checked, preview: cPrev.checked, cc: cCC.checked }, log);
    log(`\n<span class="ok">✓ ${tracks.length} tracks</span>`);
    await sleep(500);
    closeOverlay();
    if (!tracks.length) return toast('No tracks found for those artists', true);
    if (existing) addToPlaylist(existing.id, tracks);
    else {
      const p = { id: uid(), name: nm, tracks, created: Date.now() };
      S.playlists.push(p); save(); renderSidebar(); renderStatus(); openPlaylist(p.id);
      toast(`Created ${nm} — ${tracks.length} tracks`);
    }
  });
}

function toggleFeatured(name) {
  const i = S.featured.findIndex(a => a.toLowerCase() === name.toLowerCase());
  if (i >= 0) S.featured.splice(i, 1); else S.featured.push(name);
  save(); renderSidebar(); rerenderIf('artist:'); rerenderIf('welcome');
}
async function pinArtistPrompt() {
  const n = await promptModal('pin artist', 'artist name', '');
  if (n) { toggleFeatured(n.trim()); openArtist(n.trim()); }
}

// ───────────────────────── overlay: modal + palette ─────────────────────────
function openOverlay(content) {
  const o = $('#overlay');
  o.replaceChildren(content); o.classList.add('on');
}
function closeOverlay() { const o = $('#overlay'); o.classList.remove('on'); o.replaceChildren(); }
$('#overlay').addEventListener('mousedown', e => { if (e.target.id === 'overlay' && !e.target.classList.contains('lock')) closeOverlay(); });

function promptModal(title, label, initial = '') {
  return new Promise(res => {
    const inp = h('input', { class: 'input', value: initial });
    const done = v => { closeOverlay(); res(v); };
    const m = h('div', { class: 'modal', style: 'width:min(440px,92vw)' },
      h('div', { class: 'mh' }, h('span', { class: 'fn' }, title)),
      h('div', { class: 'mb' }, h('label', null, label), inp),
      h('div', { class: 'mf' }, h('button', { class: 'btn ghost', onclick: () => done(null) }, 'cancel'), h('button', { class: 'btn pri', onclick: () => done(inp.value.trim() || null) }, 'ok')));
    inp.addEventListener('keydown', e => { if (e.key === 'Enter') done(inp.value.trim() || null); if (e.key === 'Escape') done(null); });
    openOverlay(m); inp.focus(); inp.select();
  });
}
function confirmModal(title, text) {
  return new Promise(res => {
    const done = v => { closeOverlay(); res(v); };
    const ok = h('button', { class: 'btn pri', onclick: () => done(true) }, 'delete');
    openOverlay(h('div', { class: 'modal', style: 'width:min(440px,92vw)' },
      h('div', { class: 'mh' }, h('span', { class: 'kw' }, title)),
      h('div', { class: 'mb' }, h('div', { class: 'cmt' }, text)),
      h('div', { class: 'mf' }, h('button', { class: 'btn ghost', onclick: () => done(false) }, 'cancel'), ok)));
    ok.focus();
  });
}

const COMMANDS = [
  { label: 'Play / Pause', k: 'Space', run: toggle },
  { label: 'Next track', k: 'Ctrl+→', run: () => next() },
  { label: 'Previous track', k: 'Ctrl+←', run: prev },
  { label: 'Toggle shuffle', k: 'Ctrl+S', run: () => setShuffle(!S.shuffle) },
  { label: 'Cycle repeat', k: 'Ctrl+R', run: cycleRepeat },
  { label: 'New playlist', k: 'Ctrl+N', run: () => newPlaylist() },
  { label: 'New playlist from artists', k: 'Ctrl+Shift+N', run: () => fromArtistsModal() },
  { label: 'Search everything', k: 'Ctrl+L', run: () => openView('search') },
  { label: 'Go to Library', run: () => openView('library') },
  { label: 'Go to Radio', run: () => openView('radio') },
  { label: 'Go to Free music', run: () => openView('free') },
  { label: 'Go to Queue', run: () => openView('queue') },
  { label: 'Open Settings', k: 'Ctrl+,', run: () => openView('settings') },
  { label: 'Rescan music folders', run: () => loadLibrary(true) },
  { label: 'Add music to library…', run: () => post('importFiles') },
  { label: 'Add a folder of music to library…', run: () => post('importFolder') },
  { label: 'Link an extra music folder…', run: () => post('addFolder') },
  { label: 'Pin an artist to featured…', run: pinArtistPrompt },
  { label: 'Clear queue', run: clearQueue },
  { label: 'Close tab', k: 'Ctrl+W', run: () => active && closeTab(active) },
  { label: 'Edit panels', k: 'Ctrl+Shift+E', run: () => setEditing(!editing) },
  { label: 'Add widgets to a panel…', run: openDrawer },
  { label: 'Show / hide player panel', run: () => togglePanel('player') },
  { label: 'Show / hide status bar', run: () => togglePanel('status') },
  { label: 'Reset panel layout', run: resetPanels },
];
function openPalette(initial = '') {
  const inp = h('input', { value: initial, placeholder: 'search tracks, playlists, artists, stations — or type > for commands' });
  const list = h('div', { class: 'list' });
  let opts = [], sel = 0;
  const render = () => {
    const q = inp.value.trim();
    const groups = [];
    if (q.startsWith('>')) {
      const w = q.slice(1).trim().toLowerCase();
      groups.push(['commands', COMMANDS.filter(c => c.label.toLowerCase().includes(w)).map(c => ({ fi: '>', cls: 'pl', label: c.label, k: c.k, run: c.run }))]);
    } else {
      const w = q.toLowerCase();
      const has = s => (s || '').toLowerCase().includes(w);
      groups.push(['go to', [
        ...Object.entries(VIEWS).filter(([k, v]) => !w || has(v.label + v.ext)).map(([k, v]) => ({ fi: v.fi, cls: v.cls, label: v.label + v.ext, run: () => openView(k) })),
        ...S.playlists.filter(p => !w || has(p.name)).map(p => ({ fi: '♪', cls: 'pl', label: slug(p.name) + '.playlist', sub: `${p.tracks.length} tracks`, run: () => openPlaylist(p.id) })),
        ...S.featured.filter(a => !w || has(a)).map(a => ({ fi: '@', cls: 'ar', label: slug(a) + '.artist', run: () => openArtist(a) })),
      ].slice(0, w ? 12 : 9)]);
      if (w) {
        groups.push(['your files', LIB.tracks.filter(t => has(t.title) || has(t.artist) || has(t.album)).slice(0, 12)
          .map(t => ({ fi: '♫', cls: 'st', label: t.title, sub: t.artist, run: () => playOne(t), alt: () => openArtist(t.artist) }))]);
        groups.push(['saved stations', S.favStations.filter(s => has(s.title)).slice(0, 5).map(s => ({ fi: '))', cls: 'ar', label: s.title, sub: s.artist, run: () => playOne(s) }))]);
        groups.push(['everywhere', [
          { fi: '$', cls: 'st', label: `search "${q}" everywhere`, k: 'Enter', run: () => openView('search', { q }) },
          { fi: '@', cls: 'ar', label: `open artist "${q}"`, run: () => openArtist(q) },
        ]]);
      } else {
        groups.push(['commands', COMMANDS.slice(0, 6).map(c => ({ fi: '>', cls: 'pl', label: c.label, k: c.k, run: c.run }))]);
      }
    }
    opts = []; list.replaceChildren();
    for (const [g, items] of groups) {
      if (!items.length) continue;
      list.append(h('div', { class: 'grp' }, g));
      for (const it of items) {
        const idx = opts.length; opts.push(it);
        list.append(h('div', { class: 'opt', dataset: { i: idx }, onmousemove: () => { sel = idx; mark(); }, onclick: () => runOpt(idx) },
          h('span', { class: 'fi ' + it.cls }, it.fi), h('span', null, it.label), it.sub ? h('span', { class: 'sub' }, '— ' + it.sub) : '', it.k ? h('span', { class: 'k' }, it.k) : ''));
      }
    }
    // with a query, default to the "search everywhere" row unless a file match exists
    sel = 0; mark();
  };
  const mark = () => { $$('.opt', list).forEach(o => o.classList.toggle('on', +o.dataset.i === sel)); $('.opt.on', list)?.scrollIntoView({ block: 'nearest' }); };
  const runOpt = i => { const o = opts[i]; if (!o) return; closeOverlay(); o.run(); };
  inp.addEventListener('input', render);
  inp.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown') { sel = Math.min(opts.length - 1, sel + 1); mark(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { sel = Math.max(0, sel - 1); mark(); e.preventDefault(); }
    else if (e.key === 'Enter') runOpt(sel);
    else if (e.key === 'Escape') closeOverlay();
  });
  openOverlay(h('div', { class: 'palette' }, inp, list));
  render(); inp.focus();
  inp.setSelectionRange(inp.value.length, inp.value.length);
}
function clearQueue() {
  if (!P.cur) return;
  P.list = [P.cur]; P.base = [P.cur]; P.pos = 0; refreshQueueView(); renderStatus(); toast('Queue cleared');
}

// ───────────────────────── views ─────────────────────────
const FEATURE_TAGS = { laufey: ['jazz', 'vocal jazz', 'bossa nova'], beabadoobee: ['indie rock', 'indie pop', 'alternative'] };
const artInfoCache = new Map();
async function artistInfo(name) {
  const key = name.toLowerCase();
  if (artInfoCache.has(key)) return artInfoCache.get(key);
  const p = (async () => {
    const a = await itFindArtist(name);
    if (!a) return null;
    const [songs, albums] = await Promise.all([itArtistSongs(a.artistId), itArtistAlbums(a.artistId)]);
    const main = albums.find(x => x.trackCount >= 7 && !/christmas|holiday|snoopy|live at|live from|remix|instrumental|karaoke|sped up|slowed|acoustic|orchestral|symphony/i.test(x.collectionName)) || albums[0];
    return { artist: a, songs, albums, main, art: bigArt(main?.artworkUrl100 || songs[0]?.art), genre: a.primaryGenreName || songs[0]?.genre || '' };
  })();
  artInfoCache.set(key, p);
  p.catch(() => artInfoCache.delete(key));
  return p;
}

function renderWelcome(el) {
  const seq = renderSeq;
  el.append(
    h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Codec'),
    h('p', { class: 'lead' }, '// free · no ads · full songs only. Plays your own music files, free full albums & live concerts from the Internet Archive, and 50,000+ live radio stations.'),
  );
  const cb = h('div', { class: 'codeblock' });
  const line = (...parts) => h('div', null, ...parts);
  cb.append(
    line(h('span', { class: 'kw' }, 'const '), h('span', { class: 'fn' }, 'codec'), ' = {'),
    line('  library: ', h('span', { class: 'num' }, LIB.loading ? '…' : LIB.tracks.length), ',', h('span', { class: 'cmt' }, `   // ${LIB.folders.join(', ') || MUSIC_DIR}`)),
    line('  playlists: ', h('span', { class: 'num' }, S.playlists.length), ', stations: ', h('span', { class: 'num' }, S.favStations.length), ','),
    line('  sources: [', ['local', 'preview', 'cc', 'radio'].flatMap((s, i) => [i ? ', ' : '', h('span', { class: 'str' }, `"${s}"`)]), '],'),
    line('  ads: ', h('span', { class: 'kw' }, 'null'), ', price: ', h('span', { class: 'num' }, '0'), ','),
    line('};'),
  );
  el.append(cb, h('div', { class: 'row' },
    h('button', { class: 'btn pri', onclick: () => fromArtistsModal() }, ic('bolt', 'xs'), 'playlist from artists'),
    h('button', { class: 'btn', onclick: () => newPlaylist() }, ic('plus', 'xs'), 'new playlist'),
    h('button', { class: 'btn', onclick: () => openView('search') }, ic('search', 'xs'), 'search'),
    h('button', { class: 'btn', onclick: () => openView('radio') }, ic('radio', 'xs'), 'radio'),
  ));

  // featured artists
  el.append(h('div', { class: 'h2' }, '// featured artists'));
  const feat = h('div', { class: 'feature' });
  el.append(feat);
  for (const name of S.featured) {
    const art = h('div', { class: 'art' }, ic('user'));
    const info = h('div', { class: 'code' },
      h('div', null, h('span', { class: 'fn' }, 'artist'), '(', h('span', { class: 'str' }, `"${name}"`), ')'),
      h('div', { class: 'cmt' }, '  // loading…'));
    const fc = h('div', { class: 'fcard', onclick: () => openArtist(name) }, art, info);
    feat.append(fc);
    const localN = LIB.tracks.filter(t => artistMatch(t.artist, name)).length;
    artistInfo(name).then(ai => {
      if (!ai) { info.lastChild.textContent = '  // not found in preview catalog'; return; }
      art.replaceChildren(artEl(ai.art, 'user'));
      info.lastChild.remove();
      info.append(
        h('div', null, '  .genre = ', h('span', { class: 'str' }, `"${ai.genre}"`)),
        h('div', null, '  .songs = ', h('span', { class: 'num' }, ai.songs.length), ', .owned = ', h('span', { class: 'num' }, localN)),
        h('div', null, '  .albums = ', h('span', { class: 'num' }, ai.albums.length), h('span', { class: 'cmt' }, `  // ${ai.main?.collectionName || '—'}`)),
        h('div', { class: 'row', style: 'margin-top:6px' },
          h('button', { class: 'btn', onclick: e => { e.stopPropagation(); playArtist(name, ai, false); } }, ic('play', 'xs'), 'play'),
          h('button', { class: 'btn ghost', onclick: e => { e.stopPropagation(); playArtist(name, ai, true); } }, ic('shuffle', 'xs'), 'shuffle')),
      );
    }).catch(e => { info.lastChild.textContent = '  // offline: ' + e.message; });
  }

  // playlists
  el.append(h('div', { class: 'h2' }, '// your playlists'));
  const g = h('div', { class: 'grid' });
  for (const p of S.playlists) g.append(playlistCard(p));
  g.append(h('div', { class: 'card', onclick: () => fromArtistsModal() },
    h('div', { class: 'art', style: 'color:var(--warm)' }, ic('bolt')), h('div', { class: 'ct' }, 'from artists…'), h('div', { class: 'cs' }, 'every song, one click')));
  el.append(g);

  if (S.recent.length) {
    el.append(h('div', { class: 'h2' }, '// recently played'));
    el.append(trackTable(S.recent.slice(0, 10), { showAlbum: false }));
  }

  el.append(h('div', { class: 'h2' }, '// radio picks', h('span', { class: 'more', onclick: () => openView('radio') }, 'more →')));
  const rg = h('div', { class: 'grid' }, loading('tuning in'));
  el.append(rg);
  Promise.all([radioByTag('jazz', 6), radioByTag('indie', 6)]).then(([a, b]) => {
    if (!stillHere(seq)) return;
    rg.replaceChildren(...[...a, ...b].map(s => stationCard(s)));
  }).catch(e => rg.replaceChildren(failed('radio', e)));

  el.append(h('div', { class: 'h2' }, '// shortcuts'), h('div', { class: 'codeblock cmt' },
    [['Ctrl+P', 'command palette'], ['Ctrl+L', 'search everything'], ['Space', 'play / pause'], ['Ctrl+← / →', 'prev / next'],
      ['Ctrl+N', 'new playlist'], ['Ctrl+Shift+N', 'playlist from artists'], ['Ctrl+W', 'close tab'], ['M', 'mute'], ['right-click', 'track actions'], ['drag', 'tracks onto a playlist']]
      .map(([k, d]) => h('div', null, h('span', { class: 'kbd' }, k), '  ', d))));
}
function playlistCard(p) {
  const arts = [...new Set(p.tracks.map(t => t.art).filter(Boolean))].slice(0, 4);
  const art = arts.length >= 4 ? h('div', { class: 'mosaic' }, arts.map(a => h('img', { src: a, loading: 'lazy' }))) : artEl(arts[0], 'music');
  const c = h('div', { class: 'card', onclick: () => openPlaylist(p.id), oncontextmenu: e => playlistMenu(e, p) },
    h('div', { class: 'art' }, art),
    h('button', { class: 'play', onclick: e => { e.stopPropagation(); playList(p.tracks, 0, 'pl:' + p.id); } }, ic('play', 'sm')),
    h('div', { class: 'ct' }, p.name), h('div', { class: 'cs' }, `${p.tracks.length} tracks`));
  return c;
}
async function playArtist(name, ai, shuffle) {
  const local = LIB.tracks.filter(t => artistMatch(t.artist, name));
  const localTitles = new Set(local.map(t => norm(t.title)));
  const list = [...local, ...(ai?.songs || []).filter(t => !localTitles.has(norm(t.title)))];
  if (shuffle) setShuffle(true);
  playList(list, shuffle ? Math.floor(Math.random() * list.length) : 0);
}

function renderLibrary(el, extra = {}) {
  const shared = LIB.tracks.filter(t => t.shared).length;
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Library'),
    h('p', { class: 'lead' }, `// full-length music saved in Codec — plays offline. Anyone signed in on this PC can add music; nothing can be deleted from the app.`));
  const bar = h('div', { class: 'row', style: 'margin-top:12px' },
    h('button', { class: 'btn pri', onclick: () => post('importFiles') }, ic('plus', 'xs'), 'add music'),
    h('button', { class: 'btn', onclick: () => post('importFolder') }, ic('folder', 'xs'), 'add a folder of music'),
    h('button', { class: 'btn ghost', onclick: () => loadLibrary(true) }, ic('refresh', 'xs'), 'rescan'),
    h('span', { class: 'cmt' }, `${shared} in the shared library · ${LIB.tracks.length - shared} from linked folders`));
  el.append(bar);
  if (LIB.loading) return el.append(loading('scanning music folders'));
  if (!LIB.tracks.length) {
    el.append(h('div', { class: 'notice info' },
      h('div', null, h('b', null, 'No music yet.')),
      h('div', null, 'Click ', h('b', null, 'add music'), ' to copy songs you own (MP3 / FLAC / M4A / OGG / OPUS) into Codec. They\'re saved inside the app, play offline, and every account on this PC can listen.'),
      h('div', { class: 'cmt', style: 'margin-top:6px' }, '// Songs you\'ve bought (Bandcamp, iTunes, CDs) play here in full — that\'s the way to get complete Laufey / beabadoobee tracks.')));
    return;
  }
  const mode = extra.mode || 'songs';
  const tabs = h('div', { class: 'subtabs' }, ['songs', 'artists', 'albums'].map(m =>
    h('div', { class: m === mode ? 'on' : '', onclick: () => openView('library', { mode: m }) }, m)));
  el.append(tabs);
  if (mode === 'songs') {
    const filter = h('input', { placeholder: 'filter…' });
    const holder = h('div');
    const draw = () => {
      const w = filter.value.toLowerCase().trim();
      const list = !w ? LIB.tracks : LIB.tracks.filter(t => (t.title + ' ' + t.artist + ' ' + t.album).toLowerCase().includes(w));
      holder.replaceChildren(h('div', { class: 'row', style: 'margin:8px 0' },
        h('button', { class: 'btn pri', onclick: () => playList(list, 0, 'library') }, ic('play', 'xs'), 'play all'),
        h('button', { class: 'btn', onclick: () => { setShuffle(true); playList(list, Math.floor(Math.random() * list.length), 'library'); } }, ic('shuffle', 'xs'), 'shuffle'),
        loopBtn('library', () => list, 'library'),
        h('span', { class: 'cmt' }, `${list.length} tracks · ${fmtLong(list.reduce((a, t) => a + t.duration, 0))}`)),
        trackTable(list.slice(0, 2000), { showKind: false }),
        list.length > 2000 ? h('div', { class: 'empty' }, `// showing 2000 of ${list.length} — filter to narrow`) : '');
    };
    filter.addEventListener('input', draw);
    el.append(h('div', { class: 'searchbar', style: 'margin-top:10px' }, h('span', { class: 'pre' }, '/'), filter), holder);
    draw();
  } else if (mode === 'artists') {
    const g = h('div', { class: 'grid', style: 'margin-top:12px' });
    const m = new Map();
    for (const t of LIB.tracks) { const a = m.get(t.artist) || { n: 0, art: '' }; a.n++; a.art ||= t.art; m.set(t.artist, a); }
    [...m].sort((a, b) => a[0].localeCompare(b[0])).forEach(([a, v]) =>
      g.append(card({ art: v.art, title: a, sub: `${v.n} tracks`, fallback: 'user', onclick: () => openArtist(a), onplay: () => playList(LIB.tracks.filter(t => t.artist === a)) })));
    el.append(g);
  } else {
    const g = h('div', { class: 'grid', style: 'margin-top:12px' });
    const m = new Map();
    for (const t of LIB.tracks) { const k = t.artist + '\u0000' + t.album; const a = m.get(k) || { tracks: [], art: '' }; a.tracks.push(t); a.art ||= t.art; m.set(k, a); }
    [...m].sort((a, b) => a[0].localeCompare(b[0])).forEach(([k, v]) => {
      const [artist, album] = k.split('\u0000');
      g.append(card({ art: v.art, title: album || '(no album)', sub: artist, fallback: 'disc',
        onclick: () => openAlbum({ kind: 'local', id: k, title: album || artist, artist, art: v.art }),
        onplay: () => playList(v.tracks.sort((a, b) => a.track - b.track)) }));
    });
    el.append(g);
  }
}

function renderSearch(el, extra = {}) {
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Search'));
  const inp = h('input', { placeholder: 'artists, songs, stations, genres…', value: extra.q || '' });
  el.append(h('div', { class: 'searchbar', style: 'margin-top:10px' }, h('span', { class: 'pre' }, '$ grep'), inp));
  const out = h('div');
  el.append(out);
  let timer = 0, token = 0;
  const run = async () => {
    const q = inp.value.trim();
    const my = ++token;
    const t = TABS.find(x => x.key === 'search'); if (t) t.render = e2 => renderSearch(e2, { q });
    if (!q) {
      out.replaceChildren(h('div', { class: 'notice info' }, 'Searches your files, official previews (iTunes), free full-length releases + live concerts (Internet Archive) and live radio at once.'));
      return;
    }
    const secs = {};
    const mk = (key, title) => { const body = h('div', null, loading()); secs[key] = body; out.append(h('div', { class: 'h2' }, title), body); };
    out.replaceChildren();
    const w = q.toLowerCase();
    const loc = LIB.tracks.filter(t => (t.title + ' ' + t.artist + ' ' + t.album).toLowerCase().includes(w));
    if (loc.length) { out.append(h('div', { class: 'h2' }, `// your files (${loc.length})`), trackTable(loc.slice(0, 50), { showKind: false })); }
    mk('artists', '// artists'); mk('songs', S.fullOnly ? '// songs · catalog (plays in full when the file is in your library)' : '// songs · catalog'); mk('ia', '// free full albums · internet archive netlabels'); mk('live', '// live concerts · internet archive'); mk('radio', '// live radio');
    const fill = (key, p, render) => p.then(r => { if (my !== token) return; secs[key].replaceChildren(r.length ? render(r) : h('div', { class: 'empty' }, '// no results')); })
      .catch(e => { if (my === token) secs[key].replaceChildren(failed('search', e)); });
    fill('artists', itSearchArtists(q, 8), rs => h('div', { class: 'grid' }, rs.map(a => {
      const c = card({ art: '', title: a.artistName, sub: a.primaryGenreName || 'artist', fallback: 'user', onclick: () => openArtist(a.artistName) });
      artistInfo(a.artistName).then(ai => ai?.art && c.querySelector('.art').replaceChildren(artEl(ai.art, 'user'))).catch(() => { });
      return c;
    })));
    fill('songs', itSearchSongs(q, 30), rs => trackTable(rs));
    const iaGrid = rs => h('div', { class: 'grid' }, rs.map(a => card({ art: a.art, title: a.title, sub: a.creator, fallback: 'disc', onclick: () => openAlbum({ kind: 'ia', id: a.id, title: a.title, artist: a.creator, art: a.art }) })));
    fill('ia', iaSearch(q, 12), iaGrid);
    fill('live', iaSearch(q, 8, 'etree'), iaGrid);
    fill('radio', Promise.all([radioByName(q, 12), radioByTag(q.toLowerCase(), 12)]).then(([a, b]) => { const seen = new Set(); return [...a, ...b].filter(s => !seen.has(s.id) && seen.add(s.id)); }),
      rs => h('div', { class: 'grid' }, rs.slice(0, 18).map(s => stationCard(s))));
  };
  inp.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(run, 380); });
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') { clearTimeout(timer); run(); } });
  run();
  setTimeout(() => inp.focus(), 0);
}

const RADIO_TAGS = ['top', 'pop', 'indie', 'jazz', 'lofi', 'chill', 'rock', 'hip hop', 'electronic', 'classical', 'r&b', 'kpop', 'country', 'metal', 'ambient', 'soul', 'latin', 'anime'];
function renderRadio(el, extra = {}) {
  const seq = renderSeq;
  const tag = extra.tag || 'top';
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Radio'),
    h('p', { class: 'lead' }, '// 50,000+ free live stations via radio-browser.info. ★ to save. Many play current hits — you just can\'t pick the song.'));
  const inp = h('input', { placeholder: 'station name…', value: extra.q || '' });
  el.append(h('div', { class: 'searchbar', style: 'margin-top:12px' }, h('span', { class: 'pre' }, '))'), inp));
  el.append(h('div', { class: 'chips' }, RADIO_TAGS.map(t => h('span', { class: 'chip' + (t === tag && !extra.q ? ' on' : ''), onclick: () => openView('radio', { tag: t }) }, t))));
  if (S.favStations.length && !extra.q) {
    el.append(h('div', { class: 'h2' }, '// saved'), h('div', { class: 'grid' }, S.favStations.map(s => stationCard(s))));
  }
  const g = h('div', { class: 'grid' }, loading('tuning in'));
  el.append(h('div', { class: 'h2' }, extra.q ? `// "${extra.q}"` : `// ${tag}`), g);
  const p = extra.q ? radioByName(extra.q, 60) : tag === 'top' ? radioTop(60) : radioByTag(tag, 60);
  p.then(list => { if (stillHere(seq)) g.replaceChildren(...(list.length ? list.map(s => stationCard(s)) : [h('div', { class: 'empty' }, '// no stations')])); })
    .catch(e => stillHere(seq) && g.replaceChildren(failed('radio directory', e)));
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') openView('radio', { q: inp.value.trim() || undefined, tag }); });
}

const IA_TAGS = { netlabels: ['ambient', 'electronic', 'jazz', 'indie', 'lofi', 'chiptune', 'folk', 'techno', 'downtempo', 'experimental', 'hip hop', 'rock'],
  etree: ['Grateful Dead', 'Phish', 'jazz', 'bluegrass', 'jam', 'folk', 'rock', 'funk', 'indie', 'acoustic'] };
function renderFree(el, extra = {}) {
  const seq = renderSeq;
  const mode = extra.mode || 'netlabels';
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Free music'),
    h('p', { class: 'lead' }, mode === 'netlabels'
      ? '// full-length albums from netlabels, released under Creative Commons — free and legal to stream. Mostly independent artists.'
      : '// live concert recordings from bands that allow free taping and sharing (Grateful Dead, Phish, thousands more).'));
  el.append(h('div', { class: 'subtabs' },
    h('div', { class: mode === 'netlabels' ? 'on' : '', onclick: () => openView('free', { mode: 'netlabels' }) }, 'netlabel albums'),
    h('div', { class: mode === 'etree' ? 'on' : '', onclick: () => openView('free', { mode: 'etree' }) }, 'live concerts')));
  const tags = IA_TAGS[mode];
  const tag = extra.tag || tags[0];
  const inp = h('input', { placeholder: mode === 'netlabels' ? 'search netlabel releases…' : 'search bands / venues…', value: extra.q || '' });
  el.append(h('div', { class: 'searchbar', style: 'margin-top:12px' }, h('span', { class: 'pre' }, 'cc'), inp));
  el.append(h('div', { class: 'chips' }, tags.map(t => h('span', { class: 'chip' + (t === tag && !extra.q ? ' on' : ''), onclick: () => openView('free', { mode, tag: t }) }, t))));
  inp.addEventListener('keydown', e => { if (e.key === 'Enter') openView('free', { mode, q: inp.value.trim() || undefined, tag }); });
  const out = h('div', null, loading());
  el.append(out);
  const q = extra.q || tag;
  iaSearch(mode === 'etree' && /^[A-Z]/.test(q) ? `creator:("${q}")` : q, 48, mode).then(list => {
    if (!stillHere(seq)) return;
    out.replaceChildren(list.length ? h('div', { class: 'grid' }, list.map(a => card({
      art: a.art, title: a.title, sub: `${a.creator}${a.year ? ' · ' + a.year : ''}`, fallback: 'disc',
      onclick: () => openAlbum({ kind: 'ia', id: a.id, title: a.title, artist: a.creator, art: a.art }),
      onplay: () => iaAlbum(a.id).then(d => playList(d.tracks)).catch(e => toast(e.message, true)),
    }))) : h('div', { class: 'empty' }, '// no results'));
  }).catch(e => stillHere(seq) && out.replaceChildren(failed('Internet Archive', e)));
}

function renderArtist(el, name) {
  const seq = renderSeq;
  const local = LIB.tracks.filter(t => artistMatch(t.artist, name))
    .sort((a, b) => a.album.localeCompare(b.album) || a.track - b.track);
  const pinned = S.featured.some(a => a.toLowerCase() === name.toLowerCase());
  const art = h('div', { class: 'art round' }, artEl(local.find(t => t.art)?.art, 'user'));
  const sub = h('div', { class: 'sub' }, `${local.length} local tracks · loading catalog…`);
  const actions = h('div', { class: 'row' });
  el.append(h('div', { class: 'hero' }, art, h('div', { class: 'meta' },
    h('div', { class: 'decl' }, h('span', { class: 'kw' }, 'export const '), h('span', { class: 'fn' }, 'artist'), ' ='),
    h('div', { class: 'title' }, h('span', { class: 'str' }, `"${name}"`)), sub, actions)));
  const btns = ai => actions.replaceChildren(
    h('button', { class: 'btn pri', onclick: () => playArtist(name, ai, false) }, ic('play', 'xs'), 'play all'),
    h('button', { class: 'btn', onclick: () => playArtist(name, ai, true) }, ic('shuffle', 'xs'), 'shuffle'),
    h('button', { class: 'btn', onclick: () => saveArtistPlaylist(name) }, ic('listplus', 'xs'), 'save as playlist'),
    h('button', { class: 'btn ghost', onclick: () => toggleFeatured(name) }, ic('star', 'xs'), pinned ? 'unpin' : 'pin to featured'));
  btns(null);

  if (local.length) el.append(h('div', { class: 'h2' }, `// in your library · full length (${local.length})`), trackTable(local, { showKind: false }));

  const prevBox = h('div', null, loading('loading catalog'));
  const prevTitle = h('div', { class: 'h2' }, '// discography songs');
  el.append(prevTitle, prevBox);
  const albBox = h('div');
  const radioBox = h('div');
  el.append(albBox, radioBox);

  artistInfo(name).then(ai => {
    if (!stillHere(seq)) return;
    if (!ai) { prevBox.replaceChildren(h('div', { class: 'empty' }, '// not in the preview catalog')); sub.textContent = `${local.length} local tracks`; return; }
    if (!local.some(t => t.art) && ai.art) art.replaceChildren(artEl(ai.art, 'user'));
    sub.textContent = `${ai.genre} · ${ai.albums.length} releases · ${ai.songs.length} songs · ${local.length} in your library (full length)`;
    btns(ai);
    const localTitles = new Set(local.map(t => norm(t.title)));
    const songs = ai.songs.filter(t => !localTitles.has(norm(t.title)));
    prevBox.replaceChildren(
      S.fullOnly ? h('div', { class: 'notice' }, `Full songs by ${name} can't be streamed free & ad-free anywhere legally, so Codec plays the copies you own. Buy/download songs (Bandcamp, iTunes, CDs…) into `, h('span', { class: 'str' }, LIB.folders[0] || MUSIC_DIR), ` — they light up here and in your playlists automatically.`) : '',
      trackTable(songs));
    if (ai.albums.length) {
      albBox.append(h('div', { class: 'h2' }, `// discography (${ai.albums.length})`), h('div', { class: 'grid' }, ai.albums.map(a => card({
        art: bigArt(a.artworkUrl100), title: a.collectionName, sub: `${(a.releaseDate || '').slice(0, 4)} · ${a.trackCount} tracks`, fallback: 'disc',
        onclick: () => openAlbum({ kind: 'it', id: a.collectionId, title: a.collectionName, artist: a.artistName, art: bigArt(a.artworkUrl100) }),
        onplay: () => itAlbumTracks(a.collectionId).then(t => playList(t)),
      }))));
    }
    const tags = FEATURE_TAGS[name.toLowerCase()] || [ai.genre.toLowerCase()].filter(Boolean);
    if (tags.length) {
      const rg = h('div', { class: 'grid' }, loading('finding stations'));
      radioBox.append(h('div', { class: 'h2' }, `// radio that fits · ${tags.join(', ')}`), rg);
      Promise.all(tags.map(t => radioByTag(t, 8).catch(() => []))).then(rs => {
        const seen = new Set();
        const list = rs.flat().filter(s => !seen.has(s.id) && seen.add(s.id)).slice(0, 12);
        rg.replaceChildren(...(list.length ? list.map(s => stationCard(s)) : [h('div', { class: 'empty' }, '// none found')]));
      });
    }
  }).catch(e => stillHere(seq) && prevBox.replaceChildren(failed('catalog', e)));
}
async function saveArtistPlaylist(name) {
  const tracks = await collectArtists([name], { local: true, preview: true, cc: false }, () => { });
  if (!tracks.length) return toast('Nothing found', true);
  const p = { id: uid(), name, tracks, created: Date.now() };
  S.playlists.push(p); save(); renderSidebar(); renderStatus(); openPlaylist(p.id);
  toast(`Created ${name} — ${tracks.length} tracks`);
}

function renderAlbum(el, spec) {
  const seq = renderSeq;
  const sub = h('div', { class: 'sub' }, spec.artist || '');
  const actions = h('div', { class: 'row' });
  el.append(h('div', { class: 'hero' }, h('div', { class: 'art' }, artEl(spec.art, 'disc')), h('div', { class: 'meta' },
    h('div', { class: 'decl' }, h('span', { class: 'kw' }, 'import '), h('span', { class: 'cmt' }, '* as '), h('span', { class: 'fn' }, 'album'), h('span', { class: 'kw' }, ' from')),
    h('div', { class: 'title' }, h('span', { class: 'str' }, `"${spec.title}"`)), sub, actions)));
  const box = h('div', null, loading());
  el.append(box);
  const show = (tracks, meta = '', notice) => {
    if (!stillHere(seq)) return;
    sub.textContent = [spec.artist, meta, `${tracks.length} tracks`, fmtLong(tracks.reduce((a, t) => a + (t.duration || 0), 0))].filter(Boolean).join(' · ');
    actions.replaceChildren(
      h('button', { class: 'btn pri', onclick: () => playList(tracks) }, ic('play', 'xs'), 'play'),
      h('button', { class: 'btn', onclick: e => addToPlaylistMenu(e, tracks) }, ic('listplus', 'xs'), 'add to playlist'),
      h('button', { class: 'btn ghost', onclick: () => enqueue(tracks) }, ic('queue', 'xs'), 'queue'));
    box.replaceChildren(notice || '', trackTable(tracks, { showAlbum: false }));
  };
  if (spec.kind === 'local') {
    const [artist, album] = spec.id.split('\u0000');
    show(LIB.tracks.filter(t => t.artist === artist && t.album === album).sort((a, b) => a.track - b.track || a.title.localeCompare(b.title)));
  } else if (spec.kind === 'it') {
    itAlbumTracks(spec.id).then(t => show(t, t[0]?.year, S.fullOnly ? h('div', { class: 'notice' }, 'Songs you own play in full; the rest are greyed out until you add them to your library.') : ''))
      .catch(e => box.replaceChildren(failed('album', e)));
  } else if (spec.kind === 'ia') {
    iaAlbum(spec.id).then(d => d.restricted ? box.replaceChildren(h('div', { class: 'notice' }, 'This recording is stream-only on archive.org — ', h('a', { class: 'str', style: 'cursor:pointer', onclick: () => post('openExternal', { url: `https://archive.org/details/${spec.id}` }) }, 'open it there'), '.')) : show(d.tracks, d.year, h('div', { class: 'notice info' }, 'Netlabel release on the Internet Archive · ',
      d.license ? h('a', { class: 'str', style: 'cursor:pointer', onclick: () => post('openExternal', { url: d.license }) }, 'license') : 'Creative Commons',
      ' · ', h('a', { class: 'str', style: 'cursor:pointer', onclick: () => post('openExternal', { url: `https://archive.org/details/${spec.id}` }) }, 'source page'))))
      .catch(e => box.replaceChildren(failed('album', e)));
  }
}

function renderPlaylist(el, id) {
  const p = getPlaylist(id);
  if (!p) return el.append(h('div', { class: 'empty' }, '// playlist deleted'));
  const arts = [...new Set(p.tracks.map(t => t.art).filter(Boolean))].slice(0, 4);
  const art = arts.length >= 4 ? h('div', { class: 'mosaic' }, arts.map(a => h('img', { src: a }))) : artEl(arts[0], 'music');
  const total = p.tracks.reduce((a, t) => a + (t.duration || 0), 0);
  const kinds = ['local', 'preview', 'cc', 'radio'].map(k => [k, p.tracks.filter(t => t.kind === k).length]).filter(([, n]) => n);
  el.append(h('div', { class: 'hero' }, h('div', { class: 'art' }, art), h('div', { class: 'meta' },
    h('div', { class: 'decl' }, h('span', { class: 'kw' }, 'let '), h('span', { class: 'fn' }, 'playlist'), ': ', h('span', { class: 'ty' }, 'Track[]'), ' ='),
    h('div', { class: 'title' }, p.name),
    h('div', { class: 'sub' }, `${p.tracks.length} tracks · ${fmtLong(total)}`, kinds.length ? ' · ' : '', kinds.map(([k, n]) => h('span', { class: 'badge ' + k, style: 'margin-right:6px' }, `${n} ${k}`))),
    h('div', { class: 'row' },
      h('button', { class: 'btn pri', onclick: () => playList(p.tracks, 0, 'pl:' + p.id) }, ic('play', 'xs'), 'play'),
      h('button', { class: 'btn', onclick: () => { setShuffle(true); playList(p.tracks, Math.floor(Math.random() * p.tracks.length), 'pl:' + p.id); } }, ic('shuffle', 'xs'), 'shuffle'),
      loopBtn('pl:' + p.id, () => getPlaylist(p.id)?.tracks || [], 'playlist'),
      h('button', { class: 'btn', onclick: () => fromArtistsModal(p.id) }, ic('bolt', 'xs'), 'add artists'),
      h('button', { class: 'btn ghost', onclick: () => renamePlaylist(p.id) }, ic('edit', 'xs'), 'rename'),
      h('button', { class: 'btn ghost', onclick: () => exportPlaylist(p) }, ic('download', 'xs'), 'export'),
      h('button', { class: 'btn ghost danger', onclick: () => deletePlaylist(p.id) }, ic('trash', 'xs'), 'delete')))));
  if (!p.tracks.length) {
    el.append(h('div', { class: 'notice info' }, 'Empty playlist. Right-click any track → add to playlist, drag tracks onto it in the sidebar, or use ', h('b', null, 'add artists'), ' to pull in everything by the artists you name.'));
    return;
  }
  el.append(h('div', { class: 'cmt', style: 'margin-bottom:6px;font-size:12px' }, '// drag rows to reorder'),
    trackTable(p.tracks, { playlistId: id, onRemove: i => removeFromPlaylist(id, i) }));
}

function renderQueue(el) {
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'Queue'));
  if (!P.cur) return el.append(h('div', { class: 'empty' }, '// nothing queued — play something'));
  el.append(h('div', { class: 'h2' }, '// now playing'), trackTable([P.cur], { numbered: false }));
  const up = P.list.slice(P.pos + 1);
  el.append(h('div', { class: 'h2' }, `// up next (${up.length})`, up.length ? h('span', { class: 'more', onclick: clearQueue }, 'clear') : ''));
  if (up.length) {
    const t = trackTable(up, { onRemove: i => { P.list.splice(P.pos + 1 + i, 1); renderView(); renderStatus(); } });
    $$('tr.tr', t).forEach((row, i) => row.addEventListener('dblclick', e => { e.stopImmediatePropagation(); P.pos = P.pos + 1 + i; startCurrent(); }, true));
    el.append(t);
  } else el.append(h('div', { class: 'empty' }, S.repeat === 'all' ? '// repeat is on — the queue will start over' : '// end of queue'));
  if (P.pos > 0) el.append(h('div', { class: 'h2' }, `// history (${P.pos})`), trackTable(P.list.slice(0, P.pos).reverse(), { numbered: false }));
}

function renderSettings(el) {
  el.append(h('div', { class: 'h1' }, h('span', { class: 'hash' }, '#'), 'settings.json'));
  el.append(h('div', { class: 'h2' }, '// "library.shared"'));
  if (LIB.folders[0]) el.append(h('div', { class: 'folder' }, ic('library', 'sm'), h('span', { class: 'p' }, `"${LIB.folders[0]}"`),
    h('span', { class: 'cmt', style: 'font-size:11px' }, 'add-only · read-only files'),
    h('button', { class: 'iconbtn', title: 'Open', onclick: () => post('openFolder', { path: LIB.folders[0] }) }, ic('ext', 'xs'))));
  el.append(h('div', { class: 'h2' }, '// "music.linkedFolders"'));
  for (const f of LIB.folders.slice(1)) el.append(h('div', { class: 'folder' }, ic('folder', 'sm'), h('span', { class: 'p' }, `"${f}"`),
    h('button', { class: 'iconbtn', title: 'Open', onclick: () => post('openFolder', { path: f }) }, ic('ext', 'xs')),
    h('button', { class: 'iconbtn', title: 'Remove', onclick: () => post('removeFolder', { path: f }) }, ic('x', 'xs'))));
  el.append(h('div', { class: 'row', style: 'margin-top:8px' },
    h('button', { class: 'btn', onclick: () => post('addFolder') }, ic('plus', 'xs'), 'add folder'),
    h('button', { class: 'btn', onclick: () => loadLibrary(true) }, ic('refresh', 'xs'), 'rescan')));
  if (foldersDirty) el.append(h('div', { class: 'notice' }, 'Folders changed — restart Codec so it can read the new folder. ',
    h('button', { class: 'btn pri', style: 'margin-left:8px', onclick: () => post('restart') }, 'restart now')));

  const fo = h('input', { type: 'checkbox', checked: S.fullOnly, onchange: e => { S.fullOnly = e.target.checked; save(); renderView(); } });
  el.append(h('div', { class: 'h2' }, '// "playback"'), h('label', { class: 'check' }, fo, h('span', null, h('span', { class: 'str' }, '"fullSongsOnly"'), ': ', h('span', { class: 'kw' }, String(S.fullOnly)), h('span', { class: 'cmt' }, '  // never play 30s previews — catalog songs play your own copy'))));
  // home sharing
  const shareBox = h('div', null, loading());
  el.append(h('div', { class: 'h2' }, '// "homeSharing"'), shareBox);
  getJSON('codec://app/share').then(st => {
    const on = h('input', { type: 'checkbox', checked: !!st.enabled, onchange: e => { e.target.disabled = true; post('shareSet', { enabled: e.target.checked }); } });
    shareBox.replaceChildren(
      h('label', { class: 'check' }, on, h('span', null, h('span', { class: 'str' }, '"enabled"'), ': ', h('span', { class: 'kw' }, String(!!st.enabled)),
        h('span', { class: 'cmt' }, '  // let phones & other PCs at home listen and add music'))),
      st.enabled ? h('div', { style: 'display:flex;gap:22px;margin-top:12px;flex-wrap:wrap;align-items:flex-start' },
        st.qr ? h('div', { style: 'background:#fff;padding:8px;border-radius:8px;width:196px;height:196px', title: 'Scan with your iPhone camera' }, (() => { const d = h('div'); d.innerHTML = st.qr; const svg = d.firstElementChild; if (svg) { svg.setAttribute('width', '180'); svg.setAttribute('height', '180'); } return svg || d; })()) : '',
        h('div', { class: 'codeblock', style: 'margin:0;flex:1;min-width:300px;user-select:text' },
          h('div', null, h('span', { class: 'cmt' }, '// iPhone app — Tailscale link (works anywhere, offline downloads):')),
          st.tailscale
            ? h('div', { style: 'font-size:15px' }, '  ', h('span', { class: 'str', style: 'font-weight:700' }, st.tailscale),
                h('button', { class: 'iconbtn', title: 'Copy', style: 'display:inline-grid;vertical-align:middle;margin-left:6px', onclick: () => { navigator.clipboard?.writeText(st.tailscale); toast('Copied'); } }, ic('files', 'xs')))
            : h('div', null, '  ', h('span', { class: 'cmt' }, `not set up — run: ${WIN ? '' : 'sudo '}tailscale serve --bg 7790`)),
          st.tailscale ? h('div', { class: 'cmt', style: 'font-size:12px' }, `  // app: ${st.appUrl} · devices on your tailnet: ${st.peers?.length ? st.peers.join(', ') : 'none yet — sign the phone into the same Tailscale account'}`) : '',
          h('div', { style: 'margin-top:8px' }, h('span', { class: 'cmt' }, '// home Wi-Fi only (browser, e.g. Dad\'s PC):')),
          ...st.urls.map(u => h('div', null, '  ', h('span', { class: 'ty' }, u))),
          h('div', { style: 'margin-top:8px' }, h('span', { class: 'cmt' }, '// household PIN: '), h('span', { class: 'num', style: 'font-size:18px;letter-spacing:.15em' }, st.pin)),
          h('div', { class: 'cmt' }, `// status: ${st.running ? '● running' : '○ not running'}${st.devices?.length ? ' · signed-in devices: ' + [...new Set(st.devices)].join(', ') : ''}`),
          h('div', { class: 'row', style: 'margin-top:10px' },
            h('button', { class: 'btn', onclick: () => post('shareNewPin') }, ic('refresh', 'xs'), 'new PIN (signs everyone out)')),
          h('div', { class: 'cmt', style: 'margin-top:8px;font-size:12px' }, '// works while Codec is open on this PC · home network only · nobody can delete songs'))) : '',
    );
  }).catch(e => shareBox.replaceChildren(failed('home sharing', e)));
  el.append(h('div', { class: 'h2' }, '// "panels"'), h('div', { class: 'row' },
    h('button', { class: 'btn pri', onclick: () => setEditing(true) }, ic('edit', 'xs'), 'edit panels'),
    h('button', { class: 'btn', onclick: openDrawer }, ic('plus', 'xs'), 'add widgets'),
    h('button', { class: 'btn ghost', onclick: resetPanels }, ic('refresh', 'xs'), 'reset'),
    h('span', { class: 'cmt' }, '  // or right-click a bar · Ctrl+Shift+E')));
  el.append(h('div', { class: 'h2' }, '// "theme"'), h('div', { class: 'codeblock' },
    h('div', null, h('span', { class: 'str' }, '"name"'), ': ', h('span', { class: 'str' }, `"SYNTAX · ${themeName}"`), ','),
    h('div', null, h('span', { class: 'str' }, '"source"'), ': ', h('span', { class: 'str' }, `"${WIN ? ENV.data + '\\palette.css' : '~/.config/heat/palette.css'}"`), h('span', { class: 'cmt' }, WIN ? '  // optional: your own colors' : '  // follows heat-mode day/night automatically'))));

  el.append(h('div', { class: 'h2' }, '// "sources"'), h('div', { class: 'codeblock' },
    ...[
      ['local', 'your own files — full length, offline'],
      ['preview', 'iTunes Search API — song catalog for playlists (30s clips only if fullSongsOnly is off)'],
      ['cc', 'Internet Archive — netlabel albums (Creative Commons) + live concerts from taper-friendly bands'],
      ['radio', 'radio-browser.info — community directory of 50,000+ free live stations'],
    ].map(([k, d]) => h('div', null, h('span', { class: 'badge ' + k }, k), '  ', h('span', { class: 'cmt' }, d)))));

  if (WIN) el.append(h('div', { class: 'h2' }, '// "data"'), h('div', { class: 'codeblock cmt' },
    h('div', null, `account "${USER}" → ${ENV.data}\\accounts\\${(USER || '').toLowerCase()}\\playlists.json`),
    h('div', null, `shared library → ${ENV.data}\\library\\ (add-only)`),
    h('div', null, `linked folders → ${ENV.data}\\folders.txt`)));
  else el.append(h('div', { class: 'h2' }, '// "data"'), h('div', { class: 'codeblock cmt' },
    h('div', null, `account "${USER}" → ~/.local/share/codec/accounts/${(USER || '').toLowerCase()}/playlists.json`),
    h('div', null, 'shared library → ~/.local/share/codec/library/ (add-only)'),
    h('div', null, 'linked folders → ~/.config/codec/folders.txt')));

  el.append(h('div', { class: 'h2' }, '// "account"'), h('div', { class: 'row' },
    h('span', null, 'signed in as ', h('span', { class: 'str' }, `"${USER}"`)),
    h('button', { class: 'btn', onclick: signOut }, ic('user', 'xs'), 'sign out')));
  el.append(h('div', { class: 'h2' }, '// "about"'), h('div', { class: 'codeblock cmt' },
    h('div', null, `Codec 1.1 — no ads, no account, no tracking. Native ${WIN ? 'WebView2' : 'WebKitGTK'} + Rust.`),
    h('div', null, WIN ? 'Media keys work, and songs show in the Windows media controls.' : 'Media keys work via MPRIS (playerctl).')));
}

// ───────────────────────── data loading ─────────────────────────
let foldersDirty = false;
let importToast = null;
window.codecImporting = n => {
  importToast?.remove();
  importToast = h('div', { class: 'toast' }, h('span', { class: 'spin' }), `adding music to the library…`);
  $('#toasts').append(importToast);
};
window.codecImported = r => {
  importToast?.remove(); importToast = null;
  const parts = [`${r.added} added`];
  if (r.skipped) parts.push(`${r.skipped} already in library`);
  if (r.failed) parts.push(`${r.failed} failed`);
  toast('Library: ' + parts.join(' · '), r.failed > 0 && !r.added);
  loadLibrary(true);
};
window.codecShareChanged = r => {
  if (!r.ok) toast('Home sharing: ' + (r.error || 'failed'), true);
  if (active === 'settings') renderView();
};
// pick up songs added from other devices
let libVersion = null;
setInterval(async () => {
  try {
    const v = await (await fetch('codec://app/libversion')).text();
    if (libVersion !== null && v !== libVersion) { libVersion = v; await loadLibrary(true); }
  } catch (_) { }
}, 8000);
// playlist edits made on the phone app (home sharing) for this account.
// Same rules as apply_ops() in src/share.rs; every op is safe to apply twice.
function applyPhoneOps(ops) {
  const touched = new Set();
  for (const o of ops) {
    const p = getPlaylist(o.id);
    if (o.op === 'create') { if (!p) S.playlists.push({ id: o.id, name: o.name, tracks: [], created: o.created || Date.now() }); }
    else if (!p) continue;
    else if (o.op === 'rename') { p.name = o.name; const t = TABS.find(x => x.key === 'pl:' + o.id); if (t) t.label = slug(p.name); }
    else if (o.op === 'delete') { S.playlists = S.playlists.filter(x => x !== p); closeTab('pl:' + o.id); }
    else if (o.op === 'add') { const have = new Set(p.tracks.map(t => t.id)); p.tracks.push(...(o.tracks || []).filter(t => !have.has(t.id))); }
    else if (o.op === 'remove') { const i = p.tracks.findIndex(t => t.id === o.track); if (i >= 0) p.tracks.splice(i, 1); }
    touched.add(o.id);
  }
  clearTimeout(saveTimer); post('save', { data: JSON.stringify(S, null, 1) });
  renderSidebar(); renderStatus(); renderTabs();
  for (const id of touched) rerenderIf('pl:' + id);
  if (active === 'home') renderView();
  toast('Playlists updated from your phone');
}
setInterval(async () => {
  if (!USER) return;
  try { const ops = await (await fetch('codec://app/phoneops')).json(); if (ops.length) applyPhoneOps(ops); } catch (_) { }
}, 2500);
// A phone asked to reset an account password: only someone at this PC can allow it.
// Works on the sign-in screen too, since that is where a forgotten password hurts.
let pwAsk = null;
window.codecPwReset = r => {
  if (!r.ok) return toast('Password: ' + (r.error || 'failed'), true);
  if (r.created && !USER) location.reload(); // the sign-in screen now has an account to offer
};
setInterval(async () => {
  let r = null;
  try { r = await getJSON('codec://app/pwreset'); } catch (_) { return; }
  if (pwAsk && pwAsk.id !== r?.id) { pwAsk.el.remove(); pwAsk = null; }
  if (!r || pwAsk) return;
  const answer = ok => { post('pwReset', { id: r.id, ok }); pwAsk?.el.remove(); if (ok) toast(r.create ? `Account "${r.name}" created` : `Password changed for "${r.name}"`); };
  const el = h('div', { id: 'pwreset', style: 'position:fixed;inset:0;z-index:9999;background:rgba(0,0,0,.6);display:grid;place-items:center' },
    h('div', { style: 'width:min(420px,92vw);background:var(--panel);border:1px solid var(--line2);border-radius:12px;padding:20px;display:flex;flex-direction:column;gap:12px' },
      h('div', { style: 'font-size:17px;font-weight:800' }, r.create ? 'Add this account?' : 'Reset password?'),
      h('div', null, r.create ? 'A phone wants to move here and create the account ' : 'A phone wants to set a new password for the account ', h('span', { class: 'str' }, `"${r.name}"`), '.'),
      h('div', { class: 'cmt', style: 'font-size:12px' }, `// from ${r.from} · only allow this if you just asked for it`),
      h('div', { class: 'row' },
        h('button', { class: 'btn', onclick: () => answer(false) }, 'deny'),
        h('button', { class: 'btn pri', onclick: () => answer(true) }, 'allow'))));
  pwAsk = { id: r.id, el };
  document.body.append(el);
}, 2500);
window.codecFoldersChanged = () => { foldersDirty = !WIN; loadLibrary(true); if (active === 'settings') renderView(); toast(WIN ? 'Folders updated' : 'Folders updated — restart to play files from new folders'); };

async function loadLibrary(refresh = false) {
  LIB.loading = true; renderStatus();
  if (refresh) rerenderIf('library');
  try {
    const d = await getJSON('codec://app/library' + (refresh ? '?refresh=1' : ''), { timeout: 600000 });
    LIB = { tracks: d.tracks || [], folders: d.folders || [], loading: false };
    indexLibrary();
    if (WIN) relinkMoved();
    try { libVersion = await (await fetch('codec://app/libversion')).text(); } catch (_) { }
  } catch (e) {
    LIB = { tracks: [], folders: LIB.folders, loading: false };
    toast('Library scan failed: ' + e.message, true);
  }
  renderStatus(); renderSidebar();
  if (refresh) toast(`Library: ${LIB.tracks.length} tracks`);
  if (active === 'library' || active === 'welcome' || active?.startsWith('artist:') || active?.startsWith('album:local')) renderView();
}
async function loadState() {
  try {
    const d = await getJSON('codec://app/state');
    for (const k of Object.keys(S)) if (d[k] !== undefined) S[k] = d[k];
  } catch (e) { /* first run */ }
}
async function reloadTheme() {
  const link = $('#theme-css');
  link.href = 'codec://app/theme.css?t=' + Date.now();
  await sleep(150);
  themeName = getComputedStyle(document.documentElement).getPropertyValue('--theme-name').replace(/"/g, '').trim() || 'MIDNIGHT';
  renderStatus();
}

// ───────────────────────── keyboard ─────────────────────────
document.addEventListener('keydown', e => {
  const typing = e.target.matches('input, textarea');
  const ctrl = e.ctrlKey || e.metaKey;
  if ($('#overlay.lock')) return;
  if (e.key === 'Escape') { hideMenu(); if ($('#overlay.on')) closeOverlay(); else if ($('#drawer.on')) closeDrawer(); else if (editing) setEditing(false); return; }
  if (ctrl && (e.key === 'p' || e.key === 'k')) { e.preventDefault(); openPalette(); return; }
  if (ctrl && e.shiftKey && (e.key === 'P')) { e.preventDefault(); openPalette('>'); return; }
  if ($('#overlay.on')) return;
  if (ctrl && e.shiftKey && (e.key === 'N' || e.key === 'n')) { e.preventDefault(); fromArtistsModal(); return; }
  if (ctrl && e.key === 'n') { e.preventDefault(); newPlaylist(); return; }
  if (ctrl && e.key === 'l') { e.preventDefault(); openView('search'); return; }
  if (ctrl && e.key === 'w') { e.preventDefault(); active && closeTab(active); return; }
  if (ctrl && e.key === ',') { e.preventDefault(); openView('settings'); return; }
  if (ctrl && e.shiftKey && (e.key === 'E' || e.key === 'e')) { e.preventDefault(); setEditing(!editing); return; }
  if (ctrl && e.key === 'ArrowRight') { e.preventDefault(); next(); return; }
  if (ctrl && e.key === 'ArrowLeft') { e.preventDefault(); prev(); return; }
  if (ctrl && e.key === 's') { e.preventDefault(); setShuffle(!S.shuffle); return; }
  if (ctrl && e.key === 'r') { e.preventDefault(); cycleRepeat(); return; }
  if (ctrl && e.key === 'Tab') {
    e.preventDefault();
    const i = TABS.findIndex(t => t.key === active);
    const t = TABS[(i + (e.shiftKey ? -1 : 1) + TABS.length) % TABS.length];
    if (t) { active = t.key; renderTabs(); renderView(); }
    return;
  }
  if (typing) return;
  if (e.key === ' ') { e.preventDefault(); toggle(); }
  else if (e.key === 'm' || e.key === 'M') { S.muted = !S.muted; audio.muted = S.muted; save(); renderVolume(); }
  else if (e.key === 'ArrowUp' && e.altKey) setVolume(S.volume + 0.05);
  else if (e.key === 'ArrowDown' && e.altKey) setVolume(S.volume - 0.05);
  else if (e.key === 'ArrowRight' && P.cur?.kind !== 'radio') audio.currentTime += 5;
  else if (e.key === 'ArrowLeft' && P.cur?.kind !== 'radio') audio.currentTime -= 5;
});
document.addEventListener('contextmenu', e => { hideMenu(); if (!e.target.closest?.('input, textarea')) e.preventDefault(); });

// ───────────────────────── accounts ─────────────────────────
function accountMenu(e) {
  showMenu(e, [
    { header: `signed in as ${USER}` },
    { label: 'Settings', icon: 'gear', action: () => openView('settings') },
    { label: 'Sign out', icon: 'x', action: signOut },
  ]);
}
function signOut() {
  audio.pause();
  clearTimeout(saveTimer);
  post('save', { data: JSON.stringify(S, null, 1) });
  setTimeout(() => post('signOut'), 120);
}

function authScreen(accounts) {
  return new Promise(resolve => {
    let mode = accounts.length ? 'in' : 'up';
    const user = h('input', { class: 'input', placeholder: 'username', autocomplete: 'username', value: accounts.length === 1 ? accounts[0] : '' });
    const pass = h('input', { class: 'input', type: 'password', placeholder: 'password', autocomplete: 'current-password' });
    const pass2 = h('input', { class: 'input', type: 'password', placeholder: 'repeat password' });
    const remember = h('input', { type: 'checkbox', checked: true });
    const err = h('div', { style: 'color:#ff8b8b;min-height:20px;font-size:12px' });
    const go = h('button', { class: 'btn pri', style: 'justify-content:center;height:34px' });
    const swap = h('a', { class: 'fn', style: 'cursor:pointer' });
    const head = h('div', { class: 'mh' });
    const p2row = h('div', null, pass2);
    const draw = () => {
      head.replaceChildren(h('span', { class: 'cmt' }, '$'), h('span', { class: 'fn' }, 'codec'), h('span', { class: 'kw' }, mode === 'in' ? 'login' : 'useradd'));
      go.textContent = mode === 'in' ? 'sign in' : 'create account';
      swap.textContent = mode === 'in' ? 'create an account' : 'I already have an account';
      p2row.style.display = mode === 'up' ? '' : 'none';
      pass.autocomplete = mode === 'in' ? 'current-password' : 'new-password';
      err.textContent = '';
    };
    swap.addEventListener('click', () => { mode = mode === 'in' ? 'up' : 'in'; draw(); user.focus(); });
    const submit = () => {
      err.textContent = '';
      if (!user.value.trim()) return user.focus();
      if (!pass.value) return pass.focus();
      if (mode === 'up' && pass.value !== pass2.value) { err.textContent = 'passwords don\'t match'; return pass2.focus(); }
      go.disabled = true;
      window.codecAuth = r => {
        go.disabled = false;
        if (!r.ok) { err.textContent = '✗ ' + r.error; pass.select(); return; }
        closeOverlay(); resolve(r);
      };
      post(mode === 'in' ? 'signIn' : 'signUp', { user: user.value.trim(), pass: pass.value, remember: remember.checked });
    };
    go.addEventListener('click', submit);
    for (const i of [user, pass, pass2]) i.addEventListener('keydown', e => { if (e.key === 'Enter') submit(); });
    const m = h('div', { class: 'modal', style: 'width:min(420px,92vw);top:16vh' }, head,
      h('div', { class: 'mb' },
        h('div', { style: 'display:flex;gap:14px;align-items:center;margin-bottom:4px' },
          h('img', { src: 'codec://app/icon.svg', style: 'width:52px;height:52px' }),
          h('div', null, h('div', { style: 'font-size:20px;font-weight:800' }, 'Codec'), h('div', { class: 'cmt', style: 'font-size:12px' }, '// free music · no ads'))),
        user, pass, p2row,
        h('label', { class: 'check' }, remember, 'stay signed in'),
        err, go,
        h('div', { class: 'cmt', style: 'font-size:12px;text-align:center' }, swap),
        accounts.length ? h('div', { class: 'cmt', style: 'font-size:11px;text-align:center' }, `// accounts on this PC: ${accounts.join(', ')}`) : '',
      ));
    draw();
    $('#overlay').classList.add('lock');
    openOverlay(m);
    setTimeout(() => (user.value ? pass : user).focus(), 30);
  });
}

// On an account's first sign-in, build "First playlist": every song by
// Laufey + beabadoobee that Codec can play.
const FIRST_PLAYLIST = { name: 'First playlist', artists: ['Laufey', 'beabadoobee'] };
async function seedFirstPlaylist() {
  if (S.seeded?.firstPlaylist || S.playlists.some(p => p.name === FIRST_PLAYLIST.name)) return;
  const term = h('div', { class: 'term' });
  const log = html => { term.insertAdjacentHTML('beforeend', html + '\n'); term.scrollTop = term.scrollHeight; };
  openOverlay(h('div', { class: 'modal' },
    h('div', { class: 'mh' }, h('span', { class: 'kw' }, 'new'), h('span', { class: 'fn' }, 'playlist'), h('span', { class: 'str' }, `"${FIRST_PLAYLIST.name}"`)),
    h('div', { class: 'mb' }, h('div', { class: 'cmt' }, `// welcome, ${USER} — building your first playlist…`), term)));
  log(`<span class="cmt">$ codec playlist --name "${FIRST_PLAYLIST.name}" --artists ${FIRST_PLAYLIST.artists.join(',')}</span>`);
  try {
    const tracks = await collectArtists(FIRST_PLAYLIST.artists, { local: true, preview: true, cc: true }, log);
    if (tracks.length) {
      const p = { id: uid(), name: FIRST_PLAYLIST.name, tracks, created: Date.now() };
      S.playlists.unshift(p);
      S.seeded = { ...(S.seeded || {}), firstPlaylist: true };
      save();
      log(`\n<span class="ok">✓ ${tracks.length} tracks saved to account "${escapeHtml(USER)}"</span>`);
      await sleep(1200);
      closeOverlay(); renderSidebar(); renderStatus(); openPlaylist(p.id);
      return;
    }
    log('<span class="err">✗ nothing found — will retry next sign-in</span>');
  } catch (e) { log(`<span class="err">✗ ${escapeHtml(e.message)} — will retry next sign-in</span>`); }
  await sleep(1800); closeOverlay();
}

// ───────────────────────── boot ─────────────────────────
(async function boot() {
  buildActivity();
  buildPlayer();
  sanitizeUI(); layoutPanels();
  await reloadTheme();
  let auth = { user: null, accounts: [] };
  try { auth = await getJSON('codec://app/auth'); } catch (_) { }
  USER = auth.user;
  if (!USER) USER = (await authScreen(auth.accounts || [])).user;
  $('#overlay').classList.remove('lock');
  await loadState();
  sanitizeUI(); layoutPanels();
  audio.volume = S.volume; audio.muted = S.muted;
  renderVolume(); renderPlayerState(); renderNowPlaying(); renderSidebar();
  openView('welcome');
  loadLibrary(false);
  setInterval(reloadTheme, 60000);
  seedFirstPlaylist();
})();
