// The machine that is open: a drawer for each folder of PATH, which lsinstalled looks into one after another.
import { FILES, LOCAL, NAMES, NVM, PACKAGES, lookup } from './lookup.js';
import { $, all, motion } from './motion.js';
import { short } from './places.js';

const demo = $('#demo'), cabinet = $('.cabinet'), path = $('.path'), names = $('.inside-one .names'), walker = $('.walker'), say = $('#say').dataset;
let order = [LOCAL, '/usr/local/bin', '/usr/bin'], asked = 'docker', timers = [];
const file = (name) => `<span class="file" data-file="${name}">${name}<i></i></span>`;

$('[data-dir=nvm] .files').innerHTML = Object.keys(FILES[NVM]).map(file).join('');
$('[data-dir=nvm]').dataset.dir = NVM;
$('[data-dir=packages] .files').innerHTML = Object.keys(PACKAGES).map(file).join('');
for (const d of order) {
  const li = document.createElement('li');
  li.className = 'drawer'; li.dataset.dir = d;
  li.innerHTML = `<div class="plate">${short(d)}<button type="button" aria-label="${path.dataset.up}: ${d}">${path.dataset.up}</button></div><p class="files">${Object.keys(FILES[d]).map(file).join('')}</p>`;
  path.append(li);
}
for (const n of NAMES) {
  const b = document.createElement('button');
  b.type = 'button'; b.textContent = b.dataset.name = n;
  names.append(b);
}
const drawer = (d) => all('.drawer', cabinet).find((x) => x.dataset.dir === d);

function explain(row) {
  const has = (d) => FILES[d][asked], hidden = order.filter(has).slice(1), parts = [];
  if (row.kind === 'cmd' || row.kind === 'noexec') {
    parts.push(say[row.kind]);
    if (hidden.length) parts.push(say.hides.replace('{dirs}', hidden.map(short).join(', ')));
    parts.push(row.package ? say.owned : say.unowned);
  } else if (row.kind === 'pkg') parts.push(row.path ? say.runs : PACKAGES[asked].programs.length ? say.blocked : say.none);
  else parts.push(FILES[NVM][asked] ? say.off.replace('{dirs}', short(NVM)) : say.missing);
  return parts.join(' ').replace('{dir}', short(row.path?.replace(/\/[^/]+$/, '') ?? '')).replace('{package}', `${row.package} ${row.version}`).replace('{program}', row.path?.split('/').pop());
}
/** What each copy is, once its drawer has been looked into. */
function mark(d, row) {
  const program = row.kind === 'pkg' ? row.path?.split('/').pop() : asked, copies = order.filter((x) => FILES[x][program]);
  const what = d === 'packages' ? (PACKAGES[asked] && (row.package === asked) ? 'starts' : '') : d === NVM ? 'off' : FILES[d][program]?.why && copies[0] === d ? 'broken' : copies[0] === d ? 'starts' : 'hidden';
  const el = $(`[data-file="${d === 'packages' ? asked : program}"]`, drawer(d));
  if (!el || !what) return;
  el.classList.add(what);
  if (d !== 'packages') el.lastElementChild.textContent = path.dataset[what === 'starts' ? 'runs' : what];
}
function answer(row) {
  $('.say').textContent = explain(row);
  $('.ours code').textContent = `$ lsinstalled ${asked}`;
  ['kind', 'path', 'package', 'version', 'note'].forEach((k, i) => { $('.result').children[i].lastChild.textContent = row[k] ?? '-'; });
  // `which` gives the first file that may be run, whether it starts or not.
  const first = order.find((d) => FILES[d][asked]);
  $('.which code').textContent = `$ which ${asked}`;
  $('.which span').textContent = first ? `${first}/${asked}` : say.silent;
}
const stand = (d) => { const x = drawer(d); walker.style.transform = `translateY(${x.offsetTop + (x.offsetParent === cabinet ? 0 : path.offsetTop) + x.offsetHeight / 2 - walker.offsetHeight / 2}px)`; };

/** Goes along the drawers. Another question, or another order, ends this one and starts from where the cube is. */
export function look(name = asked) {
  asked = name;
  timers.forEach(clearTimeout); timers = [];
  for (const b of names.children) b.setAttribute('aria-pressed', b.dataset.name === asked);
  all('.path button').forEach((b, i) => { b.hidden = i === 0; });
  all('.drawer', cabinet).forEach((x) => x.classList.remove('open'));
  all('.file', cabinet).forEach((x) => { x.className = 'file'; x.lastElementChild.textContent = ''; });
  const row = lookup(asked, order), round = [...order, NVM, 'packages'], step = motion.paused ? 0 : 400;
  if (step) {
    $('.say').textContent = say.looking; $('.ours code').textContent = `$ lsinstalled ${asked}`; $('.which code').textContent = `$ which ${asked}`;
    for (const x of [...all('.result dd'), $('.which span')]) x.textContent = '…';
  }
  const visit = (d, i) => {
    if (step) all('.drawer', cabinet).forEach((x) => x.classList.toggle('open', x.dataset.dir === d));
    stand(d); mark(d, row);
    if (i === round.length - 1) timers.push(setTimeout(() => { drawer(d).classList.remove('open'); answer(row); }, step));
  };
  round.forEach((d, i) => (step ? timers.push(setTimeout(visit, 60 + i * step, d, i)) : visit(d, i)));
  if (!step) { timers.forEach(clearTimeout); answer(row); }
}
names.addEventListener('click', (e) => { if (e.target.dataset.name) look(e.target.dataset.name); });
path.addEventListener('click', (e) => {
  const li = e.target.closest('button')?.closest('li');
  if (!li) return;
  const i = order.indexOf(li.dataset.dir), was = new Map(all('li', path).map((x) => [x, x.offsetTop]));
  order.splice(i - 1, 0, ...order.splice(i, 1));
  li.previousElementSibling.before(li);
  if (!motion.paused) for (const [x, y] of was) if (y !== x.offsetTop) x.animate({ translate: [`0 ${y - x.offsetTop}px`, '0 0'] }, { duration: 380, easing: 'cubic-bezier(.2,.8,.2,1)' });
  look();
  const b = $('button', li);
  (b.hidden ? $('button', li.nextElementSibling) : b).focus({ preventScroll: true });
});
new ResizeObserver(() => { if (!timers.length) stand('packages'); }).observe(cabinet);
