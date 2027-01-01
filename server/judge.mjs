// A finished round is played again here from its presses. The same rules are in src/rhythm.rs.
const OPEN = 140;
const POINTS = [300, 100, 50, 0];
export const GAP = [320, 165, 110, 85, 80, 65, 45];
const FINE = 8; // of a press
const PLACE = 1024; // of a circle

/** Rows of numbers as src/ghost.rs packs them: steps from row to row, small ones in one byte. */
export function rows(text, width, most) {
  let raw;
  try {
    raw = atob(text);
  } catch {
    return null;
  }
  const out = [];
  let row = [], last = new Array(width).fill(0), v = 0, shift = 0;
  for (let i = 0; i < raw.length; i++) {
    const b = raw.charCodeAt(i);
    if (shift > 28) return null;
    v = (v | (b & 127) << shift) >>> 0;
    if (b > 127) {
      shift += 7;
      continue;
    }
    row.push((last[row.length] + (v >>> 1 ^ -(v & 1))) | 0);
    v = shift = 0;
    if (row.length === width) {
      out.push(last = row);
      row = [];
      if (out.length > most) return null;
    }
  }
  return row.length || shift ? null : out;
}
/** Circles between the hits, see fill in src/rhythm.rs. */
export function fill(hits, level, bpm) {
  bpm = Math.fround(bpm);
  if (!(bpm >= 20 && bpm <= 999)) return hits;
  const quarter = 15_000 / bpm;
  const out = [];
  for (const [i, h] of hits.entries()) {
    out.push(h);
    if (i + 1 === hits.length) break;
    const next = hits[i + 1];
    const d = Math.max(next[0] - h[0], 0);
    const n = Math.round(d / quarter);
    if (n < 1 || n > 8) continue;
    const split = level === 6 && h[1] >= 55 ? 2 : 1;
    for (let k = 1; k < n * split; k++) {
      const from = h[1] >= next[1] ? k : n * split - k;
      const [force, there] = from % split ? [1, true]
        : from / split % 4 === 0 ? [28, true]
        : from / split % 2 === 0 ? [15, level >= 2 || level === 1 && i % 2 === 0]
        : [2, level >= 4 || level === 3 && i % 2 === 0 || level === 2 && i % 4 === 0];
      if (there) out.push([h[0] + Math.floor(d * k / (n * split)), force, 1]);
    }
  }
  return out.length > 6000 ? hits : out;
}
/** Circles of a level by their moments alone: which hits are kept is the same everywhere. */
export function kept(hits, level) {
  const gap = GAP[level];
  const out = [];
  for (const h of hits) {
    const l = out.at(-1);
    if (l && h[0] < l[0] + gap) {
      const before = out.at(-2)?.[0];
      if (h[1] > Math.min(l[1] + 12, 255) && (before === undefined || h[0] >= before + gap)) out[out.length - 1] = h;
    } else out.push(h);
  }
  return out;
}
/** How hard it is, not rounded. */
export function stars(circles, radius) {
  const hard = [];
  for (let i = 1; i < circles.length; i++) {
    const [a, b] = [circles[i - 1], circles[i]];
    const far = Math.hypot(b.x - a.x, b.y - a.y) / radius;
    hard.push((far * 0.55 + 1.5 + b.keys * 0.4) * 240 / Math.max(b.ms - a.ms, 40));
  }
  hard.sort((a, b) => b - a);
  const top = hard.slice(0, Math.ceil(hard.length / 5));
  return Math.min(Math.max(Math.sqrt(top.reduce((s, v) => s + v, 0) / (top.length || 1)) * 1.75, 0.5), 10);
}
/** @returns what the round was worth, or null when these cannot be circles and presses */
export function judge(circleText, tapText, radius) {
  const raw = rows(circleText, 4, 6000);
  const taps = rows(tapText, 4, 20_000);
  if (!raw || !taps || raw.length < 4 || !(radius >= 6 && radius <= 60)) return null;
  const circles = raw.map(([ms, x, y, keys]) => ({ ms, x: x / PLACE, y: y / PLACE, keys, hands: new Set(), done: null }));
  let last = -1;
  for (const c of circles) {
    if (c.ms <= last || c.ms > 7_200_000 || c.keys < 1 || c.keys > 8 || c.x < 0 || c.x > 512 || c.y < 0 || c.y > 384) return null;
    last = c.ms;
  }
  const r = { score: 0, combo: 0, longest: 0, counts: [0, 0, 0, 0], offs: [] };
  let first = 0;
  const mark = (c, grade) => {
    c.done = grade;
    r.counts[grade]++;
    if (grade === 3) r.combo = 0;
    else {
      r.longest = Math.max(r.longest, ++r.combo);
      r.score += (POINTS[grade] + Math.floor(POINTS[grade] * Math.min(r.combo - 1, 200) / 25)) * c.keys;
    }
    while (circles[first] && circles[first].done !== null) first++;
  };
  const pass = (ms) => {
    for (let i = first; i < circles.length && circles[i].ms + OPEN < ms; i++) if (circles[i].done === null) mark(circles[i], 3);
  };
  for (const [ms, key, x8, y8] of taps) {
    pass(ms);
    for (let i = first; i < circles.length && circles[i].ms <= ms + OPEN; i++) {
      const c = circles[i];
      if (c.done !== null || Math.hypot(c.x - x8 / FINE, c.y - y8 / FINE) > radius * 1.12) continue;
      const off = ms - c.ms;
      if (off <= OPEN && !c.hands.has(key)) {
        c.hands.add(key);
        if (c.hands.size >= c.keys) {
          r.offs.push(off);
          mark(c, Math.abs(off) <= 56 ? 0 : Math.abs(off) <= 95 ? 1 : 2);
        }
      }
      break;
    }
  }
  pass(Infinity);
  const accuracy = r.counts.reduce((s, n, i) => s + n * POINTS[i], 0) / (circles.length * 300);
  return { ...r, circles, accuracy, stars: stars(circles, radius), last };
}
/** Points of one round: hard ones are worth much more, misses and a broken row cost. */
export function points(r) {
  const n = r.circles.length;
  return 4 * r.stars ** 2.2 * r.accuracy ** 5 * (0.75 + 0.25 * Math.min(1, n / 400)) * 0.98 ** r.counts[3] * (r.longest / n) ** 0.25;
}
/** The best round of every rhythm counts, the next one always a little less. */
export const total = (best) => [...best].sort((a, b) => b.pp - a.pp).reduce((s, x, i) => s + x.pp * 0.95 ** i, 0);
export const levelOf = (xp) => Math.floor(Math.sqrt(xp / 300)) + 1;
