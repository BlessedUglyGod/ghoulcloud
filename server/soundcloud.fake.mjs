// A stand-in for SoundCloud, for tests on this PC only. Invented people, invented tracks, no sound.
// It keeps the rules that matter: PKCE, one-time codes, one-time refresh tokens, revocation.
import { createServer } from 'node:http';
import { createHash, randomBytes } from 'node:crypto';

const s256 = (s) => createHash('sha256').update(s).digest('base64url');
export const SECRET = 'fixture-secret-value';
export function soundcloud(people = { ann: 130, bob: 3 }) {
  const world = { mode: 'ok', codes: new Map(), access: new Map(), refresh: new Map(), revoked: [], log: [], life: 3600 };
  const track = (who, i) => ({
    kind: 'track', urn: `soundcloud:tracks:${who}${i}`, title: `${who} liked track ${i}`, user: { username: 'Fixture artist' },
    duration: 60_000 + i * 1000, permalink_url: `https://soundcloud.com/fixture/${who}-${i}`, artwork_url: null,
    access: i % 40 === 7 ? 'preview' : i % 40 === 9 ? 'blocked' : 'playable',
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
    const who = world.access.get(/^OAuth (.+)$/.exec(req.headers.authorization ?? '')?.[1]);
    if (!who) return say(401, {});
    if (url.pathname === '/disconnect') {
      world.revoked.push(who);
      for (const m of [world.access, world.refresh]) for (const [k, v] of m) if (v === who) m.delete(k);
      return res.writeHead(204).end();
    }
    if (url.pathname === '/me') return say(200, { urn: `soundcloud:users:${who}`, username: `${who} (fixture)` });
    const allowed = (url.searchParams.get('access') ?? 'playable,preview,blocked').split(',');
    const page = (rows) => {
      const [at, n] = [Number(url.searchParams.get('cursor') ?? 0), Number(url.searchParams.get('limit') ?? 50)];
      const next = new URL(`https://api.soundcloud.com${url.pathname}${url.search}`);
      next.searchParams.set('cursor', at + n);
      return say(200, { collection: rows.slice(at, at + n), next_href: at + n < rows.length ? next.href : null });
    };
    const likes = Array.from({ length: people[who] ?? 0 }, (_, i) => track(who, i)).filter((t) => allowed.includes(t.access));
    if (url.pathname === '/me/likes/tracks') return page(likes);
    if (url.pathname === '/me/playlists') {
      return page([{ title: `${who} playlist`, permalink_url: `https://soundcloud.com/fixture/sets/${who}`, track_count: 2, tracks: [track(who, 1), track(who, 7)] }]);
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
