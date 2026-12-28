import { beam } from './beam.js';
import { FILES, HOME, LOCAL, NAMES, NVM, PACKAGES, lookup } from './lookup.js';

const $ = (s, at = document) => at.querySelector(s);
const calm = matchMedia('(prefers-reduced-motion: reduce)'), across = matchMedia('(min-width: 80rem)');
let paused = calm.matches;
const short = (path) => path.replace(HOME, '~').replace(/versions.*bin/, '…/bin');

// The still pictures are for whoever has no script, and their gradients would be taken for those of the live one.
for (const x of document.querySelectorAll('.still-wide, .still-tall')) x.remove();

// The machine. Everything drawn moves from where it is to where it has to be, so any press can interrupt any other.
const board = $('.board'), svg = $('.live'), lamp = $('.lamp'), list = $('.path'), say = $('#say').dataset;
let order = [LOCAL, '/usr/bin', '/usr/local/bin'], off = [NVM], asked = 'docker', shown = asked;
let reach = 0, drift = 0, sway = 0, target = 0, last = 0, frame = 0, seen = true, held = null;
const rows = () => [...order, ...off];
const place = Object.fromEntries(rows().map((d, i) => [d, i]));

const wake = () => { frame ||= requestAnimationFrame(draw); };
function draw(now) {
  frame = 0;
  const dt = Math.min(now - last, 50), flat = across.matches; last = now;
  const w = svg.clientWidth, h = svg.clientHeight;
  if (!w) return;
  // The light goes back to the lamp before it goes out for another name.
  if (paused) { shown = asked; reach = 1; }
  else if (shown !== asked) { reach -= dt / 170; if (reach < 0.06) { shown = asked; reach = 0.06; } }
  else reach += (1.002 - reach) * (1 - Math.exp(-dt / 150));
  reach = Math.min(reach, 1);
  if (!paused) drift += dt * 0.000035;
  sway += ((paused ? 0 : target) - sway) * (paused ? 1 : 0.08);

  const from = flat ? lamp.offsetWidth : 0, one = ((flat ? w : h) - from) / rows().length, middle = flat ? 0.4 : 0.5;
  let moving = shown !== asked || reach < 1;
  for (const [i, d] of rows().entries()) {
    const to = held?.dir === d ? held.at : i;
    place[d] = paused || held?.dir === d || Math.abs(to - place[d]) < 0.004 ? to : place[d] + (to - place[d]) * (1 - Math.exp(-dt / 85));
    moving ||= place[d] !== to;
  }
  [...list.children].forEach((li, i) => { const by = (place[li.dataset.dir] - i) * one; li.style.transform = by ? `translate${flat ? 'X' : 'Y'}(${by.toFixed(1)}px)` : ''; });

  // A package is looked for by the program it brings.
  const known = NAMES.includes(shown), row = known && lookup(shown, order), pack = row?.kind === 'pkg';
  const file = pack ? PACKAGES[shown].programs[0] : shown, has = (d) => known && file && FILES[d][file];
  const at = (d) => from + (place[d] + middle) * one;
  const block = flat ? [148, 60] : [Math.min(84, w * 0.6), 42], size = flat ? 18 : 14;
  const box = (a) => (flat ? { x: a - block[0] / 2, y: h / 2 - block[1] / 2 } : { x: w / 2 - block[0] / 2, y: a - block[1] / 2 });
  const outside = off.filter(has).map((d) => ({ ...box(at(d)), name: file }));
  if (pack && !file) outside.push({ ...box(from + (order.length - 1 + middle) * one), name: shown });
  svg.setAttribute('viewBox', `0 0 ${w} ${h}`);
  svg.innerHTML = beam({
    w, h, vertical: !flat, start: from, length: from + order.length * one, block, size, outside, reach, drift, sway: flat ? sway * 50 : 0,
    half: flat ? [h * 0.21, h * 0.46] : [w * 0.34, w * 0.46], shade: flat ? '(shadowed)' : '',
    gates: order.map((d) => ({ at: at(d), name: has(d) && file, broken: !!has(d)?.why })),
  });
  if ((moving || !paused) && seen && !document.hidden) wake();
}
new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake(); }).observe(board);
new ResizeObserver(wake).observe(svg);
document.addEventListener('visibilitychange', wake);
// The lamp follows the pointer a little, and every shadow with it. The hidden copy never leaves its own.
board.addEventListener('pointermove', (e) => { if (e.pointerType === 'mouse') { const b = board.getBoundingClientRect(); target = 0.5 - (e.clientY - b.top) / b.height; } });

