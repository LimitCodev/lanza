// The first scene: an agent asks a machine, lsinstalled looks along its shelves, the answer goes back and is used. Then the
// next machine. Everything goes from where it is to where it has to be, so a press can interrupt it at any point.
import { lookup } from './lookup.js';
import { $, all, loop, motion, onPause, wake, watch } from './motion.js';
import { light } from './penguin.js';
import { full, short } from './places.js';

const room = $('.room'), floor = $('.floor'), wire = $('.wire'), packet = $('.packet'), robot = $('.agent .robot'), talk = $('.talk');
const lines = Object.fromEntries(['wants', 'runs', 'gets', 'does'].map((c) => [c, $(`.${c}`)]));
// The agent types; the question goes; lsinstalled looks; the answer comes; it is read.
const TIMES = [700, 650, 1500, 650, 5200], [TYPES, GOES, LOOKS, COMES, READS] = [0, 1, 2, 3, 4];
const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2), wide = matchMedia('(min-width: 64rem)');

const machines = all('.m', floor).map((el) => {
  const art = $('.art', el), row = lookup(el.dataset.name, el.dataset.dirs.split(':').map(full));
  return { el, art, row, label: $('.label', el), cube: $('.cube', art), beam: $('.beam', art), tiles: all('.hit', art), high: +$('.inside', art).dataset.row, size: 1, x: 0, look: 0 };
});
const tail = $('.tail', wire);
let now = 2, phase = TYPES, spent = -300, seen = true, big = null, wires = '';

function ask(i, by) {
  if (i === now && by && phase < READS) return;
  now = i; phase = TYPES; spent = 0;
  machines.forEach((m, k) => m.el.setAttribute('aria-pressed', k === i));
  write(); wake();
}
/** The answer in few words: what is wrong if something is, or else where it is and what brought it. */
const told = (row) => short(row.kind === 'cmd' ? `${row.path} · ${row.package} ${row.version}` : row.note.split('; ').slice(0, 2).map((x) => x.replace(/^there, but (its .*?):.*/, '$1')).join('; '));
function write() {
  const { el, row } = machines[now], { wants, does, name } = el.dataset, odd = row.kind !== 'cmd';
  const typed = phase > TYPES ? 1 : Math.max(0, spent / TIMES[TYPES]);
  const text = (p, t) => { if (p.textContent !== t) p.textContent = t; };
  text(lines.wants, wants);
  text(lines.runs, `${el.textContent.trim().toLowerCase()}$ lsinstalled ${name.slice(0, Math.ceil(name.length * Math.max(0, typed * 1.6 - 0.6)))}`);
  text(lines.gets.firstElementChild, row.kind);
  text(lines.gets.lastElementChild, told(row));
  text(lines.does, does);
  lines.gets.classList.toggle('odd', odd);
  lines.gets.classList.toggle('yet', phase < READS);
  lines.does.classList.toggle('yet', phase < READS || spent < 700);
  packet.classList.toggle('a', phase >= COMES); packet.classList.toggle('odd', odd);
  text(packet, phase >= COMES ? `${name}: ${row.kind}` : `${name}?`);
  wire.classList.toggle('asks', phase === GOES); wire.classList.toggle('back', phase === COMES || phase === LOOKS);
}
onPause((on) => { if (on) { phase = READS; spent = 1000; write(); } });

