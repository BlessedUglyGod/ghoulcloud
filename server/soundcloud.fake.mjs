// A stand-in for SoundCloud, for tests on this PC only. Invented people, invented tracks, only silence.
// It keeps the rules that matter: PKCE, one-time codes, one-time refresh tokens, revocation.
import { createServer } from 'node:http';
import { createHash, randomBytes } from 'node:crypto';
import { deflateSync } from 'node:zlib';

const s256 = (s) => createHash('sha256').update(s).digest('base64url');
export const SECRET = 'fixture-secret-value';
const FRAME = Buffer.concat([Buffer.from([0xff, 0xfb, 0x90, 0x64]), Buffer.alloc(413)]);
// "demo" has tracks that look good in a picture of the window. All of them are made up.
const DEMO = [['Night drive', 'Sample Artist'], ['Осенний свет', 'Пример артиста'], ['Slow signal', 'Nobody Real'], ['Paper boats', 'Sample Artist'],
  ['Последний автобус', 'Пример артиста'], ['Glass garden', 'Made Up Band'], ['Северный ветер', 'Никого Нет'], ['Low tide', 'Nobody Real'],
  ['Кот на крыше', 'Пример артиста'], ['Static bloom', 'Made Up Band'], ['Velvet static', 'Sample Artist'], ['Дым над рекой', 'Никого Нет']];
/** An uncomplicated PNG. `bytes` a point: 3 colors, or 4 with how solid it is. */
function png(width, height, bytes, point) {
  const line = width * bytes + 1;
  const rows = Buffer.alloc(line * height);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) rows.set(point(x, y), y * line + 1 + x * bytes);
  const crcs = Array.from({ length: 256 }, (_, i) => { for (let k = 0; k < 8; k++) i = i & 1 ? 0xedb88320 ^ (i >>> 1) : i >>> 1; return i >>> 0; });
  const part = (name, data) => {
    const body = Buffer.concat([Buffer.from(name), data]);
    const [size, crc] = [Buffer.alloc(4), Buffer.alloc(4)];
    size.writeUInt32BE(data.length);
    crc.writeUInt32BE((body.reduce((v, x) => crcs[(v ^ x) & 255] ^ (v >>> 8), 0xffffffff) ^ 0xffffffff) >>> 0);
    return Buffer.concat([size, body, crc]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, bytes === 4 ? 6 : 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part('IHDR', head), part('IDAT', deflateSync(rows)), part('IEND', Buffer.alloc(0))]);
}
/** The sound of a track as SoundCloud draws it: a hole in a light sheet. */
function wave(n) {
  const loud = (x) => 0.25 + 0.6 * Math.abs(Math.sin(x / 70 + n)) * (0.55 + 0.45 * Math.abs(Math.sin(x / 9 + n * 3)));
  return png(900, 100, 4, (x, y) => Math.abs(y - 50) < loud(x) * 50 ? [0, 0, 0, 0] : [239, 239, 239, 255]);
}
/** A cover: two colors, a light and a few rings. */
function cover(n) {
  const side = 240;
  const [a, b, c] = [[20 + (n * 53) % 90, 24 + (n * 31) % 70, 40 + (n * 71) % 120], [150 + (n * 37) % 100, 60 + (n * 83) % 150, 90 + (n * 29) % 160], [(n * 97) % side, (n * 41) % side]];
  return png(side, side, 3, (x, y) => {
    const far = Math.hypot(x - c[0], y - c[1]) / side;
    const rings = 0.5 + 0.5 * Math.sin(far * (9 + n % 5 * 4) + Math.sin(x / 40 + n) * 1.5);
    const t = Math.max(0, Math.min(1, 1.05 - far)) * (0.35 + 0.65 * rings);
    return a.map((v, k) => v * 0.5 * (1 - t) + b[k] * t);
  });
}
const SAID = [['Sample listener', 'the best part'], ['Пример слушателя', 'под этот трек только ночью и ехать'], ['Made Up Fan', 'here it starts'],
  ['Никто', 'на повторе третий день'], ['Nobody', 'who else came from the feed?'], ['Пример друга', 'бас решает']];
