// The machines, the agent and the parcels of the page, drawn as boxes seen from above. The page is written with them
// (site/build.mjs), and so are the README's pictures.
export const COLOR = { paper: '#EEF2F1', ink: '#0A0E1A', cyan: '#00FFFF', orange: '#FF921C', agent: '#8FE34F', mat: '#C9DBDF', white: '#FFFFFF' };
const { ink, cyan, orange, white } = COLOR;
const METAL = ['#EDF1F2', '#C3CDD2', '#A3B0B7'], CASE = ['#FFFFFF', '#DDE4E6', '#B9C4C9'], DARK = ['#47526A', '#2A3246', '#1B2133'];
const GREEN = [COLOR.agent, '#6CC032', '#4E9A20'], CARD = ['#E7C796', '#D3AC72', '#B58C52'], LIGHT = ['#B8FFFF', cyan, '#00C4D0'];

const C = 0.866, S = 0.5, n = (v) => +v.toFixed(1);
const at = (x, y, z) => `${n((x - y) * C)} ${n((x + y) * S - z)}`;
const face = (fill, ...p) => `<path d="M${p.map((q) => at(...q)).join('L')}Z" fill="${fill}"/>`;
export function box(x, y, z, w, d, h, [top, left, right]) {
  const X = x + w, Y = y + d, Z = z + h;
  return face(left, [x, Y, z], [X, Y, z], [X, Y, Z], [x, Y, Z]) + face(right, [X, Y, z], [X, y, z], [X, y, Z], [X, Y, Z]) + face(top, [x, y, Z], [X, y, Z], [X, Y, Z], [x, Y, Z]);
}
// What is drawn flat, laid on the side that looks left, on the one that looks right, or on the top.
const flat = (m, [x, y, z], body) => `<g transform="matrix(${m} ${at(x, y, z)})">${body}</g>`;
const onLeft = (p, body) => flat(`${C} ${S} 0 1`, p, body), onRight = (p, body) => flat(`${C} ${-S} 0 1`, p, body), onTop = (p, body) => flat(`${C} ${S} ${-C} ${S}`, p, body);
const rect = (x, y, w, h, fill, more = '') => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}" ${more}/>`;
const mat = (w, d) => `<g class="mat">${box(-22, -22, -5, w + 44, d + 44, 5, ['#D5E4E7', '#A9C1C7', '#94AEB5'])}</g>`;
const lamps = (list) => list.map(([x, y, fill], i) => rect(x, y, 4, 4, fill, `class="led" style="--i:${i}" stroke="none"`)).join('');
const fan = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${DARK[1]}"/><g class="fan" style="transform-origin:${x}px ${y}px">${[0, 72, 144, 216, 288].map((a) => `<path d="M${x} ${y}q${r * 0.5} ${-r * 0.1} ${r * 0.35} ${-r * 0.8}q${-r * 0.4} ${-r * 0.1} ${-r * 0.35} ${r * 0.8}Z" fill="${METAL[1]}" stroke="none" transform="rotate(${a} ${x} ${y})"/>`).join('')}</g><circle cx="${x}" cy="${y}" r="${n(r * 0.2)}" fill="${ink}"/>`;

// The inside of a machine: three shelves of programs, and lsinstalled, which goes along them with its light. `hits`: what
// it finds, as [shelf, place, broken].
function inside(w, h, hits) {
  const row = h / 3, tile = (w - 40) / 5, shelves = [];
  for (let s = 0; s < 3; s++) for (let i = 0; i < 5; i++) {
    const hit = hits.find((q) => q[0] === s && q[1] === i);
    if (!hit && (s * 5 + i * 3) % 7 === 4) continue;
    const high = hit ? 0.62 : 0.34 + ((s * 7 + i * 5) % 4) * 0.08;
    shelves.push(rect(n(28 + i * tile), n((s + 0.92 - high) * row), n(tile * 0.74), n(high * row), '#6F7F97', `stroke="none" class="tile${hit ? ` hit${hit[2] ? ' broken' : ''}` : ''}" data-shelf="${s}"`));
  }
  return `<g class="inside" data-row="${n(row)}">${rect(0, 0, w, h, ink)}`
    + `<path class="beam" d="M18 ${n(row * 0.42)}L${w - 3} ${n(row * 0.08)}V${n(row * 0.94)}L18 ${n(row * 0.64)}Z" fill="${cyan}" stroke="none"/>`
    + shelves.join('') + [1, 2, 3].map((s) => `<path d="M22 ${n((s - 0.06) * row)}H${w - 4}" stroke="#A9B8CC" stroke-width="1.6"/>`).join('')
    + `<g class="cube">${rect(6, n(row * 0.3), 13, n(row * 0.46), cyan, 'stroke="none"')}${rect(14, n(row * 0.42), 5, n(row * 0.22), white, 'stroke="none"')}</g></g>`;
}
/** lsinstalled itself: a cube with a lamp. */
export const cube = (s = 26) => `<g class="parcel">${box(-s / 2, -s / 2, 0, s, s, s, LIGHT)}${onRight([s / 2, s / 2, s], rect(s * 0.3, s * 0.3, s * 0.4, s * 0.4, white))}</g>`;

