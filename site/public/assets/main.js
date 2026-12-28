import { beam } from './beam.js';
import { tall, wide } from './hero.js';
import { FILES, HOME, LOCAL, NAMES, NVM, PACKAGES, lookup } from './lookup.js';

const $ = (s, at = document) => at.querySelector(s);
const calm = matchMedia('(prefers-reduced-motion: reduce)');
let paused = calm.matches;
const short = (path) => path.replace(HOME, '~').replace(/versions.*bin/, '…/bin');
const ease = (t) => 1 - (1 - t) ** 3;

// One loop for the page. It sleeps when nothing on screen moves, when paused and when the tab is hidden.
const scenes = [];
let frame = 0;
function wake() { if (!frame) frame = requestAnimationFrame(tick); }
function tick(now) {
  frame = 0;
  let again = false;
  for (const s of scenes) if (s.seen) again = s.draw(now) || again;
  if (again && !document.hidden) wake();
}
function scene(svg, draw) {
  const s = { seen: false, draw: (now) => {
    const w = svg.clientWidth, h = svg.clientHeight;
    if (!w) return false;
    svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
    return draw(now, w, h);
  } };
  scenes.push(s);
  new IntersectionObserver(([e]) => { s.seen = e.isIntersecting; $('.pause').classList.toggle('needed', scenes.some((x) => x.seen)); if (s.seen) wake(); }).observe(svg);
  new ResizeObserver(wake).observe(svg);
}
document.addEventListener('visibilitychange', wake);

// Something that goes from 0 to 1 when started; at once when motion is off.
const run = (ms) => {
  let from = null;
  return { start() { from = undefined; wake(); }, at(now) {
    if (from === null || paused) return 1;
    from ??= now;
    return Math.min((now - from) / ms, 1);
  } };
};

const button = $('.pause');
function pause(on) {
  paused = on;
  document.documentElement.classList.toggle('paused', on);
  button.setAttribute('aria-label', on ? button.dataset.play : button.dataset.pause);
  wake();
}
button.addEventListener('click', () => pause(!paused));
calm.addEventListener('change', () => pause(calm.matches));

// The dust drifts by itself: it is what the pause button stops.
let drift = 0, last = 0;
const float = (now) => { if (!paused) drift += Math.min(now - last, 50) * 0.000035; last = now; return drift; };

// Hero: the lamp follows the pointer a little, and the shadow with it. The second copy never leaves it.
const arrive = run(900);
let sway = 0, target = 0;
$('.hero').addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') { target = 0.5 - e.clientY / innerHeight; wake(); } });
for (const svg of document.querySelectorAll('.scene svg')) scene(svg, (now, w, h) => {
  if (paused) target = 0;
  sway += (target - sway) * (paused ? 1 : 0.08);
  const reach = 0.12 + 0.88 * ease(arrive.at(now));
  svg.innerHTML = svg.classList.contains('wide') ? wide(w, h, { reach, drift: float(now), sway: sway * 70 }) : tall(w, h, { reach, drift: float(now) });
  return !paused;
});
arrive.start();

// Three traps: the same beam meets another program at each step, and at the last one it fills the stage.
const stage = $('.stage'), change = run(700);
let step = 0, open = 0;
scene($('svg', stage), (now, w, h) => {
  const t = ease(change.at(now)), small = w < 640, size = small ? 14 : 18, block = small ? [92, 40] : [150, 66];
  open += ((step === 3 ? 1 : 0) - open) * (paused ? 1 : 0.14);
  const flood = open > 0.02;
  const name = ['docker', 'black', null, null][step];
  const gates = step === 3 ? [] : [{ at: w * (small ? 0.24 : 0.27), label: '~/.local/bin', name, broken: step === 1 }, { at: w * (small ? 0.68 : 0.72), label: '/usr/bin', name }];
  const outside = step === 2 ? [{ x: w * 0.5 - block[0] / 2, y: h - block[1] - size * 2, name: 'node', label: '~/.nvm/…/bin' }] : [];
  const half = step === 2 ? [h * 0.05, h * 0.2] : [h * 0.08, h * 0.34];
  $('svg', stage).innerHTML = beam({ w, h, half: flood ? half.map((x) => x + open * h * 0.6) : half, block, size, gates, outside, reach: step === 3 ? 1 : 0.05 + 0.95 * t, shade: '(shadowed)', drift: float(now), dusty: step !== 3 });
  $('.lines').classList.toggle('on', open > 0.7);
  return !paused || t < 1;
});
const middle = new IntersectionObserver((es) => {
  for (const e of es) if (e.isIntersecting) { step = Number(e.target.dataset.step); change.start(); }
}, { rootMargin: matchMedia('(min-width: 62rem)').matches ? '-55% 0px -40% 0px' : '-76% 0px -19% 0px' });
document.querySelectorAll('[data-step]').forEach((a) => middle.observe(a));