export function soundcloud(people = { ann: 130, bob: 3, demo: 40 }) {
  const world = { mode: 'ok', codes: new Map(), access: new Map(), refresh: new Map(), revoked: [], log: [], life: 3600, own: {} };
  const track = (who, i) => ({
    kind: 'track', urn: `soundcloud:tracks:${who}${i}`, title: `${who} liked track ${i}`, user: { urn: 'soundcloud:users:bob', username: 'Fixture artist' },
    waveform_url: `https://wave.sndcdn.com/${who}${i}_m.png`, comment_count: SAID.length, playback_count: 1200 + i, favoritings_count: 30 + i, reposts_count: 4,
    duration: 60_000 + i * 1000, permalink_url: `https://soundcloud.com/fixture/${who}-${i}`, artwork_url: null,
    access: i % 40 === 7 ? 'preview' : i % 40 === 9 ? 'blocked' : 'playable',
    ...(who === 'demo' ? { title: DEMO[i % 12][0], user: { urn: 'soundcloud:users:bob', username: DEMO[i % 12][1] }, duration: 95_000 + (i * 47 % 180) * 1000, artwork_url: `https://i1.sndcdn.com/cover-${i}-large.png` } : {}),
  });
  const grant = (who) => {
    const [a, r] = [`access-${who}-${randomBytes(9).toString('hex')}`, `refresh-${who}-${randomBytes(9).toString('hex')}`];
    world.access.set(a, who);
    world.refresh.set(r, who);
    return { access_token: a, refresh_token: r, expires_in: world.life, scope: '*' };
  };
  const server = createServer(async (req, res) => {
    let text = '';
    for await (const c of req) text += c;
    const url = new URL(req.url, 'http://fake');
    world.log.push(`${req.method} ${url.pathname}`);
    const say = (code, body, head = {}) => res.writeHead(code, { 'content-type': 'application/json', ...head }).end(body === undefined ? '' : JSON.stringify(body));
    if (world.mode === 'far' && url.pathname.startsWith('/me/likes')) { res.writeHead(403, { 'content-type': 'text/html' }); return res.end('<HTML>configured to block access from your country.</HTML>'); }
    if (world.mode === 'busy') return say(429, {}, { 'retry-after': '17' });
    if (world.mode === 'down') return req.socket.destroy();
    if (url.pathname === '/authorize') {
      // Stands for the page where a person signs in and presses Allow. ?as= says who, or "no".
      const q = url.searchParams;
      const back = new URL(q.get('redirect_uri'));
      back.searchParams.set('state', q.get('state'));
      if (q.get('as') === 'no') back.searchParams.set('error', 'access_denied');
      else {
        const code = randomBytes(9).toString('hex');
        world.codes.set(code, { who: q.get('as'), challenge: q.get('code_challenge'), redirect: q.get('redirect_uri') });
        back.searchParams.set('code', code);
      }
      return res.writeHead(302, { location: back.href }).end();
    }
    if (url.pathname === '/oauth/token') {
      const f = new URLSearchParams(text);
      if (f.get('client_secret') !== SECRET) return say(401, {});
      if (f.get('grant_type') === 'authorization_code') {
        const c = world.codes.get(f.get('code'));
        world.codes.delete(f.get('code'));
        if (!c || s256(f.get('code_verifier') ?? '') !== c.challenge || f.get('redirect_uri') !== c.redirect) return say(400, {});
        return say(200, grant(c.who));
      }
      const who = world.refresh.get(f.get('refresh_token'));
      world.refresh.delete(f.get('refresh_token'));
      return who ? say(200, grant(who)) : say(400, {});
    }
    // Sound: silent frames of MPEG-1 Layer III, 3 seconds a piece. Media hosts get no token.
    const piece = /^\/piece\/\d+$/.test(url.pathname);
    if (piece) return res.writeHead(200).end(Buffer.concat(Array(115).fill(FRAME)));
    const art = /^\/cover-(\d+)-\w+\.png$/.exec(url.pathname);
    if (art) return res.writeHead(200, { 'content-type': 'image/png' }).end(cover(Number(art[1])));
    const loud = /^\/[a-z]+(\d+)_m\.png$/.exec(url.pathname);
    if (loud) return res.writeHead(200, { 'content-type': 'image/png' }).end(wave(Number(loud[1])));
    const list = /^\/playlist\/(\w+)\.m3u8$/.exec(url.pathname);
    if (list) {
      const count = Math.ceil((60 + Number(/\d*$/.exec(list[1])[0])) / 3);
      const rows = Array.from({ length: count }, (_, i) => `#EXTINF:3.004,\nhttps://cf-hls-media.sndcdn.com/piece/${i}`);
      return res.writeHead(200).end(`#EXTM3U\n${rows.join('\n')}\n#EXT-X-ENDLIST\n`);
    }
    const who = world.access.get(/^OAuth (.+)$/.exec(req.headers.authorization ?? '')?.[1]);
    if (!who) return say(401, {});
    const sound = /^\/tracks\/soundcloud:tracks:(\w+)\/(streams|hls)$/.exec(decodeURIComponent(url.pathname));
    if (sound?.[2] === 'streams') return say(200, { hls_mp3_128_url: `https://api.soundcloud.com/tracks/soundcloud:tracks:${sound[1]}/hls` });
    if (sound) return res.writeHead(302, { location: `https://cf-hls-media.sndcdn.com/playlist/${sound[1]}.m3u8` }).end();
    if (url.pathname === '/disconnect') {
      world.revoked.push(who);
      for (const m of [world.access, world.refresh]) for (const [k, v] of m) if (v === who) m.delete(k);
      return res.writeHead(204).end();
    }
    const person = (w) => ({
      urn: `soundcloud:users:${w}`, username: `${w} (fixture)`, permalink_url: `https://soundcloud.com/fixture-${w}`, avatar_url: null,
      city: 'Testville', country: null, description: `About ${w}`, followers_count: 1, followings_count: 1, track_count: 3,
    });
    if (url.pathname === '/me') return say(200, person(who));
    const allowed = (url.searchParams.get('access') ?? 'playable,preview,blocked').split(',');
    const page = (rows) => {
      const [at, n] = [Number(url.searchParams.get('cursor') ?? 0), Number(url.searchParams.get('limit') ?? 50)];
      const next = new URL(`https://api.soundcloud.com${url.pathname}${url.search}`);
      next.searchParams.set('cursor', at + n);
      return say(200, { collection: rows.slice(at, at + n), next_href: at + n < rows.length ? next.href : null });
    };
    // What this person changed: liked tracks, reposts and follows, newest first.
    const own = world.own[who] ??= { loved: [], gone: [], reposts: [], follows: ['soundcloud:users:bob'], said: {} };
    const found = (urn) => { const m = /^soundcloud:tracks:([a-z]+?)s?(\d+)$/.exec(urn); return m && track(m[1], Number(m[2])); };
    const likes = [...own.loved.map(found), ...Array.from({ length: people[who] ?? 0 }, (_, i) => track(who, i))]
      .filter((t) => allowed.includes(t.access) && !own.gone.includes(t.urn));
    const made = /^\/system-playlists\/(soundcloud:system-playlists:([\w-]+):(\w+)(?::(\d+))?)$/.exec(decodeURIComponent(url.pathname));
    const station = (urn, kind, of, no) => ({
      kind: 'system-playlist', urn, title: { 'new-for-you': 'Daily Drops', weekly: 'Weekly Wave', 'your-moods': `Your Mix ${no}` }[kind] ?? `${of} station`,
      tracks: who === 'demo' ? Array.from({ length: 12 }, (_, i) => track('demo', i + { 'new-for-you': 3, weekly: 14, 'your-moods': 20 + Number(no) * 5 }[kind])) : Array.from({ length: 12 }, (_, i) => ({ ...track(kind === 'track-stations' ? `${of}s` : 'similar', i + (Number(no) || 0) * 20), title: `${kind} ${no ?? ''} track ${i}` })).filter((t) => t.access === 'playable'),
    });
    if (made) {
      const [, urn, kind, of, no] = made;
      if (kind === 'your-moods' && Number(no) > 2) return say(404, {});
      return say(200, station(urn, kind, of, no));
    }
    const liked = /^\/likes\/playlists\/(soundcloud:system-playlists:([\w-]+):(\w+))$/.exec(decodeURIComponent(url.pathname));
    if (liked) {
      world.stations ??= new Map();
      if (req.method === 'POST') world.stations.set(liked[1], station(...liked.slice(1)));
      else if (req.method !== 'DELETE' || !world.stations.delete(liked[1])) return say(404, {});
      return say(200, { status: 'ok' });
    }
    if (url.pathname === '/me/likes/system-playlists') return page([...(world.stations ?? new Map()).values()]);
    const theirs = /^\/users\/soundcloud:users:(\w+)(?:\/(.+))?$/.exec(decodeURIComponent(url.pathname));
    if (theirs) {
      const [, w, shelf] = theirs;
      if (!(w in people)) return say(404, {});
      if (!shelf) return say(200, person(w));
      const made = [0, 1, 2].map((i) => ({ ...track('made', i), title: `${w} made track ${i}`, user: { username: `${w} (fixture)` } }));
      if (shelf === 'tracks') return page(made);
      if (shelf === 'likes/tracks') return page(Array.from({ length: people[w] }, (_, i) => track(w, i)).filter((t) => allowed.includes(t.access)));
      if (shelf === 'reposts/tracks') return page([40, 41].map((i) => ({ ...track(w, i), title: `${w} reposted track ${i}` })));
      if (shelf === 'playlists') return page([{ title: `${w} public list`, permalink_url: `https://soundcloud.com/fixture/sets/${w}`, track_count: 3, tracks: made }]);
      if (shelf === 'followers' || shelf === 'followings') return page(Object.keys(people).filter((x) => x !== w).map(person));
      return say(404, {});
    }
    if (url.pathname === '/me/likes/tracks') return page(likes);
    const path = decodeURIComponent(url.pathname);
    const change = /^\/(likes\/tracks|reposts\/tracks|me\/followings)\/(soundcloud:(?:tracks|users):\w+)$/.exec(path);
    if (change && req.method !== 'GET') {
      const list = { 'likes/tracks': own.loved, 'reposts/tracks': own.reposts, 'me/followings': own.follows }[change[1]];
      const at = list.indexOf(change[2]);
      if (at >= 0) list.splice(at, 1);
      if (change[1] === 'likes/tracks') own.gone = own.gone.filter((u) => u !== change[2]);
      if (req.method !== 'DELETE') list.unshift(change[2]);
      else if (change[1] === 'likes/tracks') own.gone.push(change[2]);
      return say(req.method === 'DELETE' ? 200 : 201, { status: 'ok' });
    }
    if (path === '/me/followings') return page(own.follows.map((u) => person(u.split(':').pop())));
    if (path === '/me/reposts/tracks') return page(own.reposts.map(found));
    if (path === '/me/recently-played/tracks') return say(200, { collection: [0, 1, 2].map((i) => ({ ...track(who === 'demo' ? 'demo' : 'heard', i + 4), ...(who === 'demo' ? {} : { title: `heard elsewhere ${i}` }) })) });
    if (path === '/me/feed/tracks') {
      const [at, n] = [Number(url.searchParams.get('cursor') ?? 0), Number(url.searchParams.get('limit') ?? 50)];
      const all = Array.from({ length: 70 }, (_, i) => ({ type: i % 5 ? 'track' : 'track-repost', created_at: '2026/12/26 08:00:00 +0000', origin: who === 'demo' ? track('demo', i + 2) : { ...track('feed', i), title: `feed track ${i}` } })).filter((m) => allowed.includes(m.origin.access));
      return say(200, { collection: all.slice(at, at + n), next_href: at + n < all.length ? `https://api.soundcloud.com/me/feed/tracks?limit=${n}&cursor=${at + n}` : null });
    }
    const talk = /^\/tracks\/(soundcloud:tracks:\w+)\/comments$/.exec(path);
    if (talk) {
      const writer = (name, id) => ({ id, urn: `soundcloud:users:${id}`, username: name, avatar_url: null });
      const said = own.said[talk[1]] ??= [];
      if (req.method === 'POST') {
        const { body, timestamp } = JSON.parse(text).comment;
        if (!body?.trim()) return say(422, {});
        said.unshift({ urn: `soundcloud:comments:9${said.length}`, body, timestamp, created_at: '2026/12/26 09:00:00 +0000', user: writer(`${who} (fixture)`, 1) });
        return say(201, said[0]);
      }
      return page([...said, ...SAID.map(([name, body], i) => ({ urn: `soundcloud:comments:${i}`, body, timestamp: 2500 + i * 9000, created_at: `2026/12/${24 - i} 20:00:00 +0000`, user: writer(name, 50 + i) }))]);
    }
    const single = /^\/tracks\/(soundcloud:tracks:\w+)$/.exec(path);
    if (single) return found(single[1]) ? say(200, found(single[1])) : say(404, {});
    const set = /^\/playlists\/soundcloud:playlists:(\d+)(\/tracks)?$/.exec(path);
    const sets = [1, 2, 3].map((n) => ({ urn: `soundcloud:playlists:${n}`, title: `Found list ${n}`, track_count: 5, user: person('bob'), permalink_url: `https://soundcloud.com/fixture/sets/list-${n}` }));
    if (set && req.method === 'DELETE') { (world.deleted ??= []).push(set[1]); return say(200, { status: 'ok' }); }
    if (set?.[2]) return page([0, 1, 2, 3, 4].map((i) => ({ ...track('list', i + Number(set[1]) * 10), title: `list ${set[1]} track ${i}` })));
    if (set) return say(200, sets[Number(set[1]) - 1]);
    if (path === '/users') return page(Object.keys(people).map(person));
    if (path === '/playlists') return page(sets);
    if (path === '/resolve') {
      const m = /fixture-(\w+)$|fixture\/sets\/list-(\d)$|fixture\/([a-z]+)-(\d+)$/.exec(url.searchParams.get('url') ?? '');
      const to = !m ? null : m[1] ? `users/soundcloud:users:${m[1]}` : m[2] ? `playlists/soundcloud:playlists:${m[2]}` : `tracks/soundcloud:tracks:${m[3]}${m[4]}`;
      return to ? say(302, { status: '302 - Found' }, { location: `https://api.soundcloud.com/${to}` }) : say(404, {});
    }
    if (url.pathname === '/me/playlists') {
      return page((world.deleted ?? []).includes('77') ? [] : [{ urn: 'soundcloud:playlists:77', title: `${who} playlist`, permalink_url: `https://soundcloud.com/fixture/sets/${who}`, track_count: 2, tracks: [track(who, 1), track(who, 7)] }]);
    }
    if (url.pathname === '/tracks') {
      const q = url.searchParams.get('q') ?? '';
      return page([0, 1, 7].map((i) => ({ ...track('catalog', i), title: `${q} result ${i}` })).filter((t) => allowed.includes(t.access)));
    }
    return say(404, {});
  });
  return { server, world };
}
if (process.argv[1]?.endsWith('soundcloud.fake.mjs')) {
  const { server, world } = soundcloud();
  // The test script switches the mood with GET /-/mode/busy and so on.
  const old = server.listeners('request')[0];
  server.removeAllListeners('request');
  server.on('request', (req, res) => {
    const m = /^\/-\/(mode|life|log|expire)\/?(\w*)$/.exec(req.url);
    if (!m) return old(req, res);
    if (m[1] === 'mode') world.mode = m[2];
    if (m[1] === 'life') world.life = Number(m[2]);
    if (m[1] === 'expire') for (const x of [world.access, world.refresh]) x.clear();
    res.end(m[1] === 'log' ? JSON.stringify({ log: world.log, revoked: world.revoked }) : 'ok');
  });
  server.listen(Number(process.argv[2]), '127.0.0.1');
}
