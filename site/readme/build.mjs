// Draws the README's pictures and the social ones with the page's own colours, letters and beam.
//   node site/readme/build.mjs     writes the SVGs here; --social DIR also writes the HTML that is photographed as PNG
import { readFileSync, writeFileSync } from 'node:fs';
import { beam, COLOR } from '../public/assets/beam.js';
import { tall } from '../public/assets/hero.js';

const at = (p) => new URL(p, import.meta.url);
const font = (name, file, weight) => `@font-face{font-family:${name};font-weight:${weight};src:url(data:font/woff2;base64,${readFileSync(at(`../public/assets/${file}`)).toString('base64')})}`;
const fonts = font('Stencil', 'stencil.woff2', 800) + font('"Atkinson Mono"', 'mono.woff2', '200 800');
const text = (x, y, size, fill, t, more = '') => `<text x="${x}" y="${y}" font-size="${size}" fill="${fill}" ${more}>${t}</text>`;
const big = 'font-family="Stencil" font-weight="800"', mono = 'font-family="Atkinson Mono"';
const svg = (w, h, label, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" role="img" aria-label="${label}"><style>${fonts}</style><rect width="${w}" height="${h}" fill="${COLOR.night}"/>${body}</svg>\n`;
const move = (x, y, body) => `<g transform="translate(${x} ${y})">${body}</g>`;
const two = (w, a, b, name, more) => ({ gates: [{ at: w * a, label: '~/.local/bin', name, ...more }, { at: w * b, label: '/usr/bin', name }] });

const TITLE = ["It's installed.", 'But which one runs?'];
export function cover(w, h, { size, top, side, small }) {
  const [one, other] = TITLE, room = h - top - size * 1.2;
  if (w < 800) return text(side, top, size, COLOR.white, one, big) + text(side, top + size * 0.95, size, COLOR.light, other, big) + move(side, top + size * 1.35, tall(w - 2 * side, h - top - size * 1.35, { size: small, block: [small * 6, small * 2.5] }));
  const scene = beam({ w, h: room, half: [room * 0.12, room * 0.46], start: side + 23 * small * 0.6 + small * 0.4, block: [small * 8, small * 3.2], size: small, ...two(w, 0.42, 0.8, 'docker'), shade: '(shadowed)' });
  return text(side, top, size, COLOR.white, one, big) + text(side, top + size * 0.95, size, COLOR.light, other, big)
    + move(0, top + size * 1.2, scene + text(side, room / 2 + small * 0.35, small, COLOR.light, '$ lsinstalled docker', `${mono} font-weight="700"`));
}
function step(w, h, title, more) {
  const block = [120, 44];
  return beam({ w, h, half: [h * 0.11, h * 0.4], block, size: 17, ...more }) + text(0, h + 48, 34, COLOR.white, title, big);
}
const STEPS = [
  ['Two copies: the first one runs', (w) => two(w, 0.27, 0.72, 'docker')],
  ['Broken, hiding the good one', (w) => two(w, 0.27, 0.72, 'black', { broken: true })],
  ['Installed, but not on PATH', (w, h) => ({ ...two(w, 0.27, 0.72, null), half: [h * 0.05, h * 0.2], outside: [{ x: w / 2 - 60, y: h - 74, name: 'node', label: '~/.nvm/…/bin' }] })],
];
const steps = (wide) => STEPS.map(([title, more], i) => {
  const w = wide ? 400 : 640, h = 290;
  return move(wide ? 20 + i * 430 : 20, wide ? 20 : 20 + i * 390, `<svg width="${w}" height="${h + 70}">${step(w, h, title, more(w, h))}</svg>`);
}).join('');

const COVER = "It's installed. But which one runs? A beam of light goes along PATH: the docker in ~/.local/bin takes it, the one in /usr/bin stays in its shadow.";
const THREE = 'Three cases: two copies, and the first one runs; a broken one that hides the good one; one installed but not on PATH.';
const files = {
  'cover.svg': svg(1280, 560, COVER, cover(1280, 560, { size: 118, top: 128, side: 56, small: 19 })),
  'cover-narrow.svg': svg(720, 760, COVER, cover(720, 760, { size: 82, top: 100, side: 32, small: 24 })),
  'steps.svg': svg(1300, 370, THREE, steps(true)),
  'steps-narrow.svg': svg(680, 1170, THREE, steps(false)),
};
for (const [name, body] of Object.entries(files)) writeFileSync(at(name), body);

const dir = process.argv[process.argv.indexOf('--social') + 1];
if (process.argv.includes('--social')) for (const [w, h] of [[1200, 630], [1280, 640]])
  writeFileSync(`${dir}/og-${w}.html`, `<!DOCTYPE html><meta charset="utf-8"><style>body{margin:0}svg{display:block}</style>${svg(w, h, '', cover(w, h, { size: 126, top: 150, side: 60, small: 21 }))}`);