const icon = (d) => `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="${d}"/></svg>`;
for (const dir of rows()) {
  const li = document.createElement('li');
  li.dataset.dir = dir;
  li.innerHTML = `<strong title="${dir}">${short(dir)}</strong><span class="tools"><button type="button" data-do="up" aria-label="${list.dataset.up}: ${dir}">${icon('M4 13l6-6 6 6')}</button><button type="button" data-do="down" aria-label="${list.dataset.down}: ${dir}">${icon('M4 7l6 6 6-6')}</button><button type="button" role="switch" data-do="on" aria-label="${list.dataset.on}: ${dir}"></button></span>`;
  list.append(li);
}
for (const n of NAMES) {
  const b = document.createElement('button');
  b.type = 'button'; b.textContent = n; b.dataset.name = n;
  $('.names').append(b);
}

let before = {};
// Light passes over an element, and leaves it as it was.
const pass = (el) => { if (!paused) el.animate({ backgroundSize: ['100% 100%', '0% 100%'] }, { duration: 650, easing: 'cubic-bezier(.3,.7,.2,1)' }); };
function show() {
  for (const li of list.children) {
    const i = order.indexOf(li.dataset.dir), set = (what, name, on) => $(`[data-do=${what}]`, li).setAttribute(name, on);
    li.classList.toggle('off', i < 0);
    set('on', 'aria-checked', i >= 0);
    set('on', 'aria-disabled', i >= 0 && order.length === 1);
    set('up', 'aria-disabled', i <= 0);
    set('down', 'aria-disabled', i < 0 || i === order.length - 1);
  }
  for (const b of $('.names').children) b.setAttribute('aria-pressed', b.dataset.name === asked);
  const known = NAMES.includes(asked), row = known ? lookup(asked, order) : { kind: null, path: null, package: null, version: null, note: null };
  $('.say').textContent = known ? explain(row) : say.unknown;
  // `which` gives the first file that may be run, whether it starts or not.
  const which = known && order.find((d) => FILES[d][asked]);
  $('.which code').textContent = `which ${asked}`;
  $('.which span').textContent = which ? `${which}/${asked}` : known ? say.silent : '-';
  $('.ours code').textContent = `lsinstalled ${asked}`;
  $('.result').dataset.kind = row.kind;
  for (const [k, cell] of ['kind', 'path', 'package', 'version', 'note'].map((k, i) => [k, $('.result').children[i].lastChild])) {
    const text = row[k] ?? '-';
    if (cell.textContent === text) continue;
    cell.textContent = text;
    if (before[k] !== undefined) pass(cell);
  }
  before = row;
  wake();
}
function explain(row) {
  const dirs = (l) => l.map(short).join(', '), has = (d) => FILES[d][asked];
  const hidden = order.filter(has).slice(1), away = off.filter(has), parts = [];
  if (row.kind === 'cmd' || row.kind === 'noexec') {
    parts.push(say[row.kind]);
    if (hidden.length) parts.push(say.hides.replace('{dirs}', dirs(hidden)));
    parts.push(row.package ? say.owned : say.unowned);
  } else if (row.kind === 'pkg') parts.push(row.path ? say.runs : PACKAGES[asked].programs.length ? say.blocked : say.none);
  else if (away.length) parts.push((row.note.includes('does not run') ? say.offbroken : say.off).replace('{dirs}', dirs(away)));
  else parts.push(say.missing);
  return parts.join(' ').replace('{dir}', short(row.path?.replace(/\/[^/]+$/, '') ?? '')).replace('{package}', `${row.package} ${row.version}`).replace('{program}', row.path?.split('/').pop());
}
function ask(name) { asked = name; show(); }
$('.names').addEventListener('click', (e) => { const n = e.target.dataset.name; if (n) { $('#name').value = n; ask(n); } });
$('#name').addEventListener('input', (e) => { const n = e.target.value.trim(); if (NAMES.includes(n)) ask(n); });
$('.lamp form').addEventListener('submit', (e) => { e.preventDefault(); const n = $('#name').value.trim(); if (n) ask(n); });

