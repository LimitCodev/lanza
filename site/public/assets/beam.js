// Draws the page's one picture: PATH as a beam of light. The command typed is the lamp, every directory a gate, and the
// first copy of the program takes the light and hides the rest. Returns SVG as text, so the README images use it too.
export const COLOR = { night: '#0A0E1A', light: '#00FFFF', far: '#00CFDC', spark: '#FF921C', white: '#FFFFFF', mist: '#C3E4E8' };
const esc = (t) => t.replace(/[&<>]/g, (c) => `&#${c.charCodeAt(0)};`);
let serial = 0;

/**
 * w, h: size in pixels. vertical: the light goes down instead of right.
 * gates: [{ at, label?, name?, broken? }], `at` in pixels along the beam; the nearest one with a name stops the light.
 * outside: [{ x, y, label?, name }] drawn beside the beam, for what the light does not reach. start: where the light leaves. half: its half width at both ends.
 * sway: how far the lamp is from the axis. reach: 0 to 1, how far the light has got. shade: note written on the hidden copies.
 * drift: how far the dust has gone. dusty: false where text goes on the light.
 */
export function beam({ w, h, vertical = false, gates, outside = [], start = 0, length = vertical ? h : w, half, sway = 0, reach = 1, size = 18, block, shade = '', drift = 0, dusty = true }) {
  const id = `b${serial++}`;
  const mid = (vertical ? w : h) / 2;
  const pt = (a, c) => (vertical ? `${c.toFixed(1)} ${a.toFixed(1)}` : `${a.toFixed(1)} ${c.toFixed(1)}`);
  const poly = (...p) => `M${p.map(([a, c]) => pt(a, c)).join('L')}Z`;
  const end = start + (length - start) * reach;
  // The lamp, as a point behind the opening: every shadow is cast from it.
  const slope = (half[1] - half[0]) / (length - start);
  const lamp = { a: start - half[0] / slope, c: mid + sway };
  const edge = (a, side) => mid + side * (half[0] + slope * (a - start)) - sway * (a - start) / (length - start);
  const [bw, bh] = block;
  const box = (g) => (vertical ? { a: g.at - bh / 2, b: g.at + bh / 2, c: mid - bw / 2, d: mid + bw / 2 } : { a: g.at - bw / 2, b: g.at + bw / 2, c: mid - bh / 2, d: mid + bh / 2 });
  const files = gates.filter((g) => g.name).sort((x, y) => x.at - y.at);
  const first = files[0];

  let shadow = '';
  if (first) {
    const { a, b, c, d } = box(first);
    const corners = [[a, c], [b, c], [a, d], [b, d]].map(([x, y]) => ({ x, y, m: (y - lamp.c) / (x - lamp.a) })).sort((p, q) => p.m - q.m);
    const [lo, hi] = [corners[0], corners[3]];
    const far = Math.max(end, b) + 1;
    shadow = poly([lo.x, lo.y], [far, lamp.c + lo.m * (far - lamp.a)], [far, lamp.c + hi.m * (far - lamp.a)], [hi.x, hi.y]);
  }
  const lit = poly([start, edge(start, -1)], [end, edge(end, -1)], [end, edge(end, 1)], [start, edge(start, 1)]);
  const text = (x, y, t, fill, extra = '') => `<text x="${x.toFixed(1)}" y="${y.toFixed(1)}" fill="${fill}" font-size="${size}" font-family="Atkinson Mono,monospace" ${extra}>${esc(t)}</text>`;

  // Dust in the light: the colons that part the directories of PATH.
  let dust = '';
  if (dusty) for (let i = 0; i < 26; i++) {
    const a = start + ((i * 0.618034 + drift * (0.6 + (i % 5) * 0.14)) % 1) * (length - start);
    const c = mid + (((i * 0.754877) % 1) * 2 - 1) * 0.92 * Math.abs(edge(a, 1) - mid);
    const [x, y] = vertical ? [c, a] : [a, c];
    dust += `<path d="M${x.toFixed(1)} ${y.toFixed(1)}v.1m0 ${(size * 0.42).toFixed(1)}v.1"/>`;
  }

  let out = `<defs><linearGradient id="${id}g" x1="0" y1="0" x2="${vertical ? 0 : 1}" y2="${vertical ? 1 : 0}"><stop stop-color="${COLOR.light}"/><stop offset="1" stop-color="${COLOR.far}"/></linearGradient><clipPath id="${id}c"><path d="${lit}"/></clipPath></defs>`;
  out += `<path d="${lit}" fill="url(#${id}g)"/><g clip-path="url(#${id}c)" stroke="${COLOR.night}" stroke-width="${(size * 0.19).toFixed(1)}" stroke-linecap="round" opacity=".5">${dust}</g>`;
  if (shadow) out += `<path d="${shadow}" fill="${COLOR.night}"/>`;

  for (const g of gates) {
    const wide = mid * 2;
    const [p, q] = [edge(g.at, -1) - 5, edge(g.at, 1) + 5];
    out += `<path d="M${pt(g.at, 0)}L${pt(g.at, Math.max(p, 0))}M${pt(g.at, Math.min(q, wide))}L${pt(g.at, wide)}" stroke="${COLOR.light}" stroke-width="3"/>`;
    out += `<path d="M${pt(g.at, Math.max(p, 0))}L${pt(g.at, Math.min(q, wide))}" stroke="${COLOR.night}" stroke-width="1.5" stroke-dasharray="2 7" opacity="${end > g.at ? 0.7 : 0}"/>`;
    if (g.label && vertical) out += `<rect x="0" y="${g.at - size - 12}" width="${g.label.length * size * 0.62 + 8}" height="${size + 9}" fill="${COLOR.night}"/>${text(0, g.at - 9, g.label, COLOR.mist)}`;
    else if (g.label) out += text(g.at + 14, size, g.label, COLOR.mist);
  }
  for (const g of [...files].reverse()) {
    const { a, b, c, d } = box(g);
    const [x, y, X, Y] = vertical ? [c, a, d, b] : [a, c, b, d];
    const on = g === first && end >= a;
    const color = on ? (g.broken ? COLOR.spark : COLOR.white) : COLOR.night;
    out += `<rect x="${x + 1}" y="${y + 1}" width="${X - x - 2}" height="${Y - y - 2}" fill="${color}" stroke="${on ? color : COLOR.mist}" stroke-width="2" ${on ? '' : 'stroke-dasharray="5 5"'}/>`;
    if (on && g.broken) out += `<path d="M${x + bw * 0.9} ${y - 1}l${-bw * 0.07} ${bh * 0.32}l${bw * 0.09} ${bh * 0.2}l${-bw * 0.08} ${bh * 0.5 + 2}" stroke="${COLOR.night}" stroke-width="3" fill="none"/>`;
    // The note goes inside, where the light around a narrow shadow cannot run over it.
    const noted = shade && g !== first && end >= g.at;
    out += text((x + X) / 2, (y + Y) / 2 + size * (noted ? -0.12 : 0.34), g.name, on ? COLOR.night : COLOR.mist, 'text-anchor="middle" font-weight="700"');
    if (noted) out += text((x + X) / 2, (y + Y) / 2 + size * 0.98, shade, COLOR.mist, 'text-anchor="middle"');
  }
  for (const { x, y, name, label } of outside) {
    out += `<rect x="${x + 1}" y="${y + 1}" width="${bw - 2}" height="${bh - 2}" fill="${COLOR.night}" stroke="${COLOR.spark}" stroke-width="2.5"/>${text(x + bw / 2, y + bh / 2 + size * 0.34, name, COLOR.spark, 'text-anchor="middle" font-weight="700"')}`;
    if (label) out += text(x + bw / 2, y + bh + size * 1.25, label, COLOR.spark, 'text-anchor="middle"');
  }
  return out;
}
