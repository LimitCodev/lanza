// What moves shares one loop, one pause and one way to know what is on screen.
export const $ = (s, at = document) => at.querySelector(s);
export const all = (s, at = document) => [...at.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)'), told = [], loops = new Set();
export const motion = { paused: calm.matches };
let frame = 0, last = 0;

function turn(now) {
  frame = 0;
  const dt = Math.min(now - last, 50); last = now;
  let more = false;
  for (const f of loops) more = f(dt) || more;
  if (more && !document.hidden) wake();
}
export const wake = () => { frame ||= requestAnimationFrame(turn); };
/** `f(ms)` draws and says whether it goes on. */
export const loop = (f) => { loops.add(f); wake(); };
export const onPause = (f) => told.push(f);
document.addEventListener('visibilitychange', wake);

const button = $('.pause');
function pause(on) {
  motion.paused = on;
  document.documentElement.classList.toggle('paused', on);
  button.setAttribute('aria-label', on ? button.dataset.play : button.dataset.pause);
  for (const f of told) f(on);
  wake();
}
button.addEventListener('click', () => pause(!motion.paused));
calm.addEventListener('change', () => pause(calm.matches));
export const begin = () => { if (motion.paused) pause(true); };

/** `f(on screen, entry)` each time that changes. */
export function watch(els, f, options) {
  const o = new IntersectionObserver((es) => es.forEach((e) => f(e.isIntersecting, e)), options);
  els.forEach((e) => o.observe(e));
}
