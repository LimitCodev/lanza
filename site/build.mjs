// Writes site/public/index.html from site/page.html, with the addresses and the drawings put in.
//   node site/build.mjs            the test checks that what is committed is what this writes
import { readFileSync, writeFileSync } from 'node:fs';
import { SLABS, agent, cube, desktop, laptop, project, server } from './public/assets/iso.js';

const at = (p) => new URL(p, import.meta.url);
const id = 'a8844cbca0b3f609'; // printed by `lsinstalled --state` on the invented machine
const values = {
  base: 'https://limitcodev.github.io/lsinstalled/', repo: 'https://github.com/LimitCodev/lsinstalled',
  laptop: laptop(), desktop: desktop(), server: server(), project: project(), ...SLABS, robot: agent(), reader: agent('left'), id,
  cube: `<svg class="courier" viewBox="-26 -40 52 56" aria-hidden="true"><g stroke="#0A0E1A" stroke-width="2.4" stroke-linejoin="round">${cube(26)}</g></svg>`,
};
export const FILE = at('public/index.html');
export const page = () => readFileSync(at('page.html'), 'utf8').replace(/\{(\w+)\}/g, (all, k) => values[k] ?? all);
if (process.argv[1] === at('build.mjs').pathname) writeFileSync(FILE, page());
