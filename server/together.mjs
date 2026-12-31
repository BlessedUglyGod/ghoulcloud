// Listening together: one queue for a few people. The server keeps the queue and the clock.
// Sound never passes through here, everybody plays from SoundCloud with their own sign-in.
import { Stop } from './core.mjs';

const MEMBERS = 8;
const ITEMS = 100;
const TRACKS = 400;
/** Who has not been heard of for this long is gone. A waiting request lasts HOLD. */
const GONE = 75_000;
const HOLD = 40_000;
/** Everybody needs a moment to load before the first sound. */
const LEAD = 1500;
/** With company nobody starts before all have loaded, or before this is over. Then it takes a moment to tell them. */
const HOLDING = 5000;
const TELL = 450;
const LETTERS = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';

const text = (v, n) => (typeof v === 'string' ? v.replace(/\s+/g, ' ').trim().slice(0, n) : '');
const bad = () => new Stop(400, 'bad_request');
const at = (v, max) => Number.isInteger(v) && v >= 0 && v <= max;

function track(t) {
  if (!t || !/^soundcloud:tracks:\w{1,40}$/.test(t.urn ?? '')) throw bad();
  const link = text(t.link, 400);
  const cover = text(t.cover, 400);
  if (!/^https:\/\/(www\.)?soundcloud\.com\//.test(link)) throw bad();
  return {
    urn: t.urn, title: text(t.title, 200) || '?', artist: text(t.artist, 120), link,
    seconds: at(t.seconds, 86_400) ? t.seconds : null,
    cover: /^https:\/\/i[1-4]\.sndcdn\.com\//.test(cover) ? cover : null,
  };
}

/** @param o.now clock, o.random random text, o.hash one-way label, o.store and o.box as in core.mjs */
export function together(o) {
  const { now, random, hash, store } = o;
  const rooms = new Map(); // code -> room
  const people = new Map(); // account label -> { id, name, visible, seen, room, calls }
  const waiting = new Map(); // account label -> Set of functions that end the wait
  let loaded;

  // A restart of the server must not end the session.
  const load = () => loaded ??= (async () => {
    for (const [name, sealed] of await store.list({ prefix: 'room:' })) {
      const room = await (await o.box).open(name, sealed).catch(() => null);
      if (!room || now() - room.touched > 12 * 3_600_000) await store.delete(name);
      else {
        rooms.set(room.code, room);
        for (const m of Object.values(room.members)) m.seen = now();
      }
    }
  })();
  async function keep(room) {
    room.rev++;
    room.touched = now();
    const name = `room:${await hash(room.code)}`;
    if (!rooms.has(room.code)) return store.delete(name);
    await store.put(name, await (await o.box).seal(name, room));
  }
  function wake(users) {
    for (const u of users) for (const end of waiting.get(u) ?? []) end();
  }
  const everybody = () => [...waiting.keys()];

  async function person(user, body) {
    let p = people.get(user);
    if (!p) people.set(user, p = { id: (await hash(`person ${user}`)).slice(0, 16), name: '', visible: false, calls: new Map(), room: null });
    for (const r of rooms.values()) if (r.members[user]) p.room = r.code;
    const was = `${p.name} ${p.visible} ${p.urn} ${now() - (p.seen ?? 0) < GONE}`;
    p.seen = now();
    if (body.name !== undefined) p.name = text(body.name, 60);
    if (body.visible !== undefined) p.visible = body.visible === true;
    // Which SoundCloud profile this is: only for those who agreed, and only their own.
    if (body.urn !== undefined && body.urn !== p.claim) {
      p.claim = body.urn;
      const fine = /^soundcloud:users:\w{1,40}$/.test(body.urn ?? '');
      p.own = fine && await (await o.box).alias(body.urn) === user ? body.urn : null;
    }
    p.urn = p.visible ? p.own ?? null : null;
    const room = rooms.get(p.room);
    if (room) Object.assign(room.members[user], { seen: p.seen, name: p.name || room.members[user].name });
    if (was !== `${p.name} ${p.visible} ${p.urn} true`) wake(everybody().filter((u) => u !== user));
    return p;
  }
  /** Everybody has loaded it, or the last one who had not is gone. */
  function start(room) {
    const c = room.now;
    if (!c?.hold || !Object.keys(room.members).every((u) => c.hold.includes(u))) return;
    delete c.hold;
    c.since = Math.min(c.since, now() + TELL);
  }
  async function leave(user) {
    const p = people.get(user);
    const room = p && rooms.get(p.room);
    if (p) p.room = null;
    if (!room) return;
    delete room.members[user];
    start(room);
    if (!Object.keys(room.members).length) rooms.delete(room.code);
    await keep(room);
    wake(everybody());
  }
  async function sweep() {
    for (const room of [...rooms.values()]) {
      for (const [u, m] of Object.entries(room.members)) {
        if (now() - m.seen <= GONE) continue;
        if (!people.has(u)) people.set(u, { id: '', name: m.name, visible: false, calls: new Map(), room: room.code });
        await leave(u);
      }
    }
    for (const [u, p] of people) if (now() - (p.seen ?? 0) > 10 * GONE) people.delete(u);
  }

  const size = (room) => room.queue.reduce((n, i) => n + (i.tracks?.length ?? 1), 0);
  const place = (room) => {
    const c = room.now;
    return c ? Math.max(0, c.at + (c.playing ? now() - c.since : 0)) : 0;
  };
  /** The list somebody started goes on by itself: two of its tracks always wait in the queue. */
  function fill(room) {
    room.rest = (room.rest ?? []).slice(0, Math.max(0, TRACKS - size(room)));
    while (room.rest.length && size(room) < 2) room.queue.push({ key: ++room.keys, auto: true, track: room.rest.shift() });
  }
  function begin(room, t) {
    room.turn++;
    room.failed = [];
    if (room.now) room.past = [...room.past, room.now.track].slice(-50);
    const company = Object.keys(room.members).length > 1;
    room.now = t && { track: t, playing: true, at: 0, since: now() + (company ? HOLDING : LEAD), ...(company && { hold: [] }) };
  }
  function advance(room) {
    const first = room.queue[0];
    if (!first) return begin(room, null);
    const t = first.tracks ? first.tracks[first.next++] : first.track;
    if (!first.tracks || first.next >= first.tracks.length) room.queue.shift();
    begin(room, t);
  }
  async function join(user, p, code) {
    const room = rooms.get(text(code, 20).toUpperCase().replace(/[^A-Z0-9]/g, ''));
    if (!room) throw new Stop(404, 'no_session');
    if (room.members[user]) return room;
    if (Object.keys(room.members).length >= MEMBERS) throw new Stop(409, 'session_full');
    await leave(user);
    room.members[user] = { id: p.id, name: p.name, seen: now() };
    p.room = room.code;
    p.calls.clear();
    return room;
  }
  async function open(user, p) {
    if (rooms.has(p.room)) return rooms.get(p.room);
    if (rooms.size >= 50) throw new Stop(503, 'try_later', 60);
    const code = [...crypto.getRandomValues(new Uint8Array(8))].map((b) => LETTERS[b % LETTERS.length]).join('');
    const room = { code, rev: 0, touched: now(), members: {}, queue: [], past: [], now: null, turn: 0, failed: [], keys: 0 };
    rooms.set(code, room);
    return join(user, p, code);
  }

  const ops = {
    /** The first one waited alone with their own music. Now that somebody came it goes on for all, with a few tracks after it. */
    host(room, b, user) {
      if (room.turn || Object.keys(room.members)[0] !== user) return;
      if (!at(b.ms, 86_400_000) || !Number.isInteger(b.when) || !Array.isArray(b.after) || b.after.length > 3) throw bad();
      const [t, after] = [track(b.track), b.after.map(track)];
      // When it was there, by our clock. A guess of the app, so not far from now.
      const since = Math.min(now(), Math.max(b.when, now() - 5000));
      room.turn = 1;
      room.now = { track: t, playing: b.playing === true, at: b.ms, since };
      room.queue = after.map((x) => ({ key: ++room.keys, auto: true, track: x }));
    },
    add(room, b) {
      if (!Array.isArray(b.items) || !b.items.length || b.items.length > 20) throw bad();
      const items = b.items.map((i) => {
        const key = ++room.keys;
        if (!i?.tracks) return { key, track: track(i?.track) };
        if (!Array.isArray(i.tracks) || !i.tracks.length || i.tracks.length > 200) throw bad();
        return { key, title: text(i.title, 120) || '?', tracks: i.tracks.map(track), next: 0 };
      });
      if (room.queue.length + items.length > ITEMS || size({ queue: items }) + size(room) > TRACKS) throw new Stop(409, 'queue_full');
      if (b.after !== undefined) {
        if (!Array.isArray(b.after) || b.after.length > 200) throw bad();
        // Another list: what the last one put here goes, what people put here stays.
        room.rest = b.after.map(track);
        room.queue = room.queue.filter((i) => !i.auto);
      }
      const own = room.queue.findIndex((i) => i.auto);
      if (b.first || b.play) room.queue.unshift(...items);
      else room.queue.splice(own < 0 ? room.queue.length : own, 0, ...items);
      if (b.play || !room.now) advance(room);
    },
    /** Similar tracks, found by one of the listeners when the list runs out. The first answer counts. */
    more(room, b) {
      if (!Array.isArray(b.tracks) || !b.tracks.length || b.tracks.length > 200) throw bad();
      const found = b.tracks.map(track);
      const here = [room.now?.track ?? room.past.at(-1), ...room.queue.map((i) => i.track)];
      if (size(room) + (room.rest?.length ?? 0) > 1 || !here.some((t) => t?.urn === b.seed)) return;
      room.rest = [...(room.rest ?? []), ...found];
      fill(room);
      if (!room.now) advance(room);
    },
    remove(room, b) {
      room.queue = room.queue.filter((i) => i.key !== b.key);
    },
    move(room, b) {
      const from = room.queue.findIndex((i) => i.key === b.key);
      if (from < 0 || !at(b.to, room.queue.length - 1)) return;
      const [item] = room.queue.splice(from, 1);
      delete item.auto; // somebody chose its place
      room.queue.splice(b.to, 0, item);
    },
    jump(room, b) {
      const from = room.queue.findIndex((i) => i.key === b.key);
      if (from < 0) return;
      room.queue.unshift(room.queue.splice(from, 1)[0]);
      advance(room);
    },
    playing(room, b) {
      const c = room.now;
      if (!c || c.playing === !!b.on) return;
      Object.assign(c, { at: place(room), since: now(), playing: !!b.on });
      delete c.hold;
    },
    seek(room, b) {
      if (!room.now || b.turn !== room.turn || !at(b.ms, 86_400_000)) return;
      const company = Object.keys(room.members).length > 1;
      Object.assign(room.now, { at: b.ms, since: now() + (company && room.now.playing ? HOLDING : 0) });
      if (company && room.now.playing) room.now.hold = [];
      else delete room.now.hold;
      room.jump = (room.jump ?? 0) + 1;
    },
    ready(room, b, user) {
      if (b.turn !== room.turn || !room.now?.hold || room.now.hold.includes(user)) return;
      room.now.hold.push(user);
      start(room);
    },
    /** Who listens alone is never corrected: the clock follows them, for those who join later. */
    here(room, b) {
      if (b.turn !== room.turn || !room.now?.playing || Object.keys(room.members).length > 1 || !at(b.ms, 86_400_000)) return;
      Object.assign(room.now, { at: b.ms, since: now() });
      delete room.now.hold;
    },
    // With the turn a press counts once, even when two people press at the same moment.
    next(room, b) {
      if (b.turn === room.turn) advance(room);
    },
    back(room, b) {
      if (b.turn !== room.turn) return;
      if (room.now && place(room) >= 4000 || !room.past.length) return ops.seek(room, { turn: room.turn, ms: 0 });
      const t = room.past.pop();
      if (room.now) room.queue.unshift({ key: ++room.keys, auto: true, track: room.now.track });
      room.now = null;
      begin(room, t);
    },
    /** One listener cannot play this track. It is skipped only when nobody can. */
    failed(room, b, user) {
      if (b.turn !== room.turn) return;
      room.failed = [...new Set([...room.failed, user])];
      if (Object.keys(room.members).every((u) => room.failed.includes(u))) advance(room);
    },
  };

  const view = async (user, p, seen) => ({ ...look(user, p, seen), mail: await o.unread?.(user) ?? 0 });
  function look(user, p, seen) {
    const room = rooms.get(p.room);
    const online = [...people].filter(([u, x]) => u !== user && x.visible && x.name && now() - x.seen < GONE);
    return {
      now: now(), id: p.id,
      people: p.visible ? online.map(([, x]) => ({ id: x.id, name: x.name, busy: !!rooms.get(x.room), urn: x.urn })) : [],
      calls: [...p.calls].filter(([, c]) => rooms.has(c.code)).map(([id, c]) => ({ id, ...c })),
      room: room ? {
        code: room.code, rev: room.rev, turn: room.turn, jump: room.jump ?? 0,
        members: Object.entries(room.members).map(([u, m]) => ({ id: m.id, name: m.name, urn: people.get(u)?.urn })),
        now: room.now && { track: room.now.track, playing: room.now.playing, at: room.now.at, since: room.now.since, hold: !!room.now.hold },
        // Playlists travel once, on the way in. Everybody sees their name and how much is left.
        queue: seen === room.rev ? undefined : room.queue.map((i) => (i.tracks
          ? { key: i.key, title: i.title, left: i.tracks.length - i.next, cover: i.tracks[i.next].cover }
          : { key: i.key, track: i.track })),
      } : null,
    };
  }

  /** `op` from the app. `wait` answers when something changes, at the latest after HOLD. */
  async function act(user, b) {
    await load();
    const p = await person(user, b); // first, so that the caller is not swept away
    await sweep();
    if (b.op === 'wait') {
      const mark = () => {
        const { now: _, ...v } = look(user, p);
        return JSON.stringify(v);
      };
      const before = mark();
      const room = rooms.get(p.room);
      // The app says what it knows. When that is already old, answer at once.
      if (!b.fresh && (b.rev ?? 0) === (room?.rev ?? 0) && (b.code ?? null) === (room?.code ?? null)) {
        await new Promise((resolve) => {
          const set = waiting.get(user) ?? new Set();
          waiting.set(user, set);
          const timer = setTimeout(done, o.hold ?? HOLD);
          function done() {
            clearTimeout(timer);
            set.delete(done);
            if (!set.size) waiting.delete(user);
            resolve();
          }
          set.add(done);
          if (mark() !== before) done();
        });
      }
      return view(user, p, b.rev);
    }
    if (b.op === 'open') await keep(await open(user, p));
    else if (b.op === 'join') await keep(await join(user, p, b.code));
    else if (b.op === 'leave') await leave(user);
    else if (b.op === 'decline') p.calls.delete(b.id);
    else if (b.op === 'call') {
      const [, to] = [...people].find(([u, x]) => u !== user && x.id === b.id && x.visible) ?? [];
      if (!to) throw new Stop(404, 'not_here');
      const room = await open(user, p);
      await keep(room);
      to.calls.set(p.id, { name: p.name, code: room.code });
    } else if (b.op !== 'hello') {
      const room = rooms.get(p.room);
      if (!room) throw new Stop(404, 'no_session');
      if (!Object.hasOwn(ops, b.op)) throw bad();
      const mark = () => JSON.stringify([room.queue, room.now, room.turn, room.jump, room.rest]);
      const rev = mark();
      ops[b.op](room, b, user);
      fill(room);
      if (rev !== mark()) await keep(room);
    }
    if (b.op !== 'hello') wake(everybody().filter((u) => u !== user || b.op !== 'decline'));
    return view(user, p);
  }
  act.wake = wake;
  /** Signed out or taken out by the owner. */
  act.forget = async (user) => {
    await load();
    await leave(user);
    people.delete(user);
    wake([user]);
  };
  return act;
}
