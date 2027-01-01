// Run: node --test server/server.test.mjs
// SoundCloud is replaced by soundcloud.fake.mjs. This proves our rules, not SoundCloud's answers.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { broker, vault } from './core.mjs';
import { fileStore, serve } from './node.mjs';
import { SECRET, soundcloud } from './soundcloud.fake.mjs';
import worker, { SignIn } from './worker.mjs';

const s256 = (s) => createHash('sha256').update(s).digest('base64url');
const secret = () => randomBytes(32).toString('base64url');
const listen = (s) => new Promise((ok) => s.listen(0, '127.0.0.1', () => ok(`http://127.0.0.1:${s.address().port}`)));
const ADMIN = 'fixture-admin-key-long-enough';

async function stage(t, extra = {}) {
  let clock = Date.now();
  const dir = mkdtempSync(join(tmpdir(), 'ghoul-server-'));
  const file = join(dir, 'data.json');
  const { server: sc, world } = soundcloud();
  const origin = await listen(sc);
  const key = randomBytes(32).toString('base64');
  const options = {
    clientId: 'fixture', clientSecret: SECRET, redirect: 'https://broker.example/callback', key, adminKey: ADMIN,
    auth: origin, api: origin, now: () => clock, contact: 'fixture <b>owner</b>', ...extra,
  };
  let app;
  let base;
  const start = async () => {
    app = serve({ ...options, store: fileStore(file) });
    base = await listen(app);
  };
  await start();
  t.after(() => {
    sc.close();
    app.close();
    rmSync(dir, { recursive: true });
  });
  const call = async (method, path, body, bearer) => {
    const r = await fetch(base + path, {
      method, redirect: 'manual', body: body && JSON.stringify(body), headers: bearer ? { authorization: `Bearer ${bearer}` } : {},
    });
    const text = await r.text();
    assert.ok(!text.includes(SECRET) && !text.includes('refresh-'), 'secrets stay on the server');
    return { status: r.status, head: r.headers, text, ...(text.startsWith('{') ? JSON.parse(text) : {}) };
  };
  const invite = async (uses = 1, days = 14) => (await call('POST', '/v1/admin/invites', { uses, days }, ADMIN)).invite;
  const begin = async (code) => {
    const verifier = secret();
    const r = await call('POST', '/v1/login', { challenge: s256(verifier), port: 50123, invite: code });
    return { ...r, verifier };
  };
  /** What the person does in the browser. */
  const browse = async (url, who) => {
    const u = new URL(url);
    u.searchParams.set('as', who);
    const r = await fetch(u, { redirect: 'manual' });
    const cb = new URL(r.headers.get('location'));
    assert.equal(cb.origin, 'https://broker.example');
    const back = await call('GET', cb.pathname + cb.search);
    return { status: back.status, code: cb, to: back.head.get('location') && new URL(back.head.get('location')) };
  };
  const signIn = async (who, code) => {
    const b = await begin(code);
    const w = await browse(b.url, who);
    const error = w.to?.searchParams.get('error');
    if (error) return { error };
    assert.equal(w.to.origin, 'http://127.0.0.1:50123');
    const done = await call('POST', '/v1/login/finish', { login: b.login, verifier: b.verifier, ticket: w.to.searchParams.get('ticket') });
    return { ...done, browser: w };
  };
  const token = (session) => call('POST', '/v1/token', undefined, session);
  const restart = async () => {
    await new Promise((ok) => { app.close(ok); app.closeAllConnections(); });
    await start();
  };
  return { call, invite, begin, browse, signIn, token, restart, world, origin, options, file: () => readFileSync(file, 'utf8'), later: (ms) => { clock += ms; } };
}

