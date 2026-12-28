// Tux, the penguin of Linux, built of packages: k is black, w white, y yellow, e an eye. Drawn after Larry Ewing's.
const ROWS = [
  '.......kkkkk........',
  '......kkkkkkk.......',
  '.....kkkkkkkkk......',
  '.....kkkkkkkkk......',
  '.....kwwkkwwkk......',
  '.....kwekkewkk......',
  '.....kwwyywwkk......',
  '.....kyyyyyykk......',
  '.....kkyyyyykk......',
  '.....kwkyykwkkk.....',
  '....kkwwwwwwwkk.....',
  '...kkwwwwwwwwwkk....',
  '...kkwwwwwwwwwkkk...',
  '..kkwwwwwwwwwwwkk...',
  '..kkwwwwwwwwwwwkkk..',
  '.kkkwwwwwwwwwwwkkk..',
  '.kkwwwwwwwwwwwwkkkk.',
  '.kkwwwwwwwwwwwwkkkk.',
  '.kkwwwwwwwwwwwwkkkk.',
  '..yykwwwwwwwwwkyykk.',
  '.yyyykwwwwwwwwkyyyy.',
  'yyyyyykwwwwwwwkyyyyy',
  'yyyyyyykkkkkkkkyyyyy',
  '.yyyyyy..kkkk.yyyyy.',
];
export const WIDE = 20, HIGH = ROWS.length;
export const TILES = ROWS.flatMap((r, y) => [...r].flatMap((c, x) => (c === '.' ? [] : [{ x, y, c }])));
const has = (x, y) => (ROWS[y]?.[x] ?? '.') !== '.';
const REAL = { k: ['#0A0E1A', '#3A4358', '#1B2133'], w: ['#FFFFFF', '#FFFFFF', '#B9C4C9'], y: ['#FFC23D', '#FFE09A', '#D8951A'], e: ['#0A0E1A', '#0A0E1A', '#0A0E1A'] };
const DIM = { k: ['#A3B0B7', '#C3CDD2', '#8E9CA4'], w: ['#D3DBDE', '#E4EAEC', '#B4C0C6'], y: ['#C3CDD2', '#DDE4E6', '#A3B0B7'], e: ['#A3B0B7', '#A3B0B7', '#A3B0B7'] };
const FAINT = { k: '#DDE6E7', w: '#F9FBFB', y: '#F0E9CF', e: '#DDE6E7' };

/** Sizes the canvas to the room that it has, and gives its brush. */
export function brush(canvas, most = 2) {
  const d = Math.min(devicePixelRatio, most), w = canvas.clientWidth, h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * d) || canvas.height !== Math.round(h * d)) { canvas.width = Math.round(w * d); canvas.height = Math.round(h * d); }
  const g = canvas.getContext('2d');
  g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, w, h);
  return [g, w, h];
}

/** The penguin as a wall of parcels. `drop(tile)`: how high over its place; `lit(tile)`: 0 not looked at, 1 in the light, 2 known. */
export function wall(g, w, h, drop, lit) {
  const s = Math.min(h / (HIGH + WIDE * 0.5 + 2.4), w / (WIDE * 0.866 + 2)), ax = s * 0.866, ay = s * 0.5, deep = 1.4;
  const left = (w - WIDE * ax - deep * ax) / 2 + deep * ax * 0, top = deep * ay + s * 0.6;
  const path = (fill, ...p) => { g.beginPath(); p.forEach(([a, b], i) => (i ? g.lineTo(a, b) : g.moveTo(a, b))); g.closePath(); g.fillStyle = fill; g.fill(); g.stroke(); };
  g.strokeStyle = '#0A0E1A'; g.lineWidth = Math.max(1, s * 0.08); g.lineJoin = 'round';
  for (let y = HIGH - 1; y >= 0; y--) for (let x = 0; x < WIDE; x++) {
    if (!has(x, y)) continue;
    const t = { x, y, c: ROWS[y][x] }, up = drop(t), state = lit(t);
    if (up > 60) continue;
    const X = left + x * ax, Y = top + x * ay + (y - up) * s, [front, high, side] = state === 1 ? ['#00FFFF', '#B8FFFF', '#00C4D0'] : (state ? REAL : DIM)[t.c];
    const dx = deep * ax, dy = -deep * ay;
    if (up || !has(x, y - 1)) path(high, [X, Y], [X + ax, Y + ay], [X + ax + dx, Y + ay + dy], [X + dx, Y + dy]);
    if (up || !has(x + 1, y)) path(side, [X + ax, Y + ay], [X + ax + dx, Y + ay + dy], [X + ax + dx, Y + ay + dy + s], [X + ax, Y + ay + s]);
    path(front, [X, Y], [X + ax, Y + ay], [X + ax, Y + ay + s], [X, Y + s]);
  }
}
/** The penguin seen from the front, with the first `n` parcels known. */
export function board(g, w, h, n) {
  const s = Math.min(w / WIDE, h / HIGH), left = (w - s * WIDE) / 2;
  TILES.forEach((t, i) => { g.fillStyle = (i < n ? REAL : DIM)[t.c][0]; g.fillRect(left + t.x * s, t.y * s, s - 1.5, s - 1.5); });
}
/** The penguin of the background: `age`, ms since it began; `sweep`, where the light is, from 0 to 1. */
export function faint(g, x0, y0, s, age, sweep) {
  const shut = age % 5200 > 5040;
  for (const t of TILES) {
    const born = (HIGH - t.y) * 38 + ((t.x * 7) % 5) * 45, k = Math.min(Math.max((age - born) / 520, 0), 1);
    if (!k) continue;
    const from = (1 - k) ** 3 * -9, beat = 0.94 + 0.06 * Math.sin(age / 900 + t.x * 0.7 + t.y * 0.45), size = s * beat - 2;
    const near = sweep < 0 ? 0 : Math.max(0, 1 - Math.abs((t.x + t.y * 0.35) / (WIDE + 9) - sweep) * 7);
    const x = x0 + t.x * s + (s - size) / 2, y = y0 + (t.y + from) * s + (s - size) / 2;
    g.globalAlpha = k; g.fillStyle = FAINT[t.c === 'e' && shut ? 'k' : t.c]; g.fillRect(x, y, size, size);
    if (t.c === 'e' && !shut) { g.fillStyle = '#B4C0C6'; g.fillRect(x, y, size, size); }
    if (near) { g.globalAlpha = near * 0.42; g.fillStyle = '#00E5EC'; g.fillRect(x, y, size, size); }
  }
  g.globalAlpha = 1;
}
export const svg = (s, all = TILES) => all.map((t) => `<rect x="${t.x * s}" y="${t.y * s}" width="${s - 2}" height="${s - 2}" fill="${FAINT[t.c === 'e' ? 'k' : t.c]}"/>`).join('');
