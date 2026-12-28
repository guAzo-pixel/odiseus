// The sea at the foot of the page, and the ship when there is room for it: what is out of the water is written
// with letters, the water is counted in squares. The words of the page are never over the water.
import { inks, points } from './ship.js';

const signs = ['.:', ';=', '+s', 'xz', 'ZX', '%&', '#8', 'M@'];
const blues = [[20, 46, 152], [30, 66, 214], [63, 115, 255], [134, 189, 255], [255, 255, 255]];
const night = [7, 8, 12];
const within = (v, a, b) => Math.min(b, Math.max(a, v));
const pack = ([r, g, b]) => (0xff000000 | b << 16 | g << 8 | r) >>> 0;
const chance = (i, j) => { const h = Math.sin(i * 127.1 + j * 311.7) * 43758.5453; return h - Math.floor(h); };

// `above` is where the words end and `below` where the buttons start, both from the top of the window. When
// something is wrong there is no ship. `at` is where it is, from 0 to 1 of the width.
export function scene(canvas, measure) {
  const pen = canvas.getContext('2d', { alpha: false }), still = matchMedia('(prefers-reduced-motion: reduce)');
  const ship = points();
  let wide = 0, high = 0, cell = 0, dots = 0, across = 0, down = 0, image, pixels, ink, light, depth, letters, line = null, last = 0;

  function fit() {
    if (innerWidth === wide && innerHeight === high) return;
    wide = innerWidth;
    high = innerHeight;
    cell = Math.max(5, Math.round(Math.min(wide / 70, high / 110)));
    dots = Math.round(cell * Math.min(2, devicePixelRatio || 1));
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

  // One letter, over its own colour turned down: without it the ship falls apart.
  function letter(k, level, other) {
    const key = k * 16 + level * 2 + other;
    if (!letters.has(key)) {
      const small = Object.assign(document.createElement('canvas'), { width: dots, height: dots }), g = small.getContext('2d');
      const f = (level + 1) / 8, paint = (much) => `rgb(${inks[k].map((v) => Math.min(255, v * much) | 0)})`;
      g.fillStyle = paint(0.3 + 0.4 * f);
      g.fillRect(0, 0, dots, dots);
      g.fillStyle = paint(0.58 + 0.6 * f);
      g.font = `700 ${dots * 1.08}px "JetBrains Mono", monospace`;
      g.textAlign = 'center';
      g.textBaseline = 'middle';
      g.fillText(signs[level][other], dots / 2, dots * 0.54);
      letters.set(key, new Uint32Array(g.getImageData(0, 0, dots, dots).data.buffer));
    }
    return letters.get(key);
  }
  function square(i, j, size, colour) {
    const s = Math.max(1, Math.round(dots * size)), edge = (dots - s) >> 1, row = across * dots;
    for (let y = 0, at = (j * dots + edge) * row + i * dots + edge; y < s; y++, at += row) pixels.fill(colour, at, at + s);
  }

  function place(t, size, water, at) {
    const roll = 0.05 * Math.sin(t * 0.8 + 1), pitch = 0.03 * Math.sin(t * 0.8), turn = -0.42 + 0.03 * Math.sin(t * 0.8 + 0.5), tilt = 0.1;
    const spin = (x, y, z) => {
      const a = y * Math.cos(roll) - z * Math.sin(roll), b = y * Math.sin(roll) + z * Math.cos(roll);
      const c = x * Math.cos(pitch) - a * Math.sin(pitch), d = x * Math.sin(pitch) + a * Math.cos(pitch);
      const e = c * Math.cos(turn) + b * Math.sin(turn), f = b * Math.cos(turn) - c * Math.sin(turn);
      return [e, d * Math.cos(tilt) - f * Math.sin(tilt), f * Math.cos(tilt) + d * Math.sin(tilt)];
    };
    const [x, y, z] = [spin(1, 0, 0), spin(0, 1, 0), spin(0, 0, 1)], by = (p, i, k) => p[i] * x[k] + p[i + 1] * y[k] + p[i + 2] * z[k];
    for (let i = 0; i < ship.length; i += 7) {
      const a = Math.round(across * at + by(ship, i, 0) * size), b = Math.round(water - (by(ship, i, 1) + 0.17) * size);
      if (a < 0 || a >= across || b < 0 || b >= down) continue;
      const n = b * across + a, near = by(ship, i, 2);
      if (near <= depth[n]) continue;
      const face = by(ship, i + 3, 2) < 0 ? -1 : 1;
      depth[n] = near;
      ink[n] = ship[i + 6];
      light[n] = within(0.3 + 0.78 * Math.max(0, face * (-0.38 * by(ship, i + 3, 0) + 0.5 * by(ship, i + 3, 1) + 0.78 * by(ship, i + 3, 2))), 0, 1);
    }
  }

  function draw(t) {
    fit();
    const { above, below, afloat, at = 0.5 } = measure(), room = (below - 44 - above) / cell;
    // The ship needs some 1.5 times its size of height, and air. With less, only the water.
    const size = Math.min(across * 0.33, 34, (room - 3) / 1.5), sails = afloat && size >= 13;
    const wanted = Math.max(below - (sails ? 44 : 14), above + 14) / cell;
    line = line === null || still.matches ? wanted : line + (wanted - line) * 0.16;
    ink.fill(-1);
    depth.fill(-9);
    if (sails) place(t, size, Math.round(line), at);
    pixels.fill(pack(night));
    const row = across * dots;
    for (let i = 0; i < across; i++) {
      const top = Math.round(line + 0.9 * Math.sin(i * 0.052 + t * 0.9) + 0.6 * Math.sin(i * 0.021 - t * 0.55 + 1)), deep = Math.max(1, down - top);
      for (let j = 0; j < Math.min(down, top); j++) {
        const n = j * across + i;
        if (ink[n] < 0) continue;
        const one = letter(ink[n], within(light[n] * 8 | 0, 0, 7), chance(i, j) > 0.5 ? 1 : 0);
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
          colour = inks[seen].map((v, k) => (v * 0.6 + [33, 72, 220][k] * 0.4) | 0);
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
  return scene(canvas, () => {
    const parts = [...main.querySelectorAll('h1, p, input')].filter((it) => !it.closest('.end') && it.offsetHeight);
    const end = main.querySelector('.end');
    return {
      above: Math.max(0, ...parts.map((it) => it.getBoundingClientRect().bottom)),
      below: end ? end.getBoundingClientRect().top : innerHeight * 0.84,
      afloat: main.dataset.ship !== 'no',
    };
  });
}