/** Where a line of points is, `t` of the way along it. */
function along(points, t) {
  const parts = points.slice(1).map((p, i) => Math.hypot(p[0] - points[i][0], p[1] - points[i][1]));
  let left = t * parts.reduce((a, b) => a + b, 0), i = 0;
  while (i < parts.length - 1 && left > parts[i]) left -= parts[i++];
  const [a, b] = [points[i], points[i + 1]], k = parts[i] ? left / parts[i] : 0;
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
}
loop((dt) => {
  if (!seen && big) return false;
  const quiet = motion.paused, near = (from, to, ms) => (quiet || Math.abs(to - from) < 0.002 ? to : from + (to - from) * (1 - Math.exp(-dt / ms)));
  if (!quiet) {
    spent += dt;
    if (spent > TIMES[phase]) { if (phase === READS) ask((now + 2) % 3); else { phase++; spent = 0; if (phase === LOOKS) light(); } }
    write();
  }
  const t = Math.min(Math.max(spent / TIMES[phase], 0), 1);

  // The machine that is asked comes forward, and the others make room for it.
  const W = floor.clientWidth / 3, [front, rest] = wide.matches ? [1.3, 0.85] : [1.76, 0.62];
  let x = 0; const ends = [];
  machines.forEach((m, i) => {
    m.size = big ? near(m.size, i === now ? front : rest, 140) : i === now ? front : rest;
    const jump = i === now && phase === LOOKS && !quiet ? Math.sin(Math.min(t * 6, 1) * Math.PI) * 7 : 0;
    m.art.style.transform = `translate(${(x - i * W).toFixed(1)}px,${-jump.toFixed(1)}px) scale(${m.size.toFixed(4)})`;
    m.label.style.transform = `translateX(${(x - i * W + (m.size - 1) * W / 2).toFixed(1)}px)`;
    // Along the three shelves, and back to its place.
    const looks = i === now && phase === LOOKS ? t * 3 : i === now && phase > LOOKS ? 3 : 0, shelf = Math.min(Math.floor(looks), 2), part = looks - shelf;
    m.look = near(m.look, looks > 0 && looks < 3 ? shelf : 1, 70);
    m.cube.setAttribute('transform', `translate(0 ${(m.look * m.high).toFixed(1)})`);
    m.beam.style.transform = `translateY(${(m.look * m.high).toFixed(1)}px) scaleX(${(looks > 0 && looks < 3 ? Math.min(1, Math.sin(Math.min(part, 1) * Math.PI) * 1.7) : 0).toFixed(3)})`;
    for (const h of m.tiles) h.classList.toggle('lit-tile', looks > +h.dataset.shelf + 0.35);
    ends.push([x + m.size * W * 0.47, m.size * W * 0.29]);
    x += m.size * W;
  });
  big = true;

  // One cable, from the agent's feet to under each machine.
  const r = room.getBoundingClientRect(), f = floor.getBoundingClientRect(), a = robot.getBoundingClientRect(), t0 = talk.getBoundingClientRect(), base = f.bottom - r.top - 34;
  const from = !wide.matches ? [t0.left - r.left + 28, t0.bottom - r.top - 4] : [a.left - r.left + a.width * 0.6, a.top - r.top + a.height * 0.7];
  const stops = ends.map(([px, up]) => [f.left - r.left + px, base - up]);
  const route = wide.matches ? [from, ...stops] : [from, [from[0], stops[0][1]], ...stops];
  const d = `M${route.map((p) => p.map((v) => v.toFixed(1)).join(' ')).join('L')}`;
  if (d !== wires) { wires = d; for (const p of [wire.children[1], wire.children[2]]) p.setAttribute('d', d); }

  // It goes on down the page.
  if (tail) { const h = $('.hero').getBoundingClientRect(), side = $('.trunk').getBoundingClientRect(); tail.setAttribute('d', `M${from[0].toFixed(1)} ${from[1].toFixed(1)}H${(side.left + 4 - r.left).toFixed(1)}V${(h.bottom - r.top + 1).toFixed(1)}`); }

  const trip = phase === GOES ? ease(t) : phase === COMES ? 1 - ease(t) : -1, on = trip >= 0 && !quiet;
  packet.style.opacity = on ? Math.min(1, Math.sin(Math.PI * Math.min(Math.max(trip, 0.02), 0.98)) * 9) : 0;
  if (on) {
    const [px, py] = along(route.slice(0, route.length - 2 + now), trip);
    packet.style.transform = `translate(${Math.min(Math.max(px, 40), r.width - 50).toFixed(1)}px,${py.toFixed(1)}px) translate(-50%,-70%)`;
  }
  return !quiet || machines.some((m, i) => m.size !== (i === now ? front : rest));
});

floor.addEventListener('click', (e) => {
  const i = machines.findIndex((m) => m.el === e.target.closest('.m'));
  if (i < 0) return;
  ask(i, true);
  if (motion.paused) { phase = READS; spent = 1000; write(); }
});
watch([room], (on) => { seen = on; room.classList.toggle('away', !on); wake(); });
new ResizeObserver(wake).observe(room);
if (!motion.paused) {
  room.classList.add('enters');
  requestAnimationFrame(() => requestAnimationFrame(() => machines.forEach((m, i) => { m.art.style.setProperty('--i', i); setTimeout(() => $('.parcel', m.art).style.cssText = 'transform:none;opacity:1', 60 + i * 170); })));
}
write();