// Demo. Rows are the directories; those off PATH stay below, in the dark.
const list = $('.path'), board = $('.board > svg'), say = $('#say').dataset;
let order = [LOCAL, '/usr/local/bin', '/usr/bin'], off = [NVM], asked = 'docker', from = {};
const slide = run(420), shine = run(600);
const rows = () => [...order, ...off];
const icon = (d) => `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="${d}"/></svg>`;
for (const dir of Object.keys(FILES)) {
  const li = document.createElement('li');
  li.dataset.dir = dir;
  li.innerHTML = `<strong title="${dir}">${short(dir)}</strong><span class="tools"><button type="button" class="grip" tabindex="-1" aria-hidden="true">${icon('M4 6h12M4 10h12M4 14h12')}</button><button type="button" data-do="up" aria-label="${list.dataset.up} ${dir}">${icon('M4 13l6-6 6 6')}</button><button type="button" data-do="down" aria-label="${list.dataset.down} ${dir}">${icon('M4 7l6 6 6-6')}</button><button type="button" role="switch" data-do="on" aria-label="${list.dataset.on}: ${dir}"></button></span>`;
  list.append(li);
}
for (const n of NAMES) {
  const b = document.createElement('button');
  b.type = 'button'; b.textContent = n; b.dataset.name = n;
  $('.names').append(b);
}
$('.names').addEventListener('click', (e) => { if (e.target.dataset.name) { asked = e.target.dataset.name; shine.start(); show(); } });

