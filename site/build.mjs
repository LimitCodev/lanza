// Writes site/public/index.html from site/page.html, with the addresses put in and the first picture already drawn for
// whoever has no JavaScript.
//   node site/build.mjs            the test checks that what is committed is what this writes
import { readFileSync, writeFileSync } from 'node:fs';
import { tall, wide } from './public/assets/hero.js';

const at = (p) => new URL(p, import.meta.url);
const id = 'a8844cbca0b3f609'; // printed by `lsinstalled --state` on the invented machine
const values = {
  base: 'https://limitcodev.github.io/lsinstalled/', repo: 'https://github.com/LimitCodev/lsinstalled',
  wide: wide(1440, 380, {}), tall: tall(328, 270, {}), id, id1: id.slice(0, 8), id2: id.slice(8),
};
export const FILE = at('public/index.html');
export const page = () => readFileSync(at('page.html'), 'utf8').replace(/\{(\w+)\}/g, (all, k) => values[k] ?? all);
if (process.argv[1] === at('build.mjs').pathname) writeFileSync(FILE, page());
