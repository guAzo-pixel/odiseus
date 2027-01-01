// The sea at the foot of the page, and the ship when there is room for it: what is out of the water is written
// with letters, the water is counted in squares. The words of the page are never over the water.
import { cellOf, chance, colours, letter, sign, vessel } from './written.js';

const blues = [[20, 46, 152], [30, 66, 214], [63, 115, 255], [134, 189, 255], [255, 255, 255]];
const night = [7, 8, 12];
const within = (v, a, b) => Math.min(b, Math.max(a, v));
const pack = ([r, g, b]) => (0xff000000 | b << 16 | g << 8 | r) >>> 0;

// `above` is where the words end and `below` where the buttons start, both from the top of the window. When
// something is wrong there is no ship. `at` is where it is, from 0 to 1 of the width.
export function scene(canvas, measure) {
  const pen = canvas.getContext('2d', { alpha: false }), still = matchMedia('(prefers-reduced-motion: reduce)');
  let wide = 0, high = 0, cell = 0, dots = 0, across = 0, down = 0, image, pixels, ink, light, depth, letters, line = null, last = 0;
  // How much of the ship is out of the water.
  let out = null;

  function fit() {
    if (innerWidth === wide && innerHeight === high) return;
    wide = innerWidth;
    high = innerHeight;
    const much = Math.min(2, Math.max(1, devicePixelRatio || 1));
    dots = cellOf(wide, much);
    cell = dots / much;
    across = Math.ceil(wide / cell);
    down = Math.ceil(high / cell);
    canvas.width = across * dots;
    canvas.height = down * dots;
    canvas.style.width = `${across * cell}px`;
    image = new ImageData(canvas.width, canvas.height);
    pixels = new Uint32Array(image.data.buffer);
    ink = new Int8Array(across * down);
    light = new Float32Array(across * down);
    depth = new Float32Array(across * down);
    letters = new Map();
  }

  function written(k, which) {
    const key = k * 32 + which;
    if (!letters.has(key)) letters.set(key, letter(dots, colours[k], which));
    return letters.get(key);
  }
  function square(i, j, size, colour) {
    const s = Math.max(1, Math.round(dots * size)), edge = (dots - s) >> 1, row = across * dots;
    for (let y = 0, at = (j * dots + edge) * row + i * dots + edge; y < s; y++, at += row) pixels.fill(colour, at, at + s);
  }

  function place(t, size, water, at, sunk) {
    const now = { turn: -0.72 + Math.sin(t * 0.23) * 0.08, roll: Math.sin(t * 0.8) * 0.045, pitch: -Math.sin(t * 0.62 + 1) * 0.04, row: t };
    vessel(size, now, (x, y, near, k, lit) => {
      const a = Math.floor(across * at + x), b = Math.floor(water - size * 0.15 - y + sunk * size * 1.15), n = b * across + a;
      if (a < 0 || a >= across || b < 0 || b >= down || near <= depth[n]) return;
      depth[n] = near;
      ink[n] = k;
      light[n] = lit;
    });
  }

  function draw(t) {
    fit();
    const { above, below, afloat, at = 0.5, rise = 1 } = measure(), room = (below - 44 - above) / cell;
    // The ship needs some 1.5 times its size of height, and air. With less, only the water.
    const size = Math.min(across * (wide < 760 ? 0.31 : 0.2), (room - 3) / 1.5), sails = afloat && size >= 13;
    const wanted = Math.max(below - (sails ? 44 : 14), above + 14) / cell;
    line = line === null || still.matches ? wanted : line + (wanted - line) * 0.16;
    ink.fill(-1);
    depth.fill(-9);
    out = out === null || still.matches ? rise : out + (rise - out) * 0.16;
    if (sails) place(t, size, Math.round(line), at, 1 - out);
    pixels.fill(pack(night));
    const row = across * dots;
    for (let i = 0; i < across; i++) {
      const top = Math.round(line + 0.9 * Math.sin(i * 0.052 + t * 0.9) + 0.6 * Math.sin(i * 0.021 - t * 0.55 + 1)), deep = Math.max(1, down - top);
      for (let j = 0; j < Math.min(down, top); j++) {
        const n = j * across + i;
        if (ink[n] < 0) continue;
        const one = written(ink[n], sign(light[n], i, j));
        for (let y = 0; y < dots; y++) pixels.set(one.subarray(y * dots, (y + 1) * dots), (j * dots + y) * row + i * dots);
      }
      for (let j = Math.max(0, top); j < down; j++) {
        const r = j - top, high = 1 - r / deep;
        if (r === 0) { square(i, j, 0.9, pack(blues[ink[j * across + i] >= 0 || chance(i >> 2, Math.floor(t * 1.2)) > 0.9 ? 4 : 3])); continue; }
        const one = 0.5 + 0.5 * Math.sin(i * 0.066 + j * 0.42 - t * 0.8 + 1.6 * Math.sin(i * 0.023 + t * 0.3)), two = 0.5 + 0.5 * Math.sin(i * 0.11 - j * 0.7 + t * 0.55);
        let much = r < 2 ? 0.86 : within((0.32 + 0.5 * one + 0.22 * two) * (0.35 + 0.75 * high), 0.08, 0.92);
        let colour = blues[one > 0.93 && two > 0.55 && high > 0.4 ? 3 : one > 0.75 && high > 0.3 ? 2 : one > 0.38 ? 1 : 0];
        // The ship, again, in the water.
        const from = top - 1 - Math.round(r * 1.12), sway = within(i + Math.round(1.3 * Math.sin(j * 0.8 + t * 1.6)), 0, across - 1), seen = from >= 0 ? ink[from * across + sway] : -1;
        if (seen >= 0 && chance(i, j) * 0.7 + 0.5 * (1 - high) < 0.6 + 0.3 * Math.sin(j * 1.3 + t * 1.4)) {
          colour = colours[seen].map((v, k) => (v * 0.6 + [33, 72, 220][k] * 0.4) | 0);
          much = 0.24 + 0.5 * high;
        }
        square(i, j, much, pack(colour));
      }
    }
    pen.putImageData(image, 0, 0);
  }

  // What goes wrong here is only a drawing: it never reaches who asks for it.
  const again = () => { try { if (still.matches) draw(2); } catch { /* No drawing. */ } };
  const frame = (now) => {
    // Slowly on purpose: it is water behind some words, on the battery of a phone.
    if (!still.matches && now - last > 48) { last = now; draw(now / 1000); }
    requestAnimationFrame(frame);
  };
  addEventListener('resize', again);
  addEventListener('scroll', again, { passive: true });
  document.fonts?.load('700 12px "JetBrains Mono"').finally(() => { letters?.clear(); again(); });
  draw(2);
  requestAnimationFrame(frame);
  return again;
}

// The water stays under the words of `main`, and at the height of its buttons.
export function under(main) {
  const canvas = document.createElement('canvas');
  canvas.setAttribute('aria-hidden', 'true');
  document.body.prepend(canvas);
  const wide = matchMedia('(min-width: 900px) and (min-height: 560px)');
  return scene(canvas, () => {
    const parts = [...main.querySelectorAll('h1, p, input')].filter((it) => !it.closest('.end') && it.offsetHeight);
    const end = main.querySelector('.end'), rise = Number(main.dataset.rise ?? 1), afloat = main.dataset.ship !== 'no';
    // On a computer the ship is beside the words, as in the page of the download.
    if (main.dataset.computer !== undefined && wide.matches && end) return { above: 60, below: Math.max(innerHeight * 0.72, end.getBoundingClientRect().bottom + 30) + 44, at: 0.74, afloat, rise };
    return {
      above: Math.max(0, ...parts.map((it) => it.getBoundingClientRect().bottom)),
      below: end ? end.getBoundingClientRect().top : innerHeight * 0.84,
      afloat,
      rise,
    };
  });
}