function settle() { // the document's order is the one on screen; moving a focused button would lose its focus
  const focus = document.activeElement;
  for (const d of rows()) list.append([...list.children].find((li) => li.dataset.dir === d));
  if (list.contains(focus)) focus.focus({ preventScroll: true });
  if (frame) cancelAnimationFrame(frame);
  draw(performance.now()); // at once: a row must not be seen, or pressed, where it is going
}
let press = { when: -1e9 };
list.addEventListener('click', (e) => {
  const b = e.target.closest('[data-do]');
  if (!b) return;
  // A second press in the same place repeats the first, which moved its directory from under the pointer.
  const again = e.detail > 0 && e.timeStamp - press.when < 2000 && Math.hypot(e.clientX - press.x, e.clientY - press.y) < 12;
  const what = again ? press.what : b.dataset.do, d = again ? press.dir : b.closest('li').dataset.dir, i = order.indexOf(d), next = order.filter((x) => x !== d);
  press = { what, dir: d, when: e.timeStamp, x: e.clientX, y: e.clientY };
  if (what === 'on') {
    if (i >= 0 && order.length === 1) return;
    off = i < 0 ? off.filter((x) => x !== d) : [d, ...off];
    order = i < 0 ? [...order, d] : next;
  } else {
    const to = i + (what === 'up' ? -1 : 1);
    if (i < 0 || to < 0 || to >= order.length) return;
    next.splice(to, 0, d); order = next;
  }
  settle(); show();
});
list.addEventListener('pointerdown', (e) => {
  const li = e.target.closest('strong')?.closest('li'), d = li?.dataset.dir;
  if (!li || !order.includes(d) || e.button) return;
  e.preventDefault();
  const flat = across.matches, along = (m) => (flat ? m.clientX : m.clientY), size = flat ? li.offsetWidth : li.offsetHeight, was = order.indexOf(d), start = along(e);
  held = { dir: d, at: was };
  li.classList.add('moving');
  const drag = (m) => {
    held.at = Math.max(0, Math.min(order.length - 1, was + (along(m) - start) / size));
    const to = Math.round(held.at);
    if (order[to] !== d) { order = order.filter((x) => x !== d); order.splice(to, 0, d); show(); }
    wake();
  };
  const drop = () => { removeEventListener('pointermove', drag); removeEventListener('pointerup', drop); removeEventListener('pointercancel', drop); held = null; li.classList.remove('moving'); settle(); show(); };
  addEventListener('pointermove', drag); addEventListener('pointerup', drop); addEventListener('pointercancel', drop);
});

// The race: pacman's bar takes its 73 seconds, on screen or not, and the end of the page tells how far it is.
const race = $('.race'), TOTAL = 73, them = $('.them', race), us = $('.us', race), go = $('button', race), late = $('.meanwhile');
let began = null, spent = TOTAL, timer = 0;
function tell() {
  if (began !== null) spent = Math.min((performance.now() - began) / 1000, TOTAL);
  them.style.setProperty('--part', spent / TOTAL);
  $('dd', them).textContent = spent < TOTAL ? `${spent.toFixed(1)} s` : `${TOTAL} s`;
  us.style.setProperty('--part', Math.min(spent, 0.14) / TOTAL);
  const running = began !== null && spent < TOTAL;
  $('span', $('.how-far')).textContent = running ? race.dataset.left.replace('{left}', Math.ceil(TOTAL - spent)) : spent < TOTAL ? '' : race.dataset.done;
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
if (!paused) new IntersectionObserver(([e], o) => { if (e.isIntersecting && !paused) { o.disconnect(); start(); } }, { threshold: 0.6 }).observe(race);

const button = $('.pause');
let held73 = null;
function pause(on) {
  paused = on;
  document.documentElement.classList.toggle('paused', on);
  button.setAttribute('aria-label', on ? button.dataset.play : button.dataset.pause);
  if (on && began !== null) { stop(); held73 = spent; } else if (!on && held73 !== null) { start(held73); held73 = null; }
  wake();
}
button.addEventListener('click', () => pause(!paused));
calm.addEventListener('change', () => pause(calm.matches));

// What the command says is on light, and the light opens when it is reached. Without this script it is simply on.
if (!paused) document.documentElement.classList.add('opens');
const lights = new IntersectionObserver((es) => { for (const e of es) e.target.classList.toggle('seen', e.isIntersecting || e.boundingClientRect.top < 0); }, { rootMargin: '0px 0px -18% 0px' });
document.querySelectorAll('.lit, .end').forEach((x) => lights.observe(x));

// The menu is a PATH too: the section being read is the one that answers.
const links = [...document.querySelectorAll('.top nav a')], nav = $('.top nav');
const reading = new IntersectionObserver((es) => {
  for (const e of es) if (e.isIntersecting) for (const a of links) {
    const on = a.hash === `#${e.target.id}`;
    if (on) { a.setAttribute('aria-current', 'true'); nav.scrollTo({ left: a === links[0] ? 0 : a.offsetLeft - nav.offsetLeft - nav.clientWidth / 2 + a.offsetWidth / 2, behavior: paused ? 'auto' : 'smooth' }); } else a.removeAttribute('aria-current');
  }
}, { rootMargin: '-45% 0px -50% 0px' });
for (const a of links) reading.observe($(a.hash));
reading.observe($('.end'));

for (const b of document.querySelectorAll('[data-copy]')) b.addEventListener('click', async () => {
  const code = $(b.dataset.copy), label = b.dataset.label ??= b.textContent;
  try { await navigator.clipboard.writeText(code.textContent); b.textContent = b.dataset.done; pass(code); setTimeout(() => { b.textContent = label; }, 2500); }
  catch { getSelection().selectAllChildren(code); code.scrollIntoView({ block: 'center' }); } // no clipboard: leave it selected
});
if (paused) pause(true);
show();
