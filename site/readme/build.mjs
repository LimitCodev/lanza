// Draws the README's pictures and the social ones with the page's own machines, colours, letters and answers.
//   node site/readme/build.mjs     writes the SVGs here; --social DIR also writes the HTML that is photographed as PNG
import { readFileSync, writeFileSync } from 'node:fs';
import { COLOR, agent, bare, desktop, laptop, server } from '../public/assets/iso.js';
import { LOCAL, lookup } from '../public/assets/lookup.js';
import { short } from '../public/assets/places.js';
import { svg as tux } from '../public/assets/tux.js';

const at = (p) => new URL(p, import.meta.url);
const font = (name, file) => `@font-face{font-family:"${name}";font-weight:200 800;src:url(data:font/woff2;base64,${readFileSync(at(`../public/assets/${file}`)).toString('base64')})}`;
const style = `<style>${font('Next', 'next.woff2')}${font('Atkinson Mono', 'mono.woff2')}.beam{display:none}</style>`;
const text = (x, y, size, t, more = '', fill = COLOR.ink) => `<text x="${x}" y="${y}" font-size="${size}" fill="${fill}" ${more}>${t}</text>`;
const big = 'font-family="Next" font-weight="800" letter-spacing="-.025em"', plain = 'font-family="Next"', mono = 'font-family="Atkinson Mono" font-weight="700"';
const svg = (w, h, label, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" role="img" aria-label="${label}">${style}<rect width="${w}" height="${h}" fill="${COLOR.paper}"/>${body}</svg>\n`;
const move = (x, y, k, body) => `<g transform="translate(${x} ${y}) scale(${k})">${body}</g>`;
const cable = (d) => `<g fill="none" stroke-linejoin="round"><path d="${d}" stroke="${COLOR.ink}" stroke-width="9"/><path d="${d}" stroke="${COLOR.white}" stroke-width="5" stroke-dasharray="14 10"/></g>`;

const TITLE = ['Your AI agent asks.', 'Your machine answers.'];
const title = (x, y, size) => TITLE.map((t, i) => text(x, y + i * size, size, t, big)).join('');
export function wide(w, h, size) {
  const k = Math.min((h - size * 2) / 372, (w * 0.775 - 20) / 836), y = h - 312 * k, x = (n) => w * 0.225 + n * 262 * k;
  return move(w * 0.6, 14, 1, tux((h - 20) / 24)) + title(w * 0.045, size * 1.18, size)
    + cable(`M${w * 0.16} ${y + 232 * k}L${x(0) + 150 * k} ${y + 216 * k}L${x(1) + 150 * k} ${y + 222 * k}L${x(2) + 150 * k} ${y + 232 * k}`)
    + move(w * 0.02, y + 48 * k, 0.8 * k, bare(agent())) + move(x(0), y, k, bare(laptop())) + move(x(1), y, k, bare(desktop())) + move(x(2), y, k, bare(server())) + text(w * 0.045, h - 28, 28, 'lsinstalled', mono);
}
const narrow = () => move(90, 180, 1, tux(27)) + title(28, 84, 62)
  + cable('M120 330V640L230 700L470 720L590 725') + move(6, 180, 0.8, bare(agent())) + move(60, 420, 1.12, bare(laptop())) + move(360, 560, 0.72, bare(desktop())) + move(510, 560, 0.66, bare(server()));

const PATHS = [LOCAL, '/usr/local/bin', '/usr/bin'];
const CASES = [['node', PATHS, laptop], ['black', PATHS, desktop], ['docker', ['/usr/bin'], server]];
/** One question and its answer, as the page's port of the rule gives it. */
function step([name, dirs, machine]) {
  const row = lookup(name, dirs), odd = row.kind !== 'cmd', lines = [], w = row.kind.length * 13.4 + 16;
  for (const word of short(row.path ?? row.note).split(' ')) if (lines.length && (lines.at(-1) + word).length < 32) lines[lines.length - 1] += ` ${word}`; else lines.push(word);
  const why = row.path && odd ? 'its interpreter is gone' : row.package ? `package ${row.package} ${row.version}` : '';
  return move(60, 0, 0.92, bare(machine())) + text(0, 340, 24, `$ lsinstalled ${name}`, mono) + `<rect y="358" width="${w}" height="32" fill="${odd ? COLOR.orange : COLOR.cyan}"/>` + text(8, 382, 22, row.kind, mono)
    + [...lines, why].filter(Boolean).map((l, i) => text(0, 420 + i * 28, 21, l, plain)).join('');
}
const steps = (across) => CASES.map((c, i) => move(across ? 40 + i * 430 : 130, across ? 20 : 20 + i * 520, 1, step(c))).join('');

const COVER = 'Your AI agent asks. Your machine answers. An agent asks a laptop, a desktop and a server, each with lsinstalled inside; behind them is Tux, built from packages.';
const THREE = 'Three questions of an agent: node on a laptop, black on a desktop and docker on a server, each with its answer.';
const files = {
  'cover.svg': svg(1280, 560, COVER, wide(1280, 560, 84)), 'cover-narrow.svg': svg(720, 800, COVER, narrow()),
  'steps.svg': svg(1300, 500, THREE, steps(true)), 'steps-narrow.svg': svg(640, 1560, THREE, steps(false)),
};
for (const [name, body] of Object.entries(files)) writeFileSync(at(name), body);

const dir = process.argv[process.argv.indexOf('--social') + 1];
if (process.argv.includes('--social')) for (const [w, h] of [[1200, 630], [1280, 640]])
  writeFileSync(`${dir}/og-${w}.html`, `<!DOCTYPE html><meta charset="utf-8"><style>body{margin:0}svg{display:block}</style>${svg(w, h, '', wide(w, h, 88))}`);
