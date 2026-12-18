# Logo

`assets/logo.svg`, 299 bytes. *Lanza* is Spanish for both "launch" and "spear": a spear pointing up and to the right,
blade and shaft, reads as both. The shape alone carries it, so it survives one color and 16 px.

## Palette

| name | color | role |
|---|---|---|
| Filo (edge) | `#00FFFF` | blade |
| Chispa (spark) | `#FF921C` | shaft |
| Noche (night) | `#0A0E1A` | tile, the launcher's own `BG` |

Chosen by `python3 -I assets/palette.py`, which searches every color on the 18-bit grid for the ones that change least
when a display shows them with fewer bits, and that keep WCAG AAA contrast (7:1) against `BG`.

- `#00FFFF` is the one cyan shown exactly at every depth: 1-bit (as white), 3-bit, 8-bit RGB332, web-safe 216, 15-bit
  RGB555, 16-bit RGB565, 18-bit RGB666 (most TN laptop panels), xterm-256 and 24-bit. Error 0 in all of them.
- `#FF921C` is the most saturated of the three oranges tied for the smallest worst-case error over those depths
  (0.023 in OKLab, about one just-noticeable difference, at xterm-256; under 0.016 everywhere else), and its red is
  exact at every depth.
- Blue against orange is the pair that stays apart for every color-vision deficiency (Okabe & Ito 2008, *Color
  Universal Design*; Wong 2011, *Nature Methods* 8:441).

Measured, after quantizing all three colors to each depth:

| depth | cyan : BG | orange : BG |
|---|---|---|
| RGB666 | 15.6 | 8.7 |
| RGB565 | 15.6 | 8.7 |
| RGB555 | 15.2 | 8.7 |
| RGB332 | 16.7 | 9.4 |
| web-safe 216 | 16.0 | 9.4 |
| xterm-256 | 14.9 | 7.8 |

Simulated with Machado, Oliveira & Fernandes 2009 (severity 1.0), cyan and orange stay 0.31 (protan), 0.24 (deutan)
and 0.36 (tritan) apart in OKLab, and both keep at least 7.1:1 against `BG`. At 1 bit, thresholded at mid gray, blade
and shaft are white and the tile black.

The launcher's `NEON` (`#00E5FF`) drifts 0.07 in OKLab at 8 bits; it is left as is because the golden frames depend
on it.
