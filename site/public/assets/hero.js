// The first picture, for wide and for narrow screens. site/build.mjs also draws the still ones with it.
import { beam } from './beam.js';

export function wide(w, h, more) {
  const side = Math.min(Math.max(16, w * 0.05), 80), start = side + 236;
  const at = (f) => start + (w - start) * f;
  return beam({ w, h, start, half: [h * 0.1, h * 0.47], block: [148, 58], size: 17, shade: '(shadowed)', ...more,
    gates: [{ at: at(0.17), label: '~/.local/bin', name: 'docker' }, { at: at(0.46), label: '/usr/local/bin' }, { at: at(0.76), label: '/usr/bin', name: 'docker' }] })
    + `<text x="${side}" y="${h / 2 + 6}" fill="#00FFFF" font-size="17" font-weight="700" font-family="Atkinson Mono,monospace">$ lsinstalled docker</text>`;
}
export function tall(w, h, more) {
  const size = more.size ?? 14, start = size * 1.9;
  const at = (f) => start + (h - start) * f;
  return beam({ w, h, vertical: true, start, half: [w * 0.1, w * 0.49], block: [82, 38], size, shade: '(shadowed)', ...more,
    gates: [{ at: at(0.27), label: '~/.local/bin', name: 'docker' }, { at: at(0.51), label: '/usr/local/bin' }, { at: at(0.76), label: '/usr/bin', name: 'docker' }] })
    + `<text x="${w / 2}" y="${size * 1.15}" text-anchor="middle" fill="#00FFFF" font-size="${size}" font-weight="700" font-family="Atkinson Mono,monospace">$ lsinstalled docker</text>`;
}
