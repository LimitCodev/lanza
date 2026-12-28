import { $, all, begin, motion, onPause, watch } from './motion.js';
import './room.js';
import { look } from './inside.js';
import { PARCELS, count } from './penguin.js';

// The open machine shows its answer, and goes over it once it is seen.
{ const was = motion.paused; motion.paused = true; look(); motion.paused = was; }
let first = true;
watch([$('.cabinet')], (on) => { if (on && first && !motion.paused) { first = false; look(); } }, { threshold: 0.4 });

all('.belts li').forEach((li, i) => li.style.setProperty('--i', i));
all('.slip ul').forEach((ul) => [...ul.children].forEach((li, i) => li.style.setProperty('--i', i)));
watch(all('h2, .also article, .small-print, .install .show, .row, .layers'), (on, e) => e.target.classList.toggle('seen', on || e.boundingClientRect.top < 0), { rootMargin: '0px 0px 6% 0px' });
watch(all('.belts, .also article, .row, .install .show, .layers'), (on, e) => e.target.classList.toggle('away', !on));

// The race: pacman takes its 73 seconds, on screen or not, and the end of the page tells how far it is.
const race = $('.race'), TOTAL = 73, them = $('.them', race), us = $('.us', race), go = $('button', race), late = $('.meanwhile');
let began = null, spent = TOTAL, timer = 0, kept = null;
for (const side of [us, them]) side.insertAdjacentHTML('beforeend', '<canvas class="cells" aria-hidden="true"></canvas>');
const fill = (side, part) => { const n = Math.floor(part * PARCELS), c = $('.cells', side); if (c.dataset.n !== `${n} ${c.clientWidth}`) { c.dataset.n = `${n} ${c.clientWidth}`; count(c, n); } };
new ResizeObserver(() => tell()).observe(race);
function tell() {
  if (began !== null) spent = Math.min((performance.now() - began) / 1000, TOTAL);
    fill(them, spent / TOTAL); fill(us, Math.min(spent / 0.14, 1));
  const running = began !== null && spent < TOTAL;
  // The number is a measurement: stopped halfway, it says again what was measured.
  $('dd', them).textContent = running ? `${spent.toFixed(1)} s` : `${TOTAL} s`;
  $('.how-far span').textContent = running ? race.dataset.left.replace('{left}', Math.ceil(TOTAL - spent)) : spent < TOTAL ? race.dataset.held.replace('{at}', spent.toFixed(1)) : race.dataset.done;
  go.textContent = running ? race.dataset.stop : race.dataset.start;
  late.hidden = !running;
  late.textContent = late.dataset.text.replace('{at}', Math.floor(spent));
  if (!running) { clearInterval(timer); timer = 0; began = null; }
}
function start(at = 0) { began = performance.now() - at * 1000; timer ||= setInterval(tell, 100); tell(); }
function stop() { tell(); began = null; tell(); }
go.hidden = false;
go.textContent = race.dataset.start;
go.addEventListener('click', () => (began === null ? start() : stop()));
let ran = false;
watch([race], (on) => { if (on && !ran && !motion.paused) { ran = true; start(); } }, { threshold: 0.5 });
onPause((on) => { if (on && began !== null) { stop(); kept = spent; } else if (!on && kept !== null) { start(kept); kept = null; } });

// The button to install is in the header while none is on the page before you.
const near = new Set();
watch([$('.words .actions'), $('#install'), $('.end')], (on, e) => { near[on ? 'add' : 'delete'](e.target); document.documentElement.classList.toggle('show-install', !near.size); });
const links = all('.top nav a');
watch([$('.end .actions')], (on) => document.documentElement.classList.toggle('at-end', on));
watch([$('.hero'), ...links.map((a) => $(a.hash)), $('#install'), $('.end')], (on, e) => { if (on) for (const a of links) if (a.hash === `#${e.target.id}`) a.setAttribute('aria-current', 'true'); else a.removeAttribute('aria-current'); }, { rootMargin: '-45% 0px -50% 0px' });

for (const b of all('[data-copy]')) b.addEventListener('click', async () => {
  const code = $(b.dataset.copy), label = b.dataset.label ??= b.textContent;
  try { await navigator.clipboard.writeText(code.textContent); b.textContent = b.dataset.done; setTimeout(() => { b.textContent = label; }, 2500); }
  catch { getSelection().selectAllChildren(code); b.textContent = b.dataset.refused; setTimeout(() => { b.textContent = label; }, 4000); } // no clipboard: leave it selected
});
begin();
