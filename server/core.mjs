// NullCloud sign-in server. The only place that knows the SoundCloud client secret.
// Plain web standards (Request, Response, WebCrypto), so the same file runs in Node and on
// Cloudflare. The desktop app gets short-lived access tokens of its own listener, nothing else.
// What is kept, for how long and why: docs/AUTH_ARCHITECTURE.md and the /privacy page below.

import { club } from './club.mjs';
import { together } from './together.mjs';

const enc = new TextEncoder();
const dec = new TextDecoder();
const DAY = 86_400_000;
const LOGIN_TTL = 10 * 60_000;
/** A session that nobody used for this long is revoked and deleted. */
const IDLE = 180 * DAY;

const b64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)));
const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
const url64 = (bytes) => b64(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const random = (n = 32) => url64(crypto.getRandomValues(new Uint8Array(n)));
const s256 = async (s) => url64(await crypto.subtle.digest('SHA-256', enc.encode(s)));

export class Stop extends Error {
  constructor(status, code, wait) {
    super(code);
    this.status = status;
    this.wait = wait;
  }
}

/** AES-256-GCM. The row's name is bound in: a row copied to another name does not open. */
export async function vault(keyText) {
  const raw = unb64(keyText);
  if (raw.length !== 32) throw new Error('BROKER_KEY must be 32 bytes in base64');
  const aes = await crypto.subtle.importKey('raw', raw, 'AES-GCM', false, ['encrypt', 'decrypt']);
  const mac = await crypto.subtle.importKey('raw', raw, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  return {
    async seal(name, value) {
      const iv = crypto.getRandomValues(new Uint8Array(12));
      const how = { name: 'AES-GCM', iv, additionalData: enc.encode(name) };
      return `${b64(iv)}.${b64(await crypto.subtle.encrypt(how, aes, enc.encode(JSON.stringify(value))))}`;
    },
    async open(name, text) {
      const [iv, body] = text.split('.').map(unb64);
      const how = { name: 'AES-GCM', iv, additionalData: enc.encode(name) };
      return JSON.parse(dec.decode(await crypto.subtle.decrypt(how, aes, body)));
    },
    /** A stable name for a person that says nothing about them without the key. */
    alias: async (s) => url64(await crypto.subtle.sign('HMAC', mac, enc.encode(s))),
  };
}

/**
 * o.clientId, o.clientSecret, o.redirect  the application registered with SoundCloud
 * o.key       32 random bytes in base64, kept apart from the store
 * o.adminKey  for invitations; without it nobody can be invited
 * o.store     async get(name), put(name, value), delete(name), list({ prefix }) -> Map
 * o.contact   how to reach the owner, shown on /privacy
 */
export function broker(o) {
  const auth = o.auth ?? 'https://secure.soundcloud.com';
  const api = o.api ?? 'https://api.soundcloud.com';
  const now = o.now ?? Date.now;
  const maxUsers = o.maxUsers ?? 25;
  const store = o.store;
  const safe = vault(o.key);
  safe.catch(() => {}); // before the keys are set only /health and /privacy answer
  const hits = new Map();
  const taken = new Set(); // names that are being used up right now
  const refreshing = new Map(); // a SoundCloud refresh token works once
  const act = together({ now, random, hash: s256, store, box: safe, hold: o.hold, unread: (user) => talk.unread(user) });
  const talk = club({ now, random, hash: s256, store, box: safe, limit, wake: (users) => act.wake(users) });

  function limit(who, max) {
    const t = now();
    if (hits.size > 5000) for (const [k, h] of hits) if (t - h[0] > 60_000) hits.delete(k);
    const h = hits.get(who);
    if (!h || t - h[0] > 60_000) return void hits.set(who, [t, 1]);
    if (++h[1] > max) throw new Stop(429, 'slow_down', Math.ceil((h[0] + 60_000 - t) / 1000));
  }
  async function provider(url, init) {
    const r = await fetch(url, { redirect: 'manual', signal: AbortSignal.timeout(15_000), ...init })
      .catch(() => { throw new Stop(502, 'provider_unreachable'); });
    if (r.status === 429) throw new Stop(429, 'provider_busy', Number(r.headers.get('retry-after')) || 60);
    return r;
  }
  async function token(fields) {
    const r = await provider(`${auth}/oauth/token`, {
      method: 'POST',
      headers: { accept: 'application/json; charset=utf-8' },
      body: new URLSearchParams({ client_id: o.clientId, client_secret: o.clientSecret, ...fields }),
    });
    if (r.status === 400 || r.status === 401) throw new Stop(401, 'sign_in_again');
    if (!r.ok) throw new Stop(502, 'provider_error');
    const t = await r.json();
    if (!t.access_token) throw new Stop(502, 'provider_error');
    return { access: t.access_token, refresh: t.refresh_token, until: now() + ((t.expires_in ?? 3600) - 60) * 1000 };
  }
  async function whoami(access) {
    const r = await provider(`${api}/me`, { headers: { authorization: `OAuth ${access}` } });
    if (!r.ok) throw new Stop(502, 'provider_error');
    const me = await r.json();
    const id = me.urn ?? me.id;
    if (!id) throw new Stop(502, 'provider_error');
    return (await safe).alias(String(id));
  }
  async function revoke(access) {
    const r = await provider(`${api}/disconnect`, {
      method: 'POST', headers: { authorization: `OAuth ${access}` },
    }).catch(() => null);
    return r?.status === 204 || r?.status === 401;
  }

  /** Decides whether this person may come in. Uses the invitation up only for a new person. */
  async function admit(user, invite) {
    if (await store.get(`user:${user}`)) return;
    const name = invite && `invite:${await s256(invite)}`;
    const row = name && await store.get(name);
    if (!row || now() > row.until || row.left < 1) throw new Stop(403, invite ? 'invite_invalid' : 'invite_needed');
    if ((await store.list({ prefix: 'user:' })).size >= maxUsers) throw new Stop(403, 'full');
    await store.put(name, { ...row, left: row.left - 1 });
    await store.put(`user:${user}`, { since: now(), invite: row.id });
  }

  async function session(req) {
    const raw = /^Bearer ([\w-]{43})$/.exec(req.headers.get('authorization') ?? '')?.[1];
    const name = raw && `session:${await s256(raw)}`;
    const row = name && await store.get(name);
    if (!row) throw new Stop(401, 'sign_in_again');
    return { name, row, tokens: await (await safe).open(name, row.sealed) };
  }
  /** `refused`: hash of an access token that SoundCloud no longer takes, although its time is not up. */
  async function fresh(name, row, tokens, refused) {
    const good = async (t) => now() < t.until && (!refused || await s256(t.access) !== refused);
    if (await good(tokens)) return tokens;
    if (!refreshing.has(name)) {
      refreshing.set(name, (async () => {
        try {
          // Another request may have finished a refresh between our read and this line.
          const latest = await store.get(name);
          if (!latest) throw new Stop(401, 'sign_in_again');
          const held = await (await safe).open(name, latest.sealed);
          if (await good(held)) return held;
          const t = await token({ grant_type: 'refresh_token', refresh_token: held.refresh });
          if (await store.get(name)) {
            await store.put(name, { ...row, seen: now(), sealed: await (await safe).seal(name, t) });
          }
          return t;
        } catch (e) {
          if (e.status === 401) await store.delete(name);
          throw e;
        } finally {
          refreshing.delete(name);
        }
      })());
    }
    return refreshing.get(name);
  }
  async function end(name, row) {
    const t = await (await safe).open(name, row.sealed).then((t) => fresh(name, row, t)).catch(() => null);
    await store.delete(name); // forgotten here even when SoundCloud cannot be reached
    return t ? revoke(t.access) : false;
  }
  /** Old sign-in attempts, invitations and unused sessions go away when someone new signs in. */
  async function sweep() {
    for (const [name, v] of await store.list({ prefix: 'login:' })) if (now() > v.until) await store.delete(name);
    for (const [name, v] of await store.list({ prefix: 'invite:' })) {
      // A code that somebody used stays listed, so that its people can still be managed.
      if (now() > v.until + 30 * DAY && !(await users()).some(([, u]) => u.invite === v.id)) await store.delete(name);
    }
    for (const [name, v] of await store.list({ prefix: 'session:' })) if (now() - v.seen > IDLE) await end(name, v);
    await talk.sweep();
  }
  async function admin(req) {
    limit('admin', 60);
    const given = /^Bearer (.+)$/.exec(req.headers.get('authorization') ?? '')?.[1];
    // Comparing hashes takes the same time wherever the first difference is.
    if (o.adminKey?.length >= 24 && given && await s256(given) === await s256(o.adminKey)) return;
    const s = await session(req).catch(() => null);
    if (!s || !(await store.get(`user:${s.row.user}`))?.owner) throw new Stop(403, 'not_allowed');
  }
  const invites = async () => [...await store.list({ prefix: 'invite:' })];
  const users = async () => [...await store.list({ prefix: 'user:' })];
  /** What the owner sees. Codes are readable only here, people are only counted. */
  async function overview() {
    const [all, people, open] = [await invites(), await users(), [...(await store.list({ prefix: 'session:' })).values()]];
    const active = new Set(open.map((s) => `user:${s.user}`));
    const rows = await Promise.all(all.map(async ([name, v]) => {
      const came = people.filter(([, u]) => u.invite === v.id);
      return {
        id: v.id, label: v.label ?? '', left: v.left, until: v.until, made: v.made ?? 0, joined: came.length,
        active: came.filter(([n]) => active.has(n)).length,
        owner: came.some(([, u]) => u.owner),
        code: v.code ? await (await safe).open(name, v.code).catch(() => null) : null,
      };
    }));
    rows.sort((a, b) => b.made - a.made || b.until - a.until);
    return { users: people.length, maxUsers, sessions: open.length, now: now(), invites: rows };
  }
  const label = (v) => String(v ?? '').replace(/\s+/g, ' ').trim().slice(0, 40);
  const places = (n) => Number.isInteger(n) && n >= 0 && n <= maxUsers;
  const days = (n) => typeof n === 'number' && n > 0 && n <= 90;

  const routes = {
    'GET /health': () => ({ ok: true, service: 'ghoulcloud-sign-in', version: 1 }),
    'GET /privacy': () => ({ html: privacy(o) }),
    async 'POST /v1/login'(req, body, _, ip) {
      limit(`login ${ip}`, 10);
      const { challenge, port, invite } = body;
      if (!/^[\w-]{43}$/.test(challenge ?? '') || !Number.isInteger(port) || port < 1024 || port > 65535
        || invite != null && !/^[\w-]{8,64}$/.test(invite)) {
        throw new Stop(400, 'bad_request');
      }
      await sweep();
      if ((await store.list({ prefix: 'login:' })).size >= 200) throw new Stop(503, 'try_later', 60);
      const [state, verifier, login] = [random(), random(), random(16)];
      const name = `login:${await s256(state)}`;
      const sealed = await (await safe).seal(name, { challenge, port, invite, verifier });
      await store.put(name, { login, until: now() + LOGIN_TTL, sealed });
      const url = new URL(`${auth}/authorize`);
      url.search = new URLSearchParams({
        client_id: o.clientId, redirect_uri: o.redirect, response_type: 'code',
        code_challenge: await s256(verifier), code_challenge_method: 'S256', state,
      });
      return { login, url: url.href };
    },
    // The browser returns from SoundCloud. The one-time ticket goes to the app on the same PC,
    // so a sign-in link that was sent to somebody else gives its sender nothing.
    async 'GET /callback'(req, _, query, ip) {
      limit(`callback ${ip}`, 20);
      const one = (k) => (query.getAll(k).length === 1 ? query.get(k) : null);
      const [state, code] = [one('state'), one('code')];
      const name = state && `login:${await s256(state)}`;
      if (!name || taken.has(name)) throw new Stop(400, 'unknown_sign_in');
      taken.add(name);
      try {
        const row = await store.get(name);
        if (!row || row.done || now() > row.until) throw new Stop(400, 'unknown_sign_in');
        const box = await safe;
        const p = await box.open(name, row.sealed);
        const back = (q) => ({ location: `http://127.0.0.1:${p.port}/callback?${new URLSearchParams({ login: row.login, ...q })}` });
        if (!code) {
          await store.delete(name);
          return back({ error: 'declined' });
        }
        let t;
        try {
          t = await token({ grant_type: 'authorization_code', code, code_verifier: p.verifier, redirect_uri: o.redirect });
          const user = await whoami(t.access);
          await admit(user, p.invite);
          const ticket = random();
          await store.put(name, { ...row, done: true, sealed: await box.seal(name, { ...p, user, ticket, tokens: t }) });
          return back({ ticket });
        } catch (e) {
          await store.delete(name);
          if (t) await revoke(t.access); // not let in: keep nothing, not even the permission
          if (!(e instanceof Stop)) throw e;
          return back({ error: e.message });
        }
      } finally {
        taken.delete(name);
      }
    },
    async 'POST /v1/login/finish'(req, body, _, ip) {
      limit(`finish ${ip}`, 20);
      const [name, row] = [...await store.list({ prefix: 'login:' })].find(([, v]) => v.login === body.login) ?? [];
      if (!row?.done || now() > row.until || taken.has(name)) throw new Stop(400, 'unknown_sign_in');
      taken.add(name);
      try {
        await store.delete(name); // one try, right or wrong
        const p = await (await safe).open(name, row.sealed);
        if (await s256(String(body.ticket)) !== await s256(p.ticket) || await s256(String(body.verifier)) !== p.challenge) {
          await revoke(p.tokens.access);
          throw new Stop(403, 'not_yours');
        }
        const raw = random();
        const id = `session:${await s256(raw)}`;
        await store.put(id, { user: p.user, seen: now(), sealed: await (await safe).seal(id, p.tokens) });
        return { session: raw };
      } finally {
        taken.delete(name);
      }
    },
    async 'POST /v1/token'(req, body) {
      const s = await session(req);
      limit(`token ${s.name}`, 20);
      const refused = /^[\w-]{43}$/.test(body.refused ?? '') ? body.refused : undefined;
      const t = await fresh(s.name, s.row, s.tokens, refused);
      if (now() - s.row.seen > DAY && await store.get(s.name)) {
        const row = await store.get(s.name);
        await store.put(s.name, { ...row, seen: now() });
      }
      const owner = !!(await store.get(`user:${s.row.user}`))?.owner;
      return { access_token: t.access, expires_in: Math.max(0, Math.floor((t.until - now()) / 1000)), ...(owner && { owner }) };
    },
    /** Listening together, see together.mjs. */
    async 'POST /v1/together'(req, body) {
      const s = await session(req);
      limit(`together ${s.name}`, 150);
      return act(s.row.user, body);
    },
    /** Rhythms, comments, stickers and messages, see club.mjs. */
    async 'POST /v1/club'(req, body) {
      const s = await session(req);
      limit(`club ${s.name}`, 240);
      return talk(s.row.user, body);
    },
    async 'DELETE /v1/session'(req) {
      const s = await session(req);
      await act.forget(s.row.user);
      return { revoked: await end(s.name, s.row) };
    },
    async 'POST /v1/admin/invites'(req, body) {
      await admin(req);
      const [uses, term] = [body.uses ?? 1, body.days ?? 14];
      if (!places(uses) || uses < 1 || !days(term)) throw new Stop(400, 'bad_request');
      if ((await invites()).length >= 200) throw new Stop(409, 'too_many');
      const invite = random(12);
      const id = random(6);
      const name = `invite:${await s256(invite)}`;
      const code = await (await safe).seal(name, invite);
      await store.put(name, { id, code, label: label(body.label), made: now(), left: uses, until: now() + term * DAY });
      return { id, invite, uses, days: term, ...await overview() };
    },
    async 'GET /v1/admin'(req) {
      await admin(req);
      return overview();
    },
    async 'PATCH /v1/admin/invites'(req, body) {
      await admin(req);
      const [name, row] = (await invites()).find(([, v]) => v.id === body.id) ?? [];
      if (!row) throw new Stop(404, 'not_found');
      if (body.left !== undefined && !places(body.left) || body.days !== undefined && !days(body.days)) throw new Stop(400, 'bad_request');
      if (body.label !== undefined) row.label = label(body.label);
      if (body.left !== undefined) row.left = body.left;
      if (body.days !== undefined) row.until = now() + body.days * DAY;
      // Codes made before the list could show them: whoever has the code may put it back.
      if (body.code !== undefined) {
        if (`invite:${await s256(String(body.code))}` !== name) throw new Stop(400, 'bad_request');
        row.code = await (await safe).seal(name, body.code);
      }
      await store.put(name, row);
      return overview();
    },
    /** Takes a code back. Without keep=1 everybody who came in with it leaves too, except the owner. */
    async 'DELETE /v1/admin/invites'(req, _, query) {
      await admin(req);
      const id = query.get('id');
      const [name, row] = (await invites()).find(([, v]) => v.id === id) ?? [];
      const came = (await users()).filter(([, u]) => u.invite === id);
      const go = query.get('keep') === '1' ? [] : came.filter(([, u]) => !u.owner);
      for (const [person] of go) {
        await store.delete(person);
        await act.forget(person.slice(5));
        await talk.forget(person.slice(5));
        for (const [s, v] of await store.list({ prefix: 'session:' })) if (`user:${v.user}` === person) await end(s, v);
      }
      if (name && came.length > go.length) await store.put(name, { ...row, left: 0, until: Math.min(row.until, now()) });
      else if (name) await store.delete(name);
      return { removed: go.length, ...await overview() };
    },
    /** Names the one person who came in with this invitation as the owner. Only with the key. */
    async 'POST /v1/admin/owner'(req, body) {
      const given = /^Bearer (.+)$/.exec(req.headers.get('authorization') ?? '')?.[1];
      if (!(o.adminKey?.length >= 24) || !given || await s256(given) !== await s256(o.adminKey)) throw new Stop(403, 'not_allowed');
      const came = (await users()).filter(([, u]) => u.invite === body.id);
      if (came.length !== 1) throw new Stop(400, 'bad_request');
      await store.put(came[0][0], { ...came[0][1], owner: true });
      return overview();
    },
  };

  /** @param ip the caller's address, used only in memory to slow down floods */
  return async function handle(req, ip = '') {
    const head = {
      'cache-control': 'no-store', 'referrer-policy': 'no-referrer', 'x-content-type-options': 'nosniff',
      'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'", 'x-frame-options': 'DENY',
      'content-type': 'application/json',
    };
    try {
      const url = new URL(req.url);
      const route = Object.hasOwn(routes, `${req.method} ${url.pathname}`) && routes[`${req.method} ${url.pathname}`];
      if (!route) throw new Stop(404, 'not_found');
      let body = {};
      if (req.method === 'POST' || req.method === 'PATCH') {
        const most = ['/v1/together', '/v1/club'].includes(url.pathname) ? 131_072 : 4096; // a whole playlist, a rhythm
        if (Number(req.headers.get('content-length')) > most) throw new Stop(413, 'too_large');
        const text = await req.text();
        if (text.length > most) throw new Stop(413, 'too_large');
        try {
          body = text ? Object(JSON.parse(text)) : {};
        } catch {
          throw new Stop(400, 'bad_request');
        }
      }
      const out = await route(req, body, url.searchParams, ip);
      if (out.location) return new Response(null, { status: 302, headers: { ...head, location: out.location } });
      if (out.html) return new Response(out.html, { headers: { ...head, 'content-type': 'text/html; charset=utf-8' } });
      return Response.json(out, { headers: head });
    } catch (e) {
      // Codes only. Nothing from SoundCloud and no token ever reaches a log or an answer.
      const known = e instanceof Stop;
      if (!known) console.error('internal', e?.name);
      if (known && e.wait) head['retry-after'] = String(e.wait);
      return Response.json({ error: known ? e.message : 'internal' }, { status: known ? e.status : 500, headers: head });
    }
  };
}

const plain = (s) => String(s ?? '').replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
function privacy(o) {
  const contact = plain(o.contact || 'the person who invited you');
  return `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>NullCloud privacy</title>
<style>body{background:#160d18;color:#fff1f8;font:17px/1.55 system-ui;max-width:44rem;margin:3rem auto;padding:0 1.2rem}h1,h2{color:#ffa8d0}</style>
<h1>NullCloud: приватность</h1>
<p>NullCloud это частное бесплатное приложение для друзей. Оно не принадлежит SoundCloud и не связано с ним. Ответственный: ${contact}.</p>
<h2>Что читает приложение</h2><p>Имя профиля, лайки, плейлисты и сведения о треках твоего аккаунта SoundCloud. Приложение их только читает. Меняет оно одно: лайк станции, когда ты сам нажимаешь её сердце. SoundCloud не умеет выдавать доступ только на чтение, поэтому на его странице разрешение может звучать шире.</p>
<h2>Что хранит сервер</h2><p>Зашифрованный доступ к SoundCloud, зашифрованную метку аккаунта без имени, приглашение, по которому ты вошёл, дату входа и дату последнего использования. Пароль SoundCloud сервер не видит. Лайки и плейлисты через сервер не проходят и на нём не хранятся. Сетевой адрес держится в памяти не дольше нужного, чтобы остановить перебор.</p>
<h2>Слушать вместе</h2><p>Только если ты сам этим пользуешься. Пока открыт общий сеанс, сервер держит зашифрованными его очередь (названия и ссылки треков) и имена профилей участников. Сеанс стирается, когда выходит последний, или через 12 часов. Если ты разрешил показывать себя в списке людей, другие участники NullCloud видят имя твоего профиля SoundCloud и могут его открыть, пока приложение открыто. Это только в памяти.</p><h2>Что хранит твой компьютер</h2><p>Зашифрованный Windows вход и, если ты сам сохранил трек SoundCloud, его название и ссылку. Лайки, плейлисты и звук треков живут в памяти до закрытия приложения. Музыка идёт прямо с SoundCloud, мимо сервера.</p>
<h2>Ритмы, комментарии, стикеры, сообщения</h2><p>Только то, что ты сам отправишь: ритм твоего трека (название и моменты ударов, без музыки), оценки, комментарии, стикеры и личные сообщения. Всё хранится зашифрованным, пока ты это не удалишь или пока ответственный не удалит твой доступ; из одной переписки остаются последние 300 сообщений. Имя автора анонимного комментария не видит никто из пользователей, но сервер его знает, чтобы можно было удалить своё или закрыть доступ нарушителю. Ключ от хранилища есть у ответственного, поэтому это не переписка со сквозным шифрованием.</p>
<h2>Когда это удаляется</h2><p>Сразу, когда ты нажимаешь «Выйти»: сервер отзывает доступ и стирает его. Если не пользоваться приложением 180 дней, доступ удаляется при следующем входе любого участника. Чтобы удалить и метку аккаунта, напиши ответственному. Доступ можно отозвать и на SoundCloud, в настройках подключённых приложений.</p>
<h2>Кому передаётся</h2><p>Никому, кроме SoundCloud. Рекламы, оплаты и слежки нет.</p>
<hr><h1>In English</h1>
<p>NullCloud is a private, free app for friends, not affiliated with SoundCloud. Responsible: ${contact}. The app reads your profile, likes, playlists, feed, recently played tracks, follows and track details with their comments. It changes something on SoundCloud only when you press it yourself: a like, a repost, a follow or a comment. SoundCloud has no read-only permission. This server stores your encrypted SoundCloud access, an encrypted account label without a name, the invitation you used, and the dates of sign-in and last use. It never sees your password, likes or playlists. If you listen together, it keeps the shared queue (titles and links of tracks) and the profile names of those taking part, encrypted, until the last one leaves or for 12 hours. What you send yourself is kept encrypted until you delete it or your access is removed: rhythms (the title of the track and the moments of the beats, no music), marks, comments, stickers and private messages, of which the last 200 in a conversation stay. For the list of places in the rhythm game it keeps your points, your experience and your best rounds (the title and the result), and the Discord name you type in, which others see only if you choose so. No user sees who wrote an anonymous comment, the server knows it. The responsible person has the key of the storage, so messages are not end-to-end encrypted. If you allow it, others in NullCloud see your SoundCloud name and can open your profile while the app is open. Your PC keeps the sign-in encrypted by Windows and the title and link of tracks you saved yourself. Music comes straight from SoundCloud, not through this server, and is not saved. Signing out revokes and deletes the access at once. Access unused for 180 days is deleted at the next sign-in of any member. Ask the responsible person to delete the account label. Nothing is shared with anyone but SoundCloud. No ads, payments or tracking.</p>`;
}