const picture = (kind, body, label = '') => `<svg class="art ${kind}" viewBox="-8 -8 316 316" ${label ? `role="img" aria-label="${label}"` : 'aria-hidden="true"'}><g stroke="${ink}" stroke-width="2" stroke-linejoin="round">${body}</g></svg>`;
const put = (x, y, body) => `<g transform="translate(${x} ${y})">${body}</g>`;

function keys() {
  let k = '';
  for (let r = 0; r < 4; r++) for (let c = 0; c < 11; c++) k += rect(12 + c * 13.4, 14 + r * 12, 11, 9.5, DARK[1], 'stroke="none"');
  return k + rect(50, 64, 60, 10, DARK[1], 'stroke="none"') + rect(52, 82, 56, 26, METAL[1], 'stroke-width="1.4"');
}
const HITS = { laptop: [[1, 3]], desktop: [[0, 1, true], [2, 3]], server: [[2, 1]] };
export const laptop = (hits = HITS.laptop) => picture('laptop', put(132, 142, mat(160, 116) + box(0, 0, 0, 160, 116, 9, METAL) + onTop([0, 0, 9], keys())
  + box(0, 0, 9, 160, 7, 116, METAL) + onLeft([0, 7, 125], rect(5, 5, 150, 104, ink) + `<g transform="translate(9 9)">${inside(142, 96, hits)}</g>`) + put(0, 0, `<g transform="translate(${at(136, 92, 9)})">${cube(22)}</g>`)));
export const desktop = (hits = HITS.desktop) => picture('desktop', put(104, 152, mat(176, 78)
  + box(0, 0, 0, 112, 66, 150, CASE) + onLeft([0, 66, 150], rect(7, 8, 98, 134, DARK[0]) + `<g transform="translate(11 12)">${inside(90, 92, hits)}</g>` + fan(29, 124, 14) + fan(63, 124, 14) + rect(82, 112, 19, 24, GREEN[2], 'stroke-width="1.2"') + lamps([[86, 116, cyan], [86, 126, orange]]))
  + onRight([112, 66, 150], rect(9, 12, 48, 7, DARK[1], 'stroke="none"') + rect(9, 25, 48, 7, DARK[1], 'stroke="none"') + `<circle cx="33" cy="50" r="7" fill="${cyan}"/>` + [0, 1, 2, 3, 4].map((i) => `<path d="M14 ${78 + i * 12}H52" stroke-width="3" stroke="${METAL[2]}"/>`).join(''))
  + box(132, 12, 0, 40, 38, 4, METAL) + box(148, 26, 4, 7, 8, 26, METAL) + box(122, 20, 26, 74, 7, 58, METAL) + onLeft([122, 27, 84], rect(4, 4, 66, 46, ink) + [0, 1, 2, 3].map((i) => rect(10, 11 + i * 9, [40, 26, 48, 18][i], 4, i === 3 ? COLOR.agent : '#6F7F97', 'stroke="none"')).join(''))
  + `<g transform="translate(${at(56, 33, 150)})">${cube(24)}</g>`));
const unit = (y, more = '') => rect(6, y, 98, 19, DARK[0], 'stroke-width="1.4"') + [0, 1, 2, 3, 4].map((i) => rect(11 + i * 12, y + 4, 9, 11, DARK[2], 'stroke="none"')).join('') + more;
export const server = (hits = HITS.server) => picture('server', put(144, 176, mat(110, 96) + box(0, 0, 0, 110, 96, 178, DARK)
  + onLeft([0, 96, 178], unit(8, lamps([[80, 12, cyan], [88, 12, cyan], [96, 12, orange]])) + unit(31, lamps([[80, 35, cyan], [88, 35, COLOR.agent], [96, 35, cyan]])) + rect(6, 53, 98, 78, DARK[0]) + `<g transform="translate(9 56)">${inside(92, 72, hits)}</g>` + unit(134, lamps([[80, 138, cyan], [88, 138, cyan], [96, 138, cyan]])) + unit(155, lamps([[80, 159, COLOR.agent], [88, 159, cyan], [96, 159, cyan]])))
  + onRight([110, 96, 178], [0, 1, 2, 3, 4, 5, 6, 7, 8].map((i) => `<path d="M16 ${26 + i * 16}H80" stroke-width="4" stroke="${DARK[1]}"/>`).join(''))
  + `<g transform="translate(${at(55, 48, 178)})">${cube(24)}</g>`));
