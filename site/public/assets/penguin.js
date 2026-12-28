// Where Tux is: behind the page, in the section on packages and in the race.
import { $, all, loop, motion, onPause, wake, watch } from './motion.js';
import { HIGH, TILES, WIDE, board, brush, faint, wall } from './tux.js';

// Behind everything. The light goes over it each time that lsinstalled looks along the shelves of a machine.
const back = $('.behind');
let age = motion.paused ? 9e3 : 0, sweep = -1, turn = 0, there = 1;
// It steps back where there is much to read, and more where another Tux is on screen.
const first = $('.hero'), others = new Set();
watch([$('.wall'), $('.race')], (on, e) => { others[on ? 'add' : 'delete'](e.target); wake(); });
let begins = true;
watch([first], (on) => { begins = on; wake(); }, { rootMargin: '-45% 0px -45% 0px' });
export const light = () => { sweep = 0; };
loop((dt) => {
  if (!motion.paused) { age += dt; if (sweep >= 0 && (sweep += dt / 1900) > 1.2) sweep = -1; }
  if (++turn % 2 && !motion.paused) return true; // thirty times a second are enough for what goes this slowly
  const [g, w, h] = brush(back, 1), big = w > 1000, s = Math.min(h * (big ? 0.78 : 0.6) / HIGH, w * 0.94 / WIDE);
  const to = others.size ? 0.12 : begins ? 1 : 0.5;
  there = motion.paused ? to : there + (to - there) * 0.08;
  back.style.opacity = there.toFixed(2);
  faint(g, big ? w * 0.95 - s * WIDE : (w - s * WIDE) / 2, h * (big ? 0.23 : 0.4) - Math.min(scrollY * 0.03, h * 0.06), s, age, sweep);
  return !motion.paused;
});
addEventListener('resize', wake);

// Built again out of the packages of the distribution that is chosen, and then looked at.
const canvas = $('.wall'), crate = $('.crate'), kinds = $('.distros');
let since = motion.paused ? 9e9 : 0, shown = false;
loop((dt) => {
  if (!shown) return false;
  if (!motion.paused) since += dt; else since = 9e9;
  const [g, w, h] = brush(canvas), reach = (since - 1500) / 1500;
  wall(g, w, h, (t) => { const k = Math.min(Math.max((since - (HIGH - t.y) * 34 - ((t.x * 13) % 7) * 26) / 420, 0), 1); return k ? (1 - k) ** 3 * 14 : 99; },
    (t) => { const d = reach * (WIDE + HIGH) - t.x - t.y * 0.6; return d < 0 ? 0 : d < 2.4 && reach < 1 ? 1 : 2; });
  return since < 3400;
});
function choose(b) {
  for (const x of kinds.children) x.setAttribute('aria-pressed', x === b);
  for (const [c, k] of [['.brings', 'by'], ['.keeps', 'at'], ['.asks-it', 'own']]) $(c, crate).textContent = b.dataset[k];
  since = 0; wake();
}
kinds.addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) choose(b); });
watch([canvas], (on) => { shown = on; wake(); });
onPause(wake);
new ResizeObserver(wake).observe(canvas);

// In the race each parcel is as many files as any other.
export const PARCELS = TILES.length;
export const count = (c, n) => { const [g, w, h] = brush(c); board(g, w, h, n); };