test('friends come in with invitations and get only their own tokens', async (t) => {
  const s = await stage(t);
  const code = await s.invite(2);
  const [a, b] = [await s.signIn('ann', code), await s.signIn('bob', code)];
  assert.notEqual(a.session, b.session);
  assert.match((await s.token(a.session)).access_token, /^access-ann/);
  assert.match((await s.token(b.session)).access_token, /^access-bob/);
  for (const x of [a.session, b.session, code, 'access-', 'refresh-', 'ann', 'soundcloud:users', SECRET, ADMIN]) {
    assert.ok(!s.file().includes(x), `the data file must not contain ${x}`);
  }
});
test('without an invitation nobody new gets in and nothing is kept', async (t) => {
  const s = await stage(t);
  assert.equal((await s.signIn('ann')).error, 'invite_needed');
  assert.equal((await s.signIn('ann', 'wrong-code-123')).error, 'invite_invalid');
  assert.deepEqual(s.world.revoked, ['ann', 'ann'], 'the permission is given back');
  assert.equal(s.file(), '{}');
  const code = await s.invite(1);
  assert.ok((await s.signIn('ann', code)).session);
  assert.equal((await s.signIn('bob', code)).error, 'invite_invalid', 'used up');
  s.later(15 * 86_400_000);
  const old = await s.invite(1, 1);
  s.later(2 * 86_400_000);
  assert.equal((await s.signIn('bob', old)).error, 'invite_invalid', 'too old');
});
test('a known person signs out and in again without an invitation', async (t) => {
  const s = await stage(t);
  const a = await s.signIn('ann', await s.invite());
  assert.equal((await s.call('DELETE', '/v1/session', undefined, a.session)).revoked, true);
  assert.deepEqual(s.world.revoked, ['ann']);
  assert.equal((await s.token(a.session)).status, 401);
  assert.match((await s.token((await s.signIn('ann')).session)).access_token, /^access-ann/);
});
test('sessions and half-done sign-ins survive a server restart', async (t) => {
  const s = await stage(t);
  const code = await s.invite(2);
  const a = await s.signIn('ann', code);
  const b = await s.begin(code);
  await s.restart();
  assert.match((await s.token(a.session)).access_token, /^access-ann/);
  const w = await s.browse(b.url, 'bob');
  await s.restart();
  const done = await s.call('POST', '/v1/login/finish', { login: b.login, verifier: b.verifier, ticket: w.to.searchParams.get('ticket') });
  assert.match((await s.token(done.session)).access_token, /^access-bob/);
});
test('a sign-in belongs to the app that started it', async (t) => {
  const s = await stage(t);
  const code = await s.invite(5);
  const one = await s.begin(code);
  const w = await s.browse(one.url, 'ann');
  assert.equal((await s.call('GET', w.code.pathname + w.code.search)).status, 400, 'a state works once');
  const ticket = w.to.searchParams.get('ticket');
  assert.equal((await s.call('POST', '/v1/login/finish', { login: one.login, verifier: one.verifier, ticket: 'guess' })).status, 403);
  assert.equal((await s.call('POST', '/v1/login/finish', { login: one.login, verifier: one.verifier, ticket })).status, 400, 'no second try');
  const two = await s.begin(code);
  const w2 = await s.browse(two.url, 'ann');
  assert.equal((await s.call('POST', '/v1/login/finish', { login: two.login, verifier: secret(), ticket: w2.to.searchParams.get('ticket') })).status, 403);
  assert.ok(!s.file().includes('session:'));
  const three = await s.begin(code);
  const w3 = await s.browse(three.url, 'ann');
  const fin = () => s.call('POST', '/v1/login/finish', { login: three.login, verifier: three.verifier, ticket: w3.to.searchParams.get('ticket') });
  const both = await Promise.all([fin(), fin()]);
  assert.deepEqual(both.map((r) => r.status).sort(), [200, 400], 'a ticket works once even at the same moment');
});
test('declined, expired, forged and doubled returns', async (t) => {
  const s = await stage(t);
  const code = await s.invite(3);
  assert.equal((await s.signIn('no', code)).error, 'declined');
  assert.equal((await s.call('GET', '/callback?code=x&state=forged')).status, 400);
  const b = await s.begin(code);
  const state = new URL(b.url).searchParams.get('state');
  assert.equal((await s.call('GET', `/callback?code=x&state=${state}&state=${state}`)).status, 400);
  s.later(11 * 60_000);
  assert.equal((await s.call('GET', `/callback?code=x&state=${state}`)).status, 400);
});
test('one refresh for many requests, a dead sign-in is forgotten', async (t) => {
  const s = await stage(t);
  const a = await s.signIn('ann', await s.invite());
  const count = () => s.world.log.filter((l) => l === 'POST /oauth/token').length;
  s.later(3_600_000);
  const before = count();
  const all = await Promise.all(Array.from({ length: 8 }, () => s.token(a.session)));
  assert.equal(new Set(all.map((r) => r.access_token)).size, 1);
  assert.equal(count(), before + 1);
  s.later(3_600_000);
  s.world.refresh.clear(); // revoked on soundcloud.com
  assert.equal((await s.token(a.session)).status, 401);
  assert.ok(!s.file().includes('session:'));
});
test('an access token that SoundCloud took back early is replaced, or the sign-in ends', async (t) => {
  const s = await stage(t);
  const a = await s.signIn('ann', await s.invite());
  const first = (await s.token(a.session)).access_token;
  const again = (refused) => s.call('POST', '/v1/token', { refused }, a.session);
  const second = (await again(s256(first))).access_token;
  assert.notEqual(second, first);
  assert.equal((await again(s256(first))).access_token, second, 'an old complaint does not cost another refresh');
  s.world.refresh.clear();
  assert.equal((await again(s256(second))).error, 'sign_in_again');
  assert.ok(!s.file().includes('session:'));
});
test('trouble at SoundCloud does not sign anybody out', async (t) => {
  const s = await stage(t);
  const a = await s.signIn('ann', await s.invite());
  s.later(3_600_000);
  s.world.mode = 'busy';
  const busy = await s.token(a.session);
  assert.deepEqual([busy.status, busy.error, busy.head.get('retry-after')], [429, 'provider_busy', '17']);
  s.world.mode = 'down';
  assert.deepEqual([(await s.token(a.session)).status, (await s.token(a.session)).error], [502, 'provider_unreachable']);
  s.world.mode = 'ok';
  assert.equal((await s.token(a.session)).status, 200);
});
test('the owner sees numbers, not people, and can take an invitation back', async (t) => {
  const s = await stage(t, { maxUsers: 2 });
  assert.equal((await s.call('GET', '/v1/admin')).status, 403);
  assert.equal((await s.call('POST', '/v1/admin/invites', {}, 'fixture-admin-key-long-enougH')).status, 403);
  const [one, two] = [await s.invite(1), await s.invite(2)];
  const [a, b] = [await s.signIn('ann', one), await s.signIn('bob', two)];
  assert.equal((await s.signIn('eve', two)).error, 'full');
  const list = await s.call('GET', '/v1/admin', undefined, ADMIN);
  assert.deepEqual([list.users, list.sessions, list.invites.length], [2, 2, 2]);
  assert.ok(!list.text.includes('ann'));
  assert.ok(list.invites.some((i) => i.code === one), 'the owner can copy a code again');
  assert.ok(!s.file().includes(one), 'but the data file does not show it');
  const id = list.invites.find((i) => i.left === 1).id;
  assert.equal((await s.call('DELETE', `/v1/admin/invites?id=${id}`, undefined, ADMIN)).removed, 1);
  assert.equal((await s.token(b.session)).status, 401);
  assert.equal((await s.token(a.session)).status, 200);
  const none = await stage(t, { adminKey: undefined });
  assert.equal((await none.call('POST', '/v1/admin/invites', {}, 'undefined')).status, 403);
});
test('the owner manages invitations with their own sign-in, friends cannot', async (t) => {
  const s = await stage(t);
  const mine = await s.signIn('ann', await s.invite());
  const first = (await s.call('GET', '/v1/admin', undefined, ADMIN)).invites[0].id;
  assert.equal((await s.call('GET', '/v1/admin', undefined, mine.session)).status, 403);
  assert.equal((await s.token(mine.session)).owner, undefined);
  assert.equal((await s.call('POST', '/v1/admin/owner', { id: first }, mine.session)).status, 403, 'nobody names themselves');
  assert.equal((await s.call('POST', '/v1/admin/owner', { id: first }, ADMIN)).status, 200);
  assert.equal((await s.token(mine.session)).owner, true);
  const made = await s.call('POST', '/v1/admin/invites', { uses: 2, days: 7, label: '  для   Вани ' }, mine.session);
  assert.equal(made.invites.find((i) => i.id === made.id).label, 'для Вани');
  const bob = await s.signIn('bob', made.invite);
  for (const [m, p, b] of [['GET', '/v1/admin'], ['POST', '/v1/admin/invites', {}], ['PATCH', '/v1/admin/invites', { id: made.id, left: 9 }], ['DELETE', `/v1/admin/invites?id=${made.id}`]]) {
    assert.equal((await s.call(m, p, b, bob.session)).status, 403, `${m} by a friend`);
  }
  // Change places, term and label.
  const patch = (b) => s.call('PATCH', '/v1/admin/invites', { id: made.id, ...b }, mine.session);
  let row = (await patch({ left: 0 })).invites.find((i) => i.id === made.id);
  assert.deepEqual([row.left, row.joined, row.active], [0, 1, 1]);
  assert.equal((await s.signIn('eve', made.invite)).error, 'invite_invalid');
  assert.equal((await patch({ left: 99 })).status, 400);
  assert.equal((await patch({ days: 0 })).status, 400);
  assert.equal((await s.call('PATCH', '/v1/admin/invites', { id: 'nope' }, mine.session)).status, 404);
  await patch({ left: 1, days: 1, label: 'x' });
  s.later(2 * 86_400_000);
  assert.equal((await s.signIn('eve', made.invite)).error, 'invite_invalid', 'the new term holds');
  await patch({ days: 30 });
  assert.ok((await s.signIn('eve', made.invite)).session);
  // Only the code goes, the people stay. Then the people go as well.
  let left = await s.call('DELETE', `/v1/admin/invites?id=${made.id}&keep=1`, undefined, mine.session);
  assert.equal(left.removed, 0);
  assert.equal((await s.token(bob.session)).status, 200);
  left = await s.call('DELETE', `/v1/admin/invites?id=${made.id}`, undefined, mine.session);
  assert.equal(left.removed, 2);
  assert.equal((await s.token(bob.session)).status, 401);
  // The owner cannot lock themselves out.
  assert.equal((await s.call('DELETE', `/v1/admin/invites?id=${first}`, undefined, mine.session)).removed, 0);
  assert.equal((await s.token(mine.session)).owner, true);
});
test('codes from before the list are put back by whoever knows them', async (t) => {
  const s = await stage(t);
  const code = await s.invite();
  const rows = JSON.parse(s.file());
  const name = Object.keys(rows)[0];
  const { id } = rows[name];
  const put = (c) => s.call('PATCH', '/v1/admin/invites', { id, code: c }, ADMIN);
  assert.equal((await put('some-other-code')).status, 400);
  assert.equal((await put(code)).invites[0].code, code);
});
const song = (i, extra) => ({ urn: `soundcloud:tracks:${i}`, title: `Song ${i}`, artist: 'Fixture', seconds: 60, link: `https://soundcloud.com/fixture/${i}`, cover: null, ...extra });
async function pair(t, extra) {
  const s = await stage(t, extra);
  const code = await s.invite(3);
  const [a, b] = [(await s.signIn('ann', code)).session, (await s.signIn('bob', code)).session];
  const say = (who) => (op, more) => s.call('POST', '/v1/together', { op, ...more }, who);
  return { s, code, a: say(a), b: say(b), bob: b };
}
test('together: one queue, one clock, both change it', async (t) => {
  const { s, a, b } = await pair(t);
  assert.equal((await s.call('POST', '/v1/together', { op: 'open' })).status, 401);
  assert.equal((await a('add', { items: [{ track: song(1) }] })).error, 'no_session');
  const { room } = await a('open', { name: 'ann' });
  assert.match(room.code, /^[A-Z2-9]{8}$/);
  assert.equal((await b('join', { code: 'WRONG234', name: 'bob' })).error, 'no_session');
  const spaced = `${room.code.slice(0, 4).toLowerCase()}-${room.code.slice(4)} `;
  assert.deepEqual((await b('join', { code: spaced, name: 'bob' })).room.members.map((m) => m.name), ['ann', 'bob']);
  let r = (await b('add', { items: [{ track: song(1) }, { title: 'List', tracks: [song(2), song(3), song(4)] }, { track: song(5) }] })).room;
  assert.deepEqual([r.now.track.title, r.now.playing, r.queue.length], ['Song 1', true, 2], 'the first one starts by itself');
  assert.deepEqual([r.queue[0].title, r.queue[0].left, r.queue[0].tracks], ['List', 3, undefined], 'a playlist is one block');
  assert.ok(r.now.since > (await a('hello')).now, 'a moment to load');
  // The other one moves, both press next at the same time: it counts once.
  r = (await a('move', { key: r.queue[1].key, to: 0 })).room;
  assert.equal(r.queue[0].track.title, 'Song 5');
  const turn = r.turn;
  await Promise.all([a('next', { turn }), b('next', { turn })]);
  r = (await a('hello')).room;
  assert.deepEqual([r.now.track.title, r.queue.length], ['Song 5', 1]);
  // Into the block and through it.
  r = (await b('next', { turn: r.turn })).room;
  assert.deepEqual([r.now.track.title, r.queue[0].left], ['Song 2', 2]);
  r = (await a('back', { turn: r.turn })).room;
  assert.deepEqual([r.now.track.title, r.queue[0].track.title], ['Song 5', 'Song 2']);
  r = (await a('jump', { key: r.queue[1].key })).room;
  assert.deepEqual([r.now.track.title, r.queue[0].title, r.queue[0].left], ['Song 3', 'List', 1]);
  r = (await a('remove', { key: r.queue[0].key })).room;
  assert.deepEqual(r.queue.map((i) => i.track?.title), ['Song 2'], 'the block goes as a whole');
  // Pause keeps the place, play goes on from it.
  s.later(15_000);
  r = (await b('playing', { on: false })).room;
  assert.deepEqual([r.now.playing, r.now.at], [false, 10_000]);
  s.later(5000);
  r = (await a('playing', { on: true })).room;
  assert.equal(r.now.at, 10_000);
  r = (await a('seek', { turn: r.turn, ms: 42_000 })).room;
  assert.equal(r.now.at, 42_000);
  assert.equal((await b('back', { turn: r.turn })).room.now.at, 0, 'late in a track back means its start');
  // One who cannot play waits, a track nobody can play is skipped.
  assert.equal((await a('failed', { turn: r.turn })).room.now.track.title, 'Song 3');
  assert.equal((await b('failed', { turn: r.turn })).room.now.track.title, 'Song 2');
});
test('together: the music of the one who waits goes on', async (t) => {
  const { a, b } = await pair(t);
  const code = (await a('open')).room.code;
  let v = await a('hello');
  assert.deepEqual([v.room.turn, v.room.now, v.room.queue], [0, null, []]);
  await b('join', { code });
  const mine = { track: song(1), ms: 42_000, when: v.now, playing: true, after: [song(2), song(3), song(4)] };
  assert.equal((await b('host', mine)).room.turn, 0, 'only the first one');
  assert.equal((await a('host', { ...mine, after: [2, 3, 4, 5].map(song) })).status, 400);
  v = await a('host', mine);
  assert.deepEqual([v.room.turn, v.room.now.track.urn, v.room.now.at, v.room.now.playing, v.room.now.hold], [1, song(1).urn, 42_000, true, false]);
  assert.deepEqual(v.room.queue.map((i) => i.track.urn), [2, 3, 4].map((n) => song(n).urn));
  assert.equal((await a('host', { ...mine, track: song(9) })).room.now.track.urn, song(1).urn, 'once');
});
test('together: a common start', async (t) => {
  const { s, a, b } = await pair(t);
  const { room } = await a('open', { name: 'ann' });
  let r = (await a('add', { items: [{ track: song(1) }], play: true })).room;
  assert.equal(r.now.hold, false, 'nobody to wait for');
  s.later(3000);
  r = (await a('here', { turn: r.turn, ms: 700 })).room;
  assert.deepEqual([r.now.at, r.jump], [700, 0], 'the clock follows, nobody jumps');
  await b('join', { code: room.code, name: 'bob' });
  r = (await a('here', { turn: r.turn, ms: 9000 })).room;
  assert.equal(r.now.at, 700, 'not in company');
  const first = await b('add', { items: [{ track: song(2) }], play: true });
  assert.equal(first.room.now.hold, true);
  const turn = first.room.turn;
  s.later(800);
  assert.equal((await a('ready', { turn })).room.now.hold, true);
  assert.equal((await a('ready', { turn })).room.now.hold, true, 'one of them, twice');
  const go = await b('ready', { turn });
  assert.equal(go.room.now.hold, false);
  assert.ok(go.room.now.since - go.now <= 450 && go.room.now.since > go.now);
  const next = (await a('next', { turn })).room;
  assert.equal(next.now, null);
  const third = (await a('add', { items: [{ track: song(3) }], play: true })).room;
  await a('ready', { turn: third.turn });
  await b('leave');
  assert.equal((await a('hello')).room.now.hold, false, 'who had not loaded is gone');
});
test('together: the list goes on by itself', async (t) => {
  const { a, b } = await pair(t);
  const { room } = await a('open', { name: 'ann' });
  await b('join', { code: room.code, name: 'bob' });
  const names = (r) => [r.now?.track.title, ...r.queue.map((i) => i.track?.title ?? i.title)].map((x) => x?.replace('Song ', ''));
  const play = (who, i, after) => who('add', { items: [{ track: song(i) }], play: true, after: after.map((n) => song(n)) });
  let r = (await play(a, 1, [2, 3, 4, 5])).room;
  assert.deepEqual(names(r), ['1', '2', '3'], 'two wait, the rest is behind them');
  r = (await b('next', { turn: r.turn })).room;
  assert.deepEqual(names(r), ['2', '3', '4']);
  // What people add goes before the list, and stays when somebody starts another one.
  r = (await b('add', { items: [{ track: song(9) }] })).room;
  assert.deepEqual(names(r), ['2', '9', '3', '4']);
  r = (await play(b, 20, [21])).room;
  assert.deepEqual(names(r), ['20', '9', '21']);
  const more = (who, seed, ...n) => who('more', { seed: `soundcloud:tracks:${seed}`, tracks: n.map((i) => song(i)) });
  assert.deepEqual(names((await more(a, 20, 30)).room), ['20', '9', '21'], 'enough is left');
  r = (await a('next', { turn: r.turn })).room;
  r = (await a('next', { turn: r.turn })).room;
  assert.deepEqual(names(r), ['21']);
  assert.deepEqual(names((await more(a, 20, 30)).room), ['21'], 'found for something that has gone');
  await more(a, 21, 30, 31, 32);
  r = (await more(b, 21, 40, 41)).room;
  assert.deepEqual(names(r), ['21', '30', '31'], 'the first answer counts');
  // They came after the last track had ended: the music goes on.
  r = (await play(a, 50, [])).room;
  r = (await a('next', { turn: r.turn })).room;
  assert.equal(r.now, null);
  assert.deepEqual(names((await more(b, 50, 51, 52)).room), ['51', '52']);
  assert.equal((await a('more', { seed: 'x', tracks: [{}] })).status, 400);
});
test('together: finding each other, waiting, leaving', async (t) => {
  const { s, a, b, code, bob } = await pair(t, { hold: 300 });
  await b('hello', { name: 'bob', visible: false });
  assert.deepEqual((await a('hello', { name: 'ann', visible: true })).people, [], 'who did not agree is not shown');
  const quick = Date.now();
  const waits = a('wait', { rev: 0 });
  await new Promise((ok) => setTimeout(ok, 60));
  assert.deepEqual((await b('hello', { visible: true })).people.map((p) => p.name), ['ann']);
  const seen = (await waits).people;
  assert.ok(Date.now() - quick < 280, 'answered at once');
  assert.equal(seen[0].name, 'bob');
  // The profile is shown only when it is really theirs, and only while they agree.
  await b('hello', { urn: 'soundcloud:users:ann' });
  assert.equal((await a('hello')).people[0].urn, null);
  await b('hello', { urn: 'soundcloud:users:bob' });
  assert.equal((await a('hello')).people[0].urn, 'soundcloud:users:bob');
  assert.ok(!JSON.stringify(seen).includes('soundcloud'));
  const ring = b('wait', { rev: 0 });
  await new Promise((ok) => setTimeout(ok, 60));
  const mine = (await a('call', { id: seen[0].id })).room;
  const calls = (await ring).calls;
  assert.deepEqual([calls[0].name, calls[0].code], ['ann', mine.code]);
  const joined = await b('join', { code: calls[0].code });
  assert.deepEqual([joined.calls.length, joined.room.members.length], [0, 2]);
  // Nothing new: the answer comes after the hold and leaves the known queue out.
  const quiet = await b('wait', { rev: joined.room.rev, code: mine.code });
  assert.equal(quiet.room.queue, undefined);
  // The queue is sealed on disk and survives a restart of the server.
  await a('add', { items: [{ track: song(7) }] });
  for (const x of ['Song 7', mine.code, '"ann"', '"bob"']) assert.ok(!s.file().includes(x), x);
  await s.restart();
  const back = await a('hello', { name: 'ann' });
  assert.deepEqual([back.room.now.track.title, back.room.members.length], ['Song 7', 2]);
  // Whoever goes silent is gone, the last one closes the session.
  s.later(80_000);
  assert.deepEqual((await a('hello')).room.members.map((m) => m.name), ['ann']);
  await a('leave');
  assert.ok(!s.file().includes('room:'));
  assert.equal((await b('join', { code: mine.code })).error, 'no_session');
  // Taken out by the owner: out of the session as well.
  const again = (await b('open', { name: 'bob' })).room.code;
  const id = (await s.call('GET', '/v1/admin', undefined, ADMIN)).invites.find((i) => i.code === code).id;
  await s.call('DELETE', `/v1/admin/invites?id=${id}`, undefined, ADMIN);
  assert.equal((await s.call('POST', '/v1/together', { op: 'hello' }, bob)).status, 401);
  assert.ok(!s.file().includes('room:'), again);
});
test('together: bad input and limits', async (t) => {
  const { a } = await pair(t);
  await a('open', { name: '  a\n b  ' });
  for (const items of [undefined, [], [{}], [{ track: song(1, { urn: 'x' }) }], [{ track: song(1, { link: 'https://evil.example/' }) }], [{ title: 'x', tracks: [] }]]) {
    assert.equal((await a('add', { items })).status, 400);
  }
  for (const op of ['nonsense', 'constructor', '__proto__']) assert.equal((await a(op)).status, 400);
  const r = (await a('add', { items: [{ track: song(1, { cover: 'https://evil.example/a.jpg', title: 'x'.repeat(999) }) }] })).room;
  assert.deepEqual([r.now.track.cover, r.now.track.title.length, r.members[0].name], [null, 200, 'a b']);
  const list = (n) => ({ title: 'l', tracks: Array.from({ length: n }, (_, i) => song(i)) });
  assert.equal((await a('add', { items: [list(200), list(190)] })).status, 200);
  assert.equal((await a('add', { items: [list(20)] })).error, 'queue_full');
});
test('club: rhythms, marks and comments', async (t) => {
  const { s, bob } = await pair(t);
  const code = await s.invite(2);
  const ann = (await s.signIn('ann', code)).session;
  const say = (who, name) => (op, more) => s.call('POST', '/v1/club', { op, name, urn: `soundcloud:users:${name}`, ...more }, who);
  const [a, b] = [say(ann, 'ann'), say(bob, 'bob')];
  assert.equal((await s.call('POST', '/v1/club', { op: 'songs' })).status, 401);
  const hits = [[100, 50, 1], [600, 90, 2], [1100, 50, 1], [1600, 50, 1]];
  const made = { title: 'Night  Bus (Remix)', artist: 'Fixture', seconds: 120, maker: 'Own', bpm: 0, hits };
  for (const wrong of [{ hits: hits.slice(1) }, { hits: [...hits].reverse() }, { hits: [[1, 2]] }, { title: ' ' }, { maker: 'x' }, { seconds: -1 }]) {
    assert.equal((await a('publish', { ...made, ...wrong })).status, 400);
  }
  const m = (await a('publish', made)).map;
  assert.deepEqual([m.by.name, m.by.urn, m.mine, m.count], ['ann', 'soundcloud:users:ann', true, 4]);
  // Somebody else has the same song under a slightly different name.
  const found = (await b('maps', { title: 'night bus remix', artist: 'FIXTURE', seconds: 121 })).maps;
  assert.deepEqual([found.length, found[0].id, found[0].mine], [1, m.id, false]);
  assert.equal((await b('maps', { title: 'night bus remix', artist: 'fixture', seconds: 150 })).maps.length, 0, 'another version of it');
  assert.deepEqual((await b('map', { id: m.id })).hits, hits);
  await b('played', { id: m.id });
  assert.deepEqual((await b('songs')).songs.map((x) => [x.title, x.maps, x.plays]), [['Night Bus (Remix)', 1, 1]]);
  // For a track of SoundCloud, and one that is a map of OSU: that one is only named.
  const hard = (await a('publish', { ...made, title: 'Day Tram', genre: 'Phonk', cloud: '77', hard: 4.26 })).map;
  assert.deepEqual([hard.cloud, hard.genre, hard.hard], ['77', 'Phonk', 4.5]);
  const osu = { set: 7, map: 70, shift: -120, creator: 'Mapper', version: 'Hard', places: 'secret' };
  const theirs = await b('publish', { ...made, title: 'Day Tram', osu, count: 99 });
  assert.deepEqual([theirs.map.osu, theirs.map.count], [{ set: 7, map: 70, shift: -120, creator: 'Mapper', version: 'Hard' }, 99]);
  assert.deepEqual((await a('map', { id: theirs.map.id })).hits, []);
  assert.equal((await a('publish', { ...made, title: 'Day Tram', osu, count: 99 })).map.id, theirs.map.id, 'no second one of the same');
  assert.equal((await b('publish', made)).map.id, m.id);
  for (const wrong of [{ cloud: '7/7' }, { osu: { ...osu, map: 0 }, count: 9 }, { osu, count: 1 }]) assert.equal((await a('publish', { ...made, ...wrong })).status, 400);
  const names = async (more) => (await b('songs', more)).songs.map((x) => x.title);
  assert.deepEqual(await names({ sort: 'new', q: 'tram fix' }), ['Day Tram']);
  assert.deepEqual([await names({ genre: 'phonk' }), await names({ sort: 'hard' }), await names({ q: 'zzz' })], [['Day Tram'], ['Day Tram', 'Night Bus (Remix)'], []]);
  assert.deepEqual((await b('songs')).genres, ['phonk']);
  assert.equal((await b('songs', { sort: 'x' })).status, 400);
  for (const x of [hard, theirs.map]) await (x === hard ? a : b)('unpublish', { id: x.id });
  // Half a star, counted once however often it is changed. Not for oneself.
  await b('vote', { id: m.id, stars: 5 });
  const v = (await b('vote', { id: m.id, stars: 0.5, like: -1 })).map;
  assert.deepEqual([v.stars, v.marks, v.dislikes, v.my], [0.5, 1, 1, { like: -1, stars: 0.5 }]);
  assert.equal((await b('vote', { id: m.id, stars: 0.3 })).status, 400);
  assert.equal((await a('vote', { id: m.id, stars: 5 })).error, 'own_map');
  // Comments: with a name, without one, an answer, a sticker.
  const png = `iVBORw0KGgo${'A'.repeat(60)}`;
  const pic = (await b('addsticker', { png })).id;
  assert.equal((await a('sticker', { id: pic })).png, png);
  assert.equal((await b('addsticker', { png: '<svg>' })).status, 400);
  let rows = (await b('say', { id: m.id, text: 'who made this', anon: true })).says;
  assert.deepEqual([rows[0].by, rows[0].mine], [null, true]);
  rows = (await a('say', { id: m.id, text: '', sticker: pic, to: rows[0].id })).says;
  assert.deepEqual([rows[1].to, rows[1].sticker, rows[1].by.name, rows[0].by, rows[0].mine], [rows[0].id, pic, 'ann', null, false]);
  assert.ok(!JSON.stringify(rows[0]).includes('bob'), 'nothing tells who it was');
  assert.equal((await a('say', { id: m.id, text: ' ' })).status, 400);
  assert.equal((await a('say', { id: m.id, text: 'x', to: 'not-there-1' })).status, 404);
  assert.equal((await a('unsay', { id: m.id, say: rows[0].id })).error, 'not_your_own');
  // Shut out without a name: gone for ann, and bob's next one as well.
  assert.equal((await a('report', { id: m.id, say: rows[0].id, block: true })).says.length, 1);
  await b('say', { id: m.id, text: 'again', anon: true });
  assert.equal((await a('says', { id: m.id })).says.length, 1);
  assert.equal((await b('unpublish', { id: m.id })).error, 'not_your_own');
  for (const x of ['who made this', 'Night', '"ann"', png]) assert.ok(!s.file().includes(x), `${x} is sealed`);
  await a('unpublish', { id: m.id });
  assert.equal((await b('says', { id: m.id })).error, 'gone');
  assert.ok(!/"(map|hits|vote|say|song):/.test(s.file()));
  assert.equal((await b('songs')).songs.length, 0);
});
const packed = (list) => {
  const out = [];
  let last = [];
  for (const row of list) {
    row.forEach((v, i) => {
      const d = v - (last[i] ?? 0);
      let z = (d << 1 ^ d >> 31) >>> 0;
      for (; z > 127; z >>>= 7) out.push(z & 127 | 128);
      out.push(z);
    });
    last = row;
  }
  return btoa(String.fromCharCode(...out));
};
test('club: points and places', async (t) => {
  const { s, bob } = await pair(t);
  const code = await s.invite(2);
  const ann = (await s.signIn('ann', code)).session;
  const say = (who, name) => (op, more) => s.call('POST', '/v1/club', { op, name, urn: `soundcloud:users:${name}`, ...more }, who);
  const [a, b] = [say(ann, 'ann'), say(bob, 'bob')];
  const circles = Array.from({ length: 80 }, (_, i) => [1000 + i * 400, (100 + i % 5 * 50) * 1024, (125 + i % 3 * 37) * 1024, 1]);
  const played = (slip, skip) => packed(circles.filter((_, i) => i % 10 >= skip).map(([ms, x, y], i) => [ms + slip, 88 + i % 2 * 2, x / 128 + 9, y / 128]));
  const round = { circles: packed(circles), taps: played(5, 0), radius: 39, level: 1, maker: 'Auto', title: 'Night Bus', artist: 'Fixture' };
  assert.equal((await a('talks')).rank, null);
  const first = await a('score', round);
  assert.deepEqual([first.gain.counted, first.rank.place, first.rank.plays, first.gain.plus], [true, 1, 1, first.rank.pp]);
  assert.ok(first.gain.pp >= 5 && first.gain.pp < 90, String(first.gain.pp));
  assert.equal(first.gain.score, circles.reduce((n, _, i) => n + 300 + Math.floor(300 * i / 25), 0));
  assert.equal((await a('score', round)).status, 429, 'faster than the music');
  // Worse play, other presses, the same song again.
  const worse = await b('score', { ...round, taps: played(70, 1) });
  assert.deepEqual([worse.rank.place, worse.rank.people], [2, 2]);
  assert.ok(worse.gain.pp < first.gain.pp);
  s.later(60_000);
  const again = await a('score', { ...round, taps: played(70, 1) });
  assert.deepEqual([again.gain.plus, again.rank.pp, again.rank.plays], [0, first.rank.pp, 2]);
  // One's own shared rhythm gives no points, that of somebody else does. A map of OSU has a fingerprint.
  s.later(60_000);
  const hits = circles.map(([ms]) => [ms, 60, 1]);
  const m = (await a('publish', { title: 'Day Tram', artist: 'Fixture', seconds: 60, maker: 'Own', bpm: 0, hits })).map;
  assert.equal((await a('score', { ...round, map: m.id, maker: 'Own' })).gain.counted, false);
  assert.equal((await b('score', { ...round, map: m.id, maker: 'Own' })).gain.counted, true);
  s.later(60_000);
  assert.equal((await a('score', { ...round, osu: 70, shift: 0 })).gain.counted, true);
  assert.equal((await b('score', { ...round, osu: 70, shift: 10 })).gain.counted, false);
  s.later(60_000);
  for (const wrong of [{ circles: '%%' }, { circles: packed(circles.slice().reverse()) }, { taps: 7 }, { radius: 600 }, { level: 9 }]) assert.equal((await a('score', { ...round, ...wrong })).status, 400);
  // The list shows a name until its owner chooses more.
  let top = await b('top');
  assert.deepEqual(top.top.map((x) => [x.place, x.with.urn, x.discord]), [[1, null, ''], [2, null, '']]);
  assert.equal((await b('profile', { show: 'discord', discord: 'no spaces here' })).status, 400);
  await b('profile', { show: 'discord', discord: '@bob.by' });
  top = await a('profile', { show: 'soundcloud' });
  assert.deepEqual(top.top.map((x) => [x.with.urn, x.discord]).sort(), [['soundcloud:users:ann', ''], [null, 'bob.by']].sort());
  assert.equal((await a('talks')).rank.place, (top.top.find((x) => x.mine)).place);
  assert.ok(!s.file().includes('bob.by'));
});
test('club: a rhythm takes little room', async () => {
  const { pack, unpack } = await import('./club.mjs');
  const hits = Array.from({ length: 600 }, (_, i) => [i * 331 + i % 7, i % 101, i % 8 + 1]);
  hits.push([7_200_000, 100, 8]);
  assert.deepEqual(unpack(pack(hits)), hits);
  assert.ok(pack(hits).length < 3300, String(pack(hits).length));
});
test('club: messages between two people', async (t) => {
  const { s, bob, a: annTogether } = await pair(t, { hold: 300 });
  const code = await s.invite(3);
  const [ann, eve] = [(await s.signIn('ann', code)).session, (await s.signIn('demo', code)).session];
  const say = (who, name) => (op, more) => s.call('POST', '/v1/club', { op, name, urn: `soundcloud:users:${name}`, ...more }, who);
  const [a, b, e] = [say(ann, 'ann'), say(bob, 'bob'), say(eve, 'demo')];
  await Promise.all([a('talks'), b('talks'), e('talks')]);
  const to = (await a('find', { who: 'soundcloud:users:bob' })).person;
  assert.equal(to.name, 'bob');
  assert.equal((await a('find', { who: 'soundcloud:users:nobody' })).person, null);
  assert.equal((await a('write', { with: 'nobody-here-1', text: 'x' })).error, 'not_here');
  // An open window hears of it at once.
  await s.call('POST', '/v1/together', { op: 'hello', name: 'bob', visible: true }, bob);
  const waits = s.call('POST', '/v1/together', { op: 'wait', rev: 0 }, bob);
  await new Promise((ok) => setTimeout(ok, 60));
  await a('write', { with: to.id, text: 'hi  bob' });
  assert.equal((await waits).mail, 1);
  const me = (await b('talks')).talks[0];
  assert.deepEqual([me.with.name, me.last, me.unread], ['ann', 'hi bob', 1]);
  const read = await b('talk', { with: me.with.id });
  assert.deepEqual(read.lines.map((l) => [l.text, l.mine]), [['hi bob', false]]);
  assert.equal((await s.call('POST', '/v1/together', { op: 'hello' }, bob)).mail, 0);
  const back = await b('write', { with: me.with.id, text: 'yo' });
  assert.equal(back.lines.length, 2);
  assert.equal((await b('unwrite', { with: me.with.id, line: back.lines[0].id })).error, 'not_your_own');
  assert.equal((await b('unwrite', { with: me.with.id, line: back.lines[1].id })).lines.length, 1);
  assert.equal((await b('switch', { what: 'rhythm', on: false })).error, 'not_allowed');
  assert.deepEqual((await b('talks')).off, []);
  // A challenge travels with a line and goes with it.
  const sent = (await b('write', { with: me.with.id, text: 'Night Bus, 777', ghost: '{"chart":"secret beat"}' })).lines.at(-1);
  assert.deepEqual([sent.text, sent.ghost], ['Night Bus, 777', true]);
  const line = sent.id;
  assert.equal((await a('ghost', { with: to.id, line })).ghost, '{"chart":"secret beat"}');
  assert.equal((await e('ghost', { with: to.id, line })).error, 'gone');
  assert.equal((await b('write', { with: me.with.id, text: 'x', ghost: 'x' })).status, 400);
  assert.ok(!s.file().includes('secret beat'));
  await b('unwrite', { with: me.with.id, line });
  assert.ok(!s.file().includes('"ghost:'));
  // A third person sees nothing of it.
  assert.equal((await e('talks')).talks.length, 0);
  assert.equal((await e('talk', { with: to.id })).lines.length, 0);
  await b('block', { with: me.with.id, on: true });
  assert.equal((await a('write', { with: to.id, text: 'x' })).error, 'blocked');
  await b('block', { with: me.with.id, on: false });
  assert.equal((await a('write', { with: to.id, text: 'x' })).status, 200);
  assert.ok(!s.file().includes('hi bob') && annTogether);
});
test('unused sessions are revoked after 180 days', async (t) => {
  const s = await stage(t);
  const code = await s.invite(2);
  const [a, b] = [await s.signIn('ann', code), await s.signIn('bob', code)];
  s.later(100 * 86_400_000);
  assert.equal((await s.token(b.session)).status, 200);
  s.later(100 * 86_400_000);
  await s.begin();
  assert.equal((await s.token(a.session)).status, 401);
  assert.equal((await s.token(b.session)).status, 200);
  assert.deepEqual(s.world.revoked, ['ann']);
});
test('floods, bad input, privacy page, sealed rows', async (t) => {
  const s = await stage(t);
  for (const body of [{}, { challenge: 'x', port: 50123 }, { challenge: 'a'.repeat(43), port: 80 }, { challenge: 'a'.repeat(43), port: 50123, invite: '<x>' }]) {
    assert.equal((await s.call('POST', '/v1/login', body)).status, 400);
  }
  assert.equal((await s.call('POST', '/v1/login', { challenge: 'a'.repeat(5000) })).status, 413);
  assert.equal((await s.call('GET', '/constructor')).status, 404);
  for (let i = 0; i < 6; i++) await s.begin();
  const r = await s.begin();
  assert.deepEqual([r.status, r.error], [429, 'slow_down']);
  assert.ok(Number(r.head.get('retry-after')) > 0);
  const page = await s.call('GET', '/privacy');
  assert.ok(page.text.includes('fixture &#60;b&#62;owner') && page.head.get('content-type').startsWith('text/html'));
  const v = await vault(randomBytes(32).toString('base64'));
  const row = await v.seal('session:ann', { a: 1 });
  assert.deepEqual(await v.open('session:ann', row), { a: 1 });
  await assert.rejects(v.open('session:bob', row));
  await assert.rejects(vault('c2hvcnQ='));
});
test('the Cloudflare wrapper: same handler, https only', async (t) => {
  // Durable Object storage has the same four methods. This does not run Cloudflare itself.
  const s = await stage(t);
  const rows = new Map();
  const storage = {
    get: async (k) => rows.get(k), put: async (k, v) => void rows.set(k, v), delete: async (k) => rows.delete(k),
    list: async ({ prefix }) => new Map([...rows].filter(([k]) => k.startsWith(prefix))),
  };
  const env = { SC_CLIENT_ID: 'x', SC_CLIENT_SECRET: 'x', SC_REDIRECT: 'https://b.example/callback', BROKER_KEY: s.options.key, ADMIN_KEY: ADMIN };
  const one = new SignIn({ storage }, env);
  env.SIGN_IN = { idFromName: (n) => n, get: (n) => (assert.equal(n, 'one'), one) };
  assert.equal((await worker.fetch(new Request('http://b.example/health'), env)).status, 403);
  assert.equal((await (await worker.fetch(new Request('https://b.example/health'), env)).json()).ok, true);
  const made = await worker.fetch(new Request('https://b.example/v1/admin/invites', { method: 'POST', headers: { authorization: `Bearer ${ADMIN}` }, body: '{}' }), env);
  assert.equal(made.status, 200);
  assert.equal(rows.size, 1);
  assert.ok(broker);
});

test('circles between the hits are the same as in the app', async () => {
  const { fill } = await import('./judge.mjs');
  const hits = [[1000, 80, 1], [1481, 40, 1], [1721, 60, 1], [6000, 80, 1]];
  const at = (level) => fill(hits, level, 125.1).map((h) => h[0]);
  assert.deepEqual(at(0), [1000, 1481, 1721, 6000]);
  assert.deepEqual(at(1), [1000, 1240, 1481, 1721, 6000]);
  assert.deepEqual(at(3), [1000, 1120, 1240, 1360, 1481, 1721, 6000]);
  assert.deepEqual(at(5), [1000, 1120, 1240, 1360, 1481, 1601, 1721, 6000]);
  assert.deepEqual(at(6), [1000, 1060, 1120, 1180, 1240, 1300, 1360, 1420, 1481, 1601, 1721, 6000]);
  assert.equal(fill(hits, 6, 0), hits);
});
