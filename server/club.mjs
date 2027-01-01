// What listeners make and say: rhythms for the game, marks and comments on them, stickers, messages.
// No music is here and nothing from SoundCloud: a rhythm is a list of moments. Every row is sealed.
import { Stop } from './core.mjs';
import { fill, GAP, judge, kept, levelOf, points, total } from './judge.mjs';

const MAPS = 60; // of one person
const HITS = 6000;
const SAYS = 300; // under one rhythm
const LINES = 200; // kept of one conversation
const STICKER = 50_000; // letters of base64
const GHOST = 100_000; // letters of a challenge
const PAGE = 40; // songs in one answer
const DAY = 86_400_000;

const text = (v, n) => (typeof v === 'string' ? v.replace(/[^\S\n]+/g, ' ').replace(/\n{3,}/g, '\n\n').trim().slice(0, n) : '');
const line = (v, n) => text(v, n).replace(/\s+/g, ' ');
const bad = () => new Stop(400, 'bad_request');
const num = (v, max) => Number.isInteger(v) && v >= 0 && v <= max;
const isId = (v) => typeof v === 'string' && /^[\w-]{8,24}$/.test(v);
/** The same song in two folders has the same words in its name, whatever stands between them. */
const plain = (v) => line(v, 200).toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Four bytes for a hit instead of a dozen letters: the way from the last one, then strength and keys. */
export function pack(hits) {
  const out = [];
  let last = 0;
  for (const [ms, force, keys] of hits) {
    for (let v of [ms - last, force * 8 + keys - 1]) {
      for (; v > 127; v >>>= 7) out.push(v & 127 | 128);
      out.push(v);
    }
    last = ms;
  }
  let s = '';
  for (const b of out) s += String.fromCharCode(b);
  return btoa(s);
}
export function unpack(packed) {
  const nums = [];
  let v = 0, shift = 0;
  for (const c of atob(packed)) {
    const b = c.charCodeAt(0);
    v |= (b & 127) << shift;
    if (b > 127) shift += 7;
    else {
      nums.push(v);
      v = shift = 0;
    }
  }
  const hits = [];
  let ms = 0;
  for (let i = 0; i < nums.length; i += 2) hits.push([ms += nums[i], nums[i + 1] >> 3, (nums[i + 1] & 7) + 1]);
  return hits;
}

