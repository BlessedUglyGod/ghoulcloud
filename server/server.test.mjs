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