/** An AI agent: a terminal with a face, which is a prompt. */
export const agent = (look = 'right') => picture('robot', put(150, 176, `<g class="bob">${box(-44, -30, 0, 26, 60, 12, DARK) + box(18, -30, 0, 26, 60, 12, DARK) + box(-58, -40, 12, 116, 80, 92, GREEN)}`
  + (look === 'right' ? onRight([58, 40, 104], rect(9, 14, 62, 58, ink) + FACE) : onLeft([-58, 40, 104], rect(20, 14, 76, 58, ink) + `<g transform="translate(17 0)">${FACE}</g>`))
  + box(-4, -4, 104, 8, 8, 22, DARK) + box(-9, -9, 126, 18, 18, 14, GREEN) + '</g>'));
const FACE = `<path d="M22 32l13 10-13 10" fill="none" stroke="${COLOR.agent}" stroke-width="6"/><path class="blink" d="M42 54h18" stroke="${COLOR.agent}" stroke-width="6"/>`;
/** A cloned project: a parcel that somebody sent, and the files in it that start something, each on its cord. */
const CORDS = [[104, 30, white, '.mcp.json', 108], [60, 24, orange, '.vscode', 56], [30, 58, cyan, '.claude', 26]];
export const project = () => picture('project', put(128, 164, mat(130, 100) + box(0, 0, 0, 130, 100, 78, CARD) + face('#7E5C30', [6, 6, 78], [124, 6, 78], [124, 94, 78], [6, 94, 78])
  + CORDS.map(([x, y, fill, name, up], i) => { const X = n((x - y) * C), Y = n((x + y) * S - 78 - up); return `<g class="cord" style="--i:${i}"><path d="M${at(x, y, 70)}V${Y}" fill="none" stroke-width="5"/>${rect(X - 12, Y - 26, name.length * 10.4 + 30, 26, white)}${rect(X - 12, Y - 26, 14, 26, fill)}<text x="${X + 9}" y="${Y - 7}" font-size="16" fill="${ink}" stroke="none" font-weight="700" font-family="Atkinson Mono, monospace">${name}</text></g>`; }).join('')
  + face(CARD[1], [0, 100, 78], [130, 100, 78], [130, 134, 62], [0, 134, 62]) + face(CARD[2], [130, 100, 78], [130, 0, 78], [162, 0, 62], [162, 100, 62])
  + onLeft([0, 100, 48], `<text x="10" y="22" font-size="17" fill="${ink}" stroke="none" font-weight="700" font-family="Atkinson Mono, monospace">cloned-repo</text>`)));
/** Without the frame, for the README's pictures. */
export const bare = (svg) => svg.replace(/^<svg[^>]*>|<\/svg>$/g, '');

// What the cube is made of, one slab for each thing.
const slab = (kind, colors, mark, more = '') => `<svg class="slab ${kind}" viewBox="-104 -30 208 134" aria-hidden="true"><g stroke="${ink}" stroke-width="2" stroke-linejoin="round">${box(-50, -50, -34, 100, 100, 18, colors)}${onTop([0, 0, -16], mark)}${more}</g></svg>`;
const line = (d, w = 6, c = ink) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}"/>`;
const gear = Array.from({ length: 10 }, (_, i) => `<path d="M-5 -36h10v12h-10Z" fill="${ink}" transform="rotate(${i * 36})"/>`).join('');
export const SLABS = {
  rust: slab('rust', ['#C9714A', '#A65532', '#7E3D21'], `<g class="fan" style="transform-origin:0 0">${gear}<circle r="26" fill="${ink}"/><circle r="13" fill="#C9714A"/></g>`),
  kernel: slab('kernel', DARK, rect(-22, -22, 44, 44, cyan) + [-14, 0, 14].map((v) => line(`M${v} -40V-22M${v} 22V40M-40 ${v}H-22M22 ${v}H40`, 4, cyan)).join('')),
  books: slab('books', CASE, [0, 1, 2, 3, 4, 5].map((i) => rect(-38 + i * 13, -34, 10, 68, [cyan, METAL[1], orange, METAL[1], COLOR.agent, METAL[1]][i])).join('')),
  crates: slab('crates', CARD, '', [[-30, -30], [2, -30], [-30, 2], [2, 2]].map(([x, y]) => box(x, y, -16, 26, 26, 20, CARD)).join('')),
  strace: slab('strace', METAL, line('M-42 0C-22 -30 22 -30 42 0C22 30 -22 30 -42 0Z', 5) + `<circle r="13" fill="${cyan}"/><circle r="5" fill="${ink}"/>`),
  agents: slab('agents', GREEN, rect(-36, -28, 72, 56, ink) + line('M-22 -12l14 11-14 11', 7, COLOR.agent) + `<path class="blink" d="M0 14h22" stroke="${COLOR.agent}" stroke-width="7"/>`),
};