/** @param o now, random, hash, store, box, limit(who, max), wake([user]) tells an open window */
export function club(o) {
  const { now, random, hash, store, limit } = o;
  const put = async (name, v) => store.put(name, await (await o.box).seal(name, v));
  const open = async (name, sealed) => (await o.box).open(name, sealed).catch(() => null);
  const get = async (name) => {
    const sealed = await store.get(name);
    return sealed ? open(name, sealed) : null;
  };
  const all = async (prefix) => {
    const rows = await Promise.all([...await store.list({ prefix })].map(async ([k, v]) => [k, await open(k, v)]));
    return rows.filter(([, v]) => v);
  };
  const pid = async (user) => (await hash(`person ${user}`)).slice(0, 16);
  const unread = new Map(); // user -> how many conversations wait, null: not counted yet

  /** Who writes. The profile is shown only when it is really theirs. */
  async function me(user, b) {
    const id = await pid(user);
    const old = await get(`who:${id}`);
    const urn = /^soundcloud:users:\w{1,40}$/.test(b.urn ?? '') && await (await o.box).alias(b.urn) === user ? b.urn : null;
    const next = { ...old, user, name: line(b.name, 60) || old?.name || '?', urn: urn ?? old?.urn ?? null };
    if (!old || old.name !== next.name || old.urn !== next.urn) await put(`who:${id}`, next);
    if (next.urn && old?.urn !== next.urn) await put(await door(next.urn), id);
    return { id, ...next };
  }
  const door = async (urn) => `urn:${(await hash(`urn ${urn}`)).slice(0, 22)}`;
  const isOwner = async (user) => !!(await store.get(`user:${user}`))?.owner;
  const blocked = async (id) => (await get(`block:${id}`)) ?? [];
  async function mapOf(id) {
    const m = isId(id) && await get(`map:${id}`);
    if (!m) throw new Stop(404, 'gone');
    return m;
  }
  async function face(id) {
    const w = await get(`who:${id}`);
    return { id, name: w?.name ?? '?', urn: w?.urn ?? null };
  }
  /** The sums stand in the rhythm itself, so a list does not read every vote. */
  async function show(m, mine) {
    const own = await get(`vote:${m.id}:${mine}`);
    return {
      id: m.id, song: m.song, title: m.title, artist: m.artist, seconds: m.seconds, maker: m.maker, bpm: m.bpm,
      count: m.count, made: m.made, plays: m.plays, says: m.says, by: await face(m.by),
      likes: m.likes, dislikes: m.dislikes, stars: m.marks ? m.stars / m.marks : 0, marks: m.marks,
      my: { like: own?.like ?? 0, stars: own?.stars ?? 0 }, mine: m.by === mine,
      cloud: m.cloud ?? '', genre: m.genre ?? '', hard: m.hard ?? 0, osu: m.osu ?? null,
    };
  }
  /** Every song with its rhythms, kept in memory while the server is awake: that is what a search looks through. */
  // shortcut: read whole when it wakes up, about 300 bytes a song. Split it by letters from 50 000 songs on.
  let book = null;
  const songs = async () => (book ??= new Map((await all('song:')).map(([, s]) => [s.song, s])));
  async function count(m, maps, plays) {
    const name = `song:${m.song}`;
    const list = await songs();
    const s = list.get(m.song) ?? { song: m.song, title: m.title, artist: m.artist, seconds: m.seconds, plays: 0, ids: [] };
    if (maps) s.ids = maps > 0 ? [...s.ids, m.id] : s.ids.filter((x) => x !== m.id);
    s.plays = Math.max(0, s.plays + plays);
    const own = (await Promise.all(s.ids.slice(-60).map((x) => get(`map:${x}`)))).filter(Boolean);
    const sum = (f) => own.reduce((a, x) => a + (f(x) || 0), 0);
    s.made = Math.max(0, ...own.map((x) => x.made));
    s.hard = Math.max(0, ...own.map((x) => x.hard ?? 0));
    s.genre = own.map((x) => x.genre).find(Boolean) ?? '';
    [s.stars, s.marks, s.likes] = [sum((x) => x.stars), sum((x) => x.marks), sum((x) => x.likes)];
    s.cloud = own.filter((x) => x.cloud).length;
    if (s.ids.length) {
      list.set(m.song, s);
      await put(name, s);
    } else {
      list.delete(m.song);
      await store.delete(name);
    }
  }
  /** Everybody's points, kept in memory like the songs: a new place is known at once. */
  let board = null;
  const ranks = async () => (board ??= new Map((await all('rank:')).map(([, { best, ...r }]) => [r.id, r])));
  async function rankOf(id) {
    const list = await ranks();
    const r = list.get(id);
    if (!r) return null;
    const place = 1 + [...list.values()].filter((x) => x.pp > r.pp).length;
    return { pp: Math.round(r.pp), place, plays: r.plays, level: levelOf(r.xp), people: list.size };
  }
  const shut = async () => (await store.get('off') ?? []).includes('rhythm');  async function sticker(png) {
    // PNG or JPEG by their first letters. The app decodes it with limits of its own.
    if (typeof png !== 'string' || png.length > STICKER || !/^(iVBORw0KGgo|\/9j\/)[A-Za-z0-9+/]+=*$/.test(png)) throw bad();
    const id = (await hash(png)).slice(0, 22);
    if (!await store.get(`sticker:${id}`)) await put(`sticker:${id}`, { png });
    await touch(id);
    return id;
  }
  /** When a picture was last sent or looked at, beside it: the pictures themselves are heavy to list. */
  async function touch(id) {
    if (now() - (await get(`seen:${id}`) ?? 0) > DAY) await put(`seen:${id}`, now());
  }
  async function content(b) {
    const words = text(b.text, 500);
    const pic = b.sticker == null ? null : isId(b.sticker) && await store.get(`sticker:${b.sticker}`) ? b.sticker : null;
    if (b.sticker != null && !pic) throw new Stop(404, 'no_sticker');
    if (!words && !pic) throw bad();
    if (pic) await touch(pic);
    return { text: words, sticker: pic };
  }
  const pair = (a, b) => [a, b].sort().join(':');

  const ops = {
    /** Tracks people make rhythms for: by words, by genre, in the order that was asked for. */
    async songs(user, b) {
      const off = await shut();
      const rate = (s) => (s.marks ? s.stars / s.marks * Math.min(s.marks, 5) / 5 : 0) + (s.likes ?? 0) / 100;
      const by = { plays: (s) => s.plays, new: (s) => s.made ?? 0, rating: rate, hard: (s) => s.hard ?? 0, maps: (s) => s.ids.length }[b.sort ?? 'plays'];
      if (!by || !num(b.from ?? 0, 100_000)) throw bad();
      const want = plain(b.q).split(' ').filter(Boolean);
      const genre = line(b.genre, 40).toLowerCase();
      // With the part for SoundCloud switched off only rhythms for files are left.
      const seen = [...(await songs()).values()].filter((s) => !off || s.ids.length > (s.cloud ?? 0));
      const kinds = new Map();
      for (const s of seen) if (s.genre) kinds.set(s.genre.toLowerCase(), (kinds.get(s.genre.toLowerCase()) ?? 0) + 1);
      const rows = seen.filter((s) => (!genre || s.genre?.toLowerCase() === genre) && want.every((w) => plain(`${s.artist} ${s.title}`).includes(w)));
      rows.sort((a, x) => by(x) - by(a) || x.plays - a.plays || (x.made ?? 0) - (a.made ?? 0));
      const from = b.from ?? 0;
      return {
        more: rows.length > from + PAGE, genres: [...kinds].sort((a, x) => x[1] - a[1]).slice(0, 12).map(([g]) => g),
        songs: rows.slice(from, from + PAGE).map(({ ids, stars, cloud, ...s }) => ({
          ...s, maps: ids.length - (off ? cloud ?? 0 : 0), stars: s.marks ? stars / s.marks : 0,
        })),
      };
    },
    async maps(user, b, id) {
      const song = b.song ?? await songOf(b);
      const off = await shut();
      const ids = isId(song) ? (await get(`song:${song}`))?.ids ?? [] : [];
      // shortcut: the last 60 of a song are shown, pages when a song has more.
      const rows = (await Promise.all(ids.slice(-60).map((x) => get(`map:${x}`)))).filter((m) => m && !(off && m.cloud) && Math.abs(m.seconds - (b.seconds ?? m.seconds)) <= 3);
      const shown = await Promise.all(rows.map((m) => show(m, id)));
      const worth = (m) => m.likes - m.dislikes + m.stars * Math.min(m.marks, 5) / 5;
      return { maps: shown.sort((a, x) => worth(x) - worth(a) || x.plays - a.plays) };
    },
    async map(user, b, id) {
      const m = await mapOf(b.id);
      if (m.cloud && await shut()) throw new Stop(403, 'switched_off');
      return { map: await show(m, id), hits: m.osu ? [] : unpack(await get(`hits:${m.id}`)) };
    },
    async publish(user, b, id) {
      const [title, artist] = [line(b.title, 200), line(b.artist, 120)];
      if (!title || !num(b.seconds, 7200) || !['Tempo', 'Own', 'Auto'].includes(b.maker)) throw bad();
      // A map of OSU belongs to its author: here is only which one it is, never the map itself.
      const o = b.osu ?? null;
      const id32 = (v) => num(v, 4_000_000_000) && v > 0;
      if (o && (!id32(o.set) || !id32(o.map) || !Number.isInteger(o.shift) || Math.abs(o.shift) > 60_000 || !num(b.count, HITS) || b.count < 4)) throw bad();
      const osu = o && { set: o.set, map: o.map, shift: o.shift, creator: line(o.creator, 60), version: line(o.version, 80) };
      const cloud = b.cloud ? /^\w{1,25}$/.exec(b.cloud)?.[0] : '';
      if (cloud == null) throw bad();
      if (cloud && await shut()) throw new Stop(403, 'switched_off');
      if (osu) b.hits = [];
      else if (!Array.isArray(b.hits) || b.hits.length < 4 || b.hits.length > HITS) throw bad();
      let last = -1;
      for (const h of b.hits) {
        if (!Array.isArray(h) || h.length !== 3 || !num(h[0], 7_200_000) || h[0] <= last || !num(h[1], 100) || !num(h[2], 8) || !h[2]) throw bad();
        last = h[0];
      }
      limit(`publish ${user}`, 6);
      const song = await songOf(b);
      // The same one again: the marks and plays stay together.
      const same = osu ? `osu ${osu.map} ${b.seconds}` : (await hash(`${b.seconds} ${pack(b.hits)}`)).slice(0, 22);
      for (const x of (await songs()).get(song)?.ids.slice(-60) ?? []) {
        const there = await get(`map:${x}`);
        if (there?.same === same && !!there.cloud === !!cloud) return { map: await show(there, id), known: true };
      }
      const own = await get(`own:${id}`) ?? [];
      if (own.length >= MAPS) throw new Stop(409, 'club_full');
      const m = {
        id: random(9), song, same, title, artist, seconds: b.seconds, maker: b.maker,
        bpm: Number.isFinite(b.bpm) ? Math.min(Math.max(b.bpm, 0), 999) : 0, count: osu ? b.count : b.hits.length, by: id,
        cloud, osu, genre: line(b.genre, 40), hard: Number.isFinite(b.hard) ? Math.round(Math.min(Math.max(b.hard, 0), 10) * 2) / 2 : 0, made: now(), plays: 0, says: 0, likes: 0, dislikes: 0, stars: 0, marks: 0,
      };
      if (!osu) await put(`hits:${m.id}`, pack(b.hits));
      await put(`map:${m.id}`, m);
      await put(`own:${id}`, [...own, m.id]);
      await count(m, 1, 0);
      return { map: await show(m, id) };
    },
    async unpublish(user, b, id) {
      const m = await mapOf(b.id);
      if (m.by !== id && !await isOwner(user)) throw new Stop(403, 'not_your_own');
      for (const p of [`map:${m.id}`, `hits:${m.id}`]) await store.delete(p);
      for (const p of [`vote:${m.id}:`, `say:${m.id}:`]) for (const [k] of await store.list({ prefix: p })) await store.delete(k);
      await put(`own:${m.by}`, (await get(`own:${m.by}`) ?? []).filter((x) => x !== m.id));
      await count(m, -1, -m.plays);
      return {};
    },
    async played(user, b) {
      limit(`played ${user}`, 3);
      const m = await mapOf(b.id);
      m.plays++;
      await put(`map:${m.id}`, m);
      await count(m, 0, 1);
      return {};
    },
    async vote(user, b, id) {
      const m = await mapOf(b.id);
      const name = `vote:${m.id}:${id}`;
      const old = await get(name) ?? { like: 0, stars: 0 };
      const v = { ...old };
      if (b.like !== undefined) {
        if (![-1, 0, 1].includes(b.like)) throw bad();
        v.like = b.like;
      }
      if (b.stars !== undefined) {
        // Half a star is the least one can give. 0 takes the mark back.
        if (!(b.stars >= 0 && b.stars <= 5) || b.stars * 2 % 1) throw bad();
        if (m.by === id) throw new Stop(403, 'own_map');
        v.stars = b.stars;
      }
      m.likes += (v.like > 0) - (old.like > 0);
      m.dislikes += (v.like < 0) - (old.like < 0);
      m.stars += v.stars - old.stars;
      m.marks += !!v.stars - !!old.stars;
      await put(name, v);
      await put(`map:${m.id}`, m);
      await count(m, 0, 0);
      return { map: await show(m, id) };
    },
    async says(user, b, id) {
      const m = await mapOf(b.id);
      const [rows, hide, owner] = [await all(`say:${m.id}:`), await blocked(id), await isOwner(user)];
      const seen = rows.map(([, s]) => s).filter((s) => !hide.includes(s.by) && !s.reports?.includes(id) && (owner || (s.reports?.length ?? 0) < 3));
      return {
        says: await Promise.all(seen.sort((a, x) => a.made - x.made).map(async (s) => ({
          id: s.id, to: s.to, text: s.text, sticker: s.sticker, made: s.made, mine: s.by === id, drop: s.by === id || owner,
          // Nobody but the server knows who wrote without a name.
          by: s.anon ? null : await face(s.by),
        }))),
      };
    },
    async say(user, b, id) {
      limit(`say ${user}`, 10);
      const m = await mapOf(b.id);
      const rows = await store.list({ prefix: `say:${m.id}:` });
      if (rows.size >= SAYS) throw new Stop(409, 'club_full');
      const to = b.to == null ? null : isId(b.to) && rows.has(`say:${m.id}:${b.to}`) ? b.to : undefined;
      if (to === undefined) throw new Stop(404, 'gone');
      const s = { id: random(9), to, ...await content(b), by: id, anon: b.anon === true, made: now(), reports: [] };
      await put(`say:${m.id}:${s.id}`, s);
      m.says++;
      await put(`map:${m.id}`, m);
      return ops.says(user, b, id);
    },
    async unsay(user, b, id) {
      const m = await mapOf(b.id);
      const name = `say:${m.id}:${b.say}`;
      const s = isId(b.say) && await get(name);
      if (!s) throw new Stop(404, 'gone');
      if (s.by !== id && !await isOwner(user)) throw new Stop(403, 'not_your_own');
      await store.delete(name);
      m.says = Math.max(0, m.says - 1);
      await put(`map:${m.id}`, m);
      return ops.says(user, b, id);
    },
    async report(user, b, id) {
      const name = `say:${(await mapOf(b.id)).id}:${b.say}`;
      const s = isId(b.say) && await get(name);
      if (!s) throw new Stop(404, 'gone');
      if (!s.reports.includes(id)) {
        s.reports.push(id);
        await put(name, s);
      }
      // Whoever writes without a name can be shut out without learning who it is.
      if (b.block && s.by !== id) await block(id, s.by, true);
      return ops.says(user, b, id);
    },
    async addsticker(user, b) {
      limit(`sticker ${user}`, 12);
      return { id: await sticker(b.png) };
    },
    async sticker(user, b) {
      const s = isId(b.id) && await get(`sticker:${b.id}`);
      if (!s) throw new Stop(404, 'no_sticker');
      await touch(b.id);
      return { id: b.id, png: s.png };
    },
    /** All conversations, the newest first. */
    async talks(user, b, id) {
      const rows = (await all(`talk:${id}:`)).map(([, t]) => t).sort((a, x) => x.at - a.at);
      const hide = await blocked(id);
      return { off: await store.get('off') ?? [], rank: await rankOf(id), talks: await Promise.all(rows.map(async (t) => ({ ...t, with: await face(t.with), blocked: hide.includes(t.with) }))) };
    },
    /** A round is over. It is played again here from its presses, what the app says it scored is not asked. */
    async score(user, b, id) {
      limit(`score ${user}`, 6);
      if (b.cloud && await shut()) throw new Stop(403, 'switched_off');
      const r = typeof b.circles === 'string' && typeof b.taps === 'string' && num(b.level, 6) ? judge(b.circles, b.taps, b.radius) : null;
      if (!r) throw bad();
      const row = await get(`rank:${id}`) ?? { id, pp: 0, xp: 0, plays: 0, at: 0, best: [] };
      // Nobody plays faster than the music.
      if (now() - row.at < r.last * 0.7) throw new Stop(429, 'slow_down', 30);
      const times = r.circles.map((c) => c.ms);
      // What it was played on, and whether it can count. Rhythms of one's own give experience only.
      let key = null;
      const m = b.map ? await get(`map:${isId(b.map) ? b.map : '-'}`) : null;
      const osu = m?.osu?.map ?? b.osu;
      if (num(osu, 4_000_000_000) && osu > 0) {
        // The first one to play a map leaves its fingerprint, not the map. The others have to have the same.
        if (!Number.isInteger(b.shift ?? 0)) throw bad();
        const mine = (await hash(JSON.stringify([b.radius, r.circles.map((c) => [c.ms - (b.shift ?? 0), c.x, c.y])]))).slice(0, 22);
        const known = await get(`beat:${osu}`);
        if (!known) await put(`beat:${osu}`, mine);
        if (!known || known === mine) key = `osu:${osu}`;
      } else if (m) {
        const same = kept(fill(unpack(await get(`hits:${m.id}`)), b.level, m.bpm), b.level).map((h) => h[0]);
        if (same.length === times.length && same.every((t, i) => t === times[i]) && (m.by !== id || m.maker !== 'Own')) key = `${m.id}:${b.level}`;
      } else if (['Auto', 'Tempo', 'Theirs'].includes(b.maker)) {
        const gap = GAP[b.level];
        if (times.every((t, i) => !i || t - times[i - 1] >= gap)) key = `${await songOf(b)}:${b.level}`;
      }
      const pp = key ? points(r) : 0;
      const old = row.best.find((x) => x.k === key);
      const before = row.pp;
      if (key && pp > (old?.pp ?? 0)) {
        const one = { k: key, pp, title: line(b.title, 120), stars: Math.round(r.stars * 2) / 2, accuracy: r.accuracy, level: b.level };
        row.best = [...row.best.filter((x) => x.k !== key), one].sort((a, x) => x.pp - a.pp).slice(0, 100);
      }
      row.pp = total(row.best);
      row.xp += r.counts[0] * 3 + r.counts[1] * 2 + r.counts[2];
      row.plays++;
      row.at = now();
      await put(`rank:${id}`, row);
      const { best, ...light } = row;
      (await ranks()).set(id, light);
      return { rank: await rankOf(id), gain: { score: r.score, pp: Math.round(pp), plus: Math.round(row.pp) - Math.round(before), counted: !!key } };
    },
    /** Everybody who has points. A profile is shown only by those who chose it. */
    async top(user, b, id) {
      if (!num(b.from ?? 0, 100_000)) throw bad();
      const rows = [...(await ranks()).values()].sort((a, x) => x.pp - a.pp || x.xp - a.xp);
      const from = b.from ?? 0;
      let place = 0;
      const placed = rows.map((r, i) => ({ r, place: place = i && rows[i - 1].pp === r.pp ? place : i + 1 }));
      const own = await get(`who:${id}`);
      return {
        rank: await rankOf(id), show: own?.show ?? 'name', discord: own?.discord ?? '', more: rows.length > from + 50,
        top: await Promise.all(placed.slice(from, from + 50).map(async ({ r, place }) => {
          const w = await get(`who:${r.id}`);
          return {
            place, pp: Math.round(r.pp), level: levelOf(r.xp), plays: r.plays, mine: r.id === id,
            with: { id: r.id, name: w?.name ?? '?', urn: w?.show === 'soundcloud' ? w.urn : null },
            discord: w?.show === 'discord' ? w.discord : '',
          };
        })),
      };
    },
    async profile(user, b, id) {
      const discord = line(b.discord, 40).replace(/^@/, '');
      if (!['name', 'soundcloud', 'discord'].includes(b.show) || b.show === 'discord' && !/^[\w.]{2,32}$/.test(discord)) throw bad();
      const own = await get(`who:${id}`);
      await put(`who:${id}`, { ...own, show: b.show, discord: discord || own.discord || '' });
      return ops.top(user, {}, id);
    },
    /** The owner shuts a part of the app for everybody, without a new version of it. */
    async switch(user, b) {
      if (!await isOwner(user)) throw new Stop(403, 'not_allowed');
      if (!['rhythm'].includes(b.what)) throw bad();
      const off = (await store.get('off') ?? []).filter((x) => x !== b.what);
      if (b.on !== true) off.push(b.what);
      await store.put('off', off);
      return { off };
    },
    async talk(user, b, id) {
      if (!isId(b.with) || !await get(`who:${b.with}`)) throw new Stop(404, 'not_here');
      const rows = (await all(`dm:${pair(id, b.with)}:`)).map(([, d]) => d).sort((a, x) => a.made - x.made);
      const name = `talk:${id}:${b.with}`;
      const t = await get(name);
      if (t?.unread) {
        await put(name, { ...t, unread: 0 });
        unread.delete(user);
      }
      return {
        with: await face(b.with), blocked: (await blocked(id)).includes(b.with),
        lines: rows.map((d) => ({ id: d.id, text: d.text, sticker: d.sticker, ghost: !!d.ghost, made: d.made, mine: d.by === id })),
      };
    },
    async write(user, b, id) {
      limit(`write ${user}`, 30);
      const to = isId(b.with) && b.with !== id && await get(`who:${b.with}`);
      if (!to) throw new Stop(404, 'not_here');
      if ((await blocked(b.with)).includes(id) || (await blocked(id)).includes(b.with)) throw new Stop(403, 'blocked');
      // A round of the rhythm game to play against. The app of the friend reads it and trusts nothing in it.
      const ghost = typeof b.ghost === 'string' && b.ghost.length <= GHOST && b.ghost.startsWith('{') ? b.ghost : null;
      if (b.ghost != null && !ghost) throw bad();
      const said = ghost ? { text: line(b.text, 200), sticker: null, ghost: true } : await content(b);
      const d = { id: random(9), ...said, by: id, made: now() };
      if (ghost) await put(`ghost:${d.id}`, ghost);
      const where = `dm:${pair(id, b.with)}:`;
      await put(`${where}${d.id}`, d);
      const rows = await all(where);
      if (rows.length > LINES) {
        rows.sort(([, a], [, x]) => a.made - x.made);
        for (const [k, old] of rows.slice(0, rows.length - LINES)) {
          await store.delete(k);
          if (old.ghost) await store.delete(`ghost:${old.id}`);
        }
      }
      const last = d.text.slice(0, 80);
      const theirs = await get(`talk:${b.with}:${id}`);
      await put(`talk:${id}:${b.with}`, { with: b.with, last, at: d.made, unread: 0, mine: true });
      await put(`talk:${b.with}:${id}`, { with: id, last, at: d.made, unread: (theirs?.unread ?? 0) + 1, mine: false });
      unread.delete(to.user);
      unread.delete(user);
      o.wake([to.user]);
      return ops.talk(user, b, id);
    },
    async unwrite(user, b, id) {
      const name = isId(b.with) && isId(b.line) && `dm:${pair(id, b.with)}:${b.line}`;
      const d = name && await get(name);
      if (!d) throw new Stop(404, 'gone');
      if (d.by !== id) throw new Stop(403, 'not_your_own');
      await store.delete(name);
      if (d.ghost) await store.delete(`ghost:${d.id}`);
      return ops.talk(user, b, id);
    },
    async ghost(user, b, id) {
      const d = isId(b.with) && isId(b.line) && await get(`dm:${pair(id, b.with)}:${b.line}`);
      const ghost = d?.ghost && await get(`ghost:${d.id}`);
      if (!ghost) throw new Stop(404, 'gone');
      return { ghost };
    },
    async block(user, b, id) {
      if (!isId(b.with) || b.with === id) throw bad();
      await block(id, b.with, b.on === true);
      return {};
    },
    /** Where a named person can be written to: by the profile that is really theirs. */
    async find(user, b) {
      const who = await get(await door(String(b.who)));
      const w = who && await get(`who:${who}`);
      return { person: w && w.user !== user && w.urn === b.who ? await face(who) : null };
    },
  };
  async function block(id, whom, on) {
    const list = (await blocked(id)).filter((x) => x !== whom);
    await put(`block:${id}`, on ? [...list, whom].slice(-500) : list);
  }
  async function songOf(b) {
    const name = `${plain(b.artist)} ${plain(b.title)}`.trim();
    if (!name) throw bad();
    return (await hash(`song ${name}`)).slice(0, 22);
  }

  /** One after another: sums are read and written back, and unsealing lets others in between. */
  let last = Promise.resolve();
  function act(user, b) {
    if (!Object.hasOwn(ops, b.op)) throw bad();
    const run = last.then(async () => ops[b.op](user, b, (await me(user, b)).id));
    last = run.catch(() => {});
    return run;
  }
  /** How many conversations have something new. */
  act.unread = async (user) => {
    if (!unread.has(user)) {
      const rows = await all(`talk:${await pid(user)}:`);
      unread.set(user, rows.filter(([, t]) => t.unread).length);
    }
    return unread.get(user);
  };
  /** Taken out by the owner: their rhythms and words go, what others wrote to them stays theirs. */
  act.forget = async (user) => {
    const id = await pid(user);
    for (const m of await get(`own:${id}`) ?? []) await ops.unpublish(user, { id: m }, id);
    for (const [k, s] of await all('say:')) if (s.by === id) await store.delete(k);
    for (const p of [`talk:${id}:`]) for (const [k] of await store.list({ prefix: p })) await store.delete(k);
    const urn = (await get(`who:${id}`))?.urn;
    if (urn) await store.delete(await door(urn));
    for (const k of [`who:${id}`, `block:${id}`, `own:${id}`, `rank:${id}`]) await store.delete(k);
    unread.delete(user);
    board?.delete(id);
  };
  /** Stickers nobody has sent or looked at for half a year. Asked when someone signs in. */
  let swept = -Infinity;
  act.sweep = async () => {
    if (now() - swept < DAY) return;
    swept = now();
    for (const [k, at] of await all('seen:')) {
      if (now() - at < 180 * DAY) continue;
      await store.delete(k);
      await store.delete(`sticker:${k.slice(5)}`);
    }
  };
  return act;
}