function show() {
  for (const li of list.children) {
    const d = li.dataset.dir, i = order.indexOf(d);
    li.classList.toggle('off', i < 0);
    $('.grip', li).setAttribute('aria-disabled', i < 0);
    $('[data-do=on]', li).setAttribute('aria-checked', i >= 0);
    $('[data-do=on]', li).setAttribute('aria-disabled', i >= 0 && order.length === 1);
    $('[data-do=up]', li).setAttribute('aria-disabled', i <= 0);
    $('[data-do=down]', li).setAttribute('aria-disabled', i < 0 || i === order.length - 1);
  }
  for (const b of document.querySelectorAll('.names button')) b.setAttribute('aria-pressed', b.dataset.name === asked);
  const row = lookup(asked, order);
  $('.say').textContent = explain(row);
  $('.result').innerHTML = Object.entries(row).map(([k, v]) => `<div ${k === 'kind' ? `data-kind="${v}"` : ''}><dt>${k}</dt><dd>${(v ?? '-').replaceAll('/', '/<wbr>')}</dd></div>`).join('');
  wake();
}
function explain(row) {
  const dirs = (list) => list.map((d) => short(d)).join(', ');
  const has = (d) => FILES[d][asked];
  const hidden = order.filter(has).slice(1), away = rows().filter((d) => !order.includes(d) && has(d));
  const parts = [];
  if (row.kind === 'cmd' || row.kind === 'noexec') {
    parts.push(say[row.kind]);
    if (hidden.length) parts.push(say.hides.replace('{dirs}', dirs(hidden)));
    parts.push(row.package ? say.owned : say.unowned);
  } else if (row.kind === 'pkg') parts.push(row.path ? say.runs : PACKAGES[asked].programs.length ? say.blocked : say.none);
  else if (away.length) parts.push((row.note.includes('does not run') ? say.offbroken : say.off).replace('{dirs}', dirs(away)));
  else parts.push(say.missing);
  return parts.join(' ').replace('{dir}', short(row.path?.replace(/\/[^/]+$/, '') ?? '')).replace('{package}', `${row.package} ${row.version}`).replace('{program}', row.path?.split('/').pop());
}
/** Changes the order: the beam slides from where each gate was, and the light falls on whichever is nearest meanwhile. */
function move(next, nextOff = off) {
  const t = places(performance.now());
  from = t; order = next; off = nextOff;
  slide.start(); show();
}
const places = (at) => {
  const t = ease(slide.at(at));
  return Object.fromEntries(rows().map((d, i) => [d, (from[d] ?? i) + (i - (from[d] ?? i)) * t]));
};
function settle() { // the document's order is the one on screen; moving a focused button would lose its focus
  const focus = document.activeElement;
  rows().forEach((d) => list.append([...list.children].find((li) => li.dataset.dir === d)));
  if (list.contains(focus)) focus.focus({ preventScroll: true });
}
list.addEventListener('click', (e) => {
  const b = e.target.closest('[data-do]');
  if (!b || b.getAttribute('aria-disabled') === 'true') return;
  const d = b.closest('li').dataset.dir, i = order.indexOf(d), next = order.filter((x) => x !== d);
  if (b.dataset.do === 'on') move(i < 0 ? [...order, d] : next, i < 0 ? off.filter((x) => x !== d) : [d, ...off]);
  else { next.splice(i + (b.dataset.do === 'up' ? -1 : 1), 0, d); move(next); }
  settle();
});
list.addEventListener('pointerdown', (e) => {
  const grip = e.target.closest('.grip'), li = grip?.closest('li'), d = li?.dataset.dir;
  if (!grip || !order.includes(d) || e.button) return;
  e.preventDefault();
  const height = li.offsetHeight, y0 = e.clientY, was = order.indexOf(d);
  li.classList.add('moving');
  const drag = (m) => {
    const y = Math.max(-was, Math.min(order.length - 1 - was, (m.clientY - y0) / height));
    const to = was + Math.round(y);
    if (order[to] !== d) { const next = order.filter((x) => x !== d); next.splice(to, 0, d); move(next); }
    [...list.children].forEach((other, i) => { other.style.transform = other === li ? `translateY(${y * height}px)` : `translateY(${(rows().indexOf(other.dataset.dir) - i) * height}px)`; });
  };
  const drop = () => {
    removeEventListener('pointermove', drag);
    li.classList.remove('moving');
    for (const other of list.children) other.style.transform = '';
    settle();
  };
  addEventListener('pointermove', drag);
  addEventListener('pointerup', drop, { once: true });
  addEventListener('pointercancel', drop, { once: true });
});
scene(board, (at, w, h) => {
  const all = rows(), high = h / all.length, where = places(at), small = w < 260;
  // A package is looked for by the program it brings.
  const files = lookup(asked, order).kind === 'pkg' ? PACKAGES[asked].programs[0] : asked;
  const block = small ? [80, 42] : [150, 54], size = small ? 14 : 17;
  const gates = order.map((d) => ({ at: (where[d] + 0.5) * high, name: FILES[d][files] && files, broken: !!FILES[d][files]?.why }));
  const outside = off.filter((d) => FILES[d][files]).map((d) => ({ x: w / 2 - block[0] / 2, y: (where[d] + 0.5) * high - block[1] / 2, name: files }));
  if (!files) outside.push({ x: w / 2 - block[0] / 2, y: (order.length - 0.5) * high - block[1] / 2, name: asked });
  const wall = order.length * high;
  board.innerHTML = beam({ w, h, vertical: true, length: wall, half: [Math.min(w * 0.36, 130), Math.min(w * 0.48, 230)], block, size, gates, outside, reach: 0.08 + 0.92 * ease(shine.at(at)), drift: float(at) });
  return !paused || slide.at(at) < 1 || shine.at(at) < 1;
});
settle(); show();

// Bars grow when seen. The class goes on only here, so without this script they are simply there.
if (!paused) document.documentElement.classList.add('moving-bars');
const grow = new IntersectionObserver((es) => { for (const e of es) if (e.isIntersecting) e.target.classList.add('seen'); }, { threshold: 0.4 });
document.querySelectorAll('.bars').forEach((b) => grow.observe(b));

for (const b of document.querySelectorAll('.copy')) b.addEventListener('click', async () => {
  const code = $('code', b.parentElement), label = b.dataset.label ??= b.textContent;
  try { await navigator.clipboard.writeText(code.textContent); b.textContent = b.dataset.done; setTimeout(() => { b.textContent = label; }, 2000); }
  catch { getSelection().selectAllChildren(code); } // no clipboard: leave it selected
});
if (paused) pause(true);
