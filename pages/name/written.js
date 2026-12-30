// How what is out of the water is written, exactly as in the panel (src/panel/sea.js): the same letters, the same
// light, the same size and the same ship. A test of `name.test.js` says when the panel changes any of it.
import { inks, moving, points } from './ship.js';

// Letters, from little ink to much.
const letters = [".'·", "-:~", "=+;", "oc*", "xsz", "XZ%", "#&8", "@MB"];
const dots = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const dither = (x, y) => (dots[(y & 7) * 8 + (x & 7)] + 0.5) / 64;
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const night = [7, 8, 12];
export const chance = (x, y = 0) => {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};

// The colours of the ship as they are written: the band of its sail is a little lighter.
export const colours = inks.map((c, m) => (m === 3 ? c.map((x) => Math.min(255, x + (255 - x) * 0.14) | 0) : c));

// How many dots of the screen a cell has.
export const cellOf = (wide, much) => Math.round((wide < 760 ? 5.5 : clamp(wide / 176, 6.5, 10)) * much);

// Which letter goes in a cell, from its light: how much ink it has, from 0 to 7, and which one of the three.
export function sign(light, i, j) {
  const l = Math.floor(clamp(light * 7.6 + (dither(i, j) - 0.5) * 0.7, 0, 7));
  return l * 3 + Math.floor(chance(i, j + (l << 4)) * 3);
}

// One letter, over its own colour turned down: without it the ship falls apart. `size` is in dots.
export function letter(size, colour, which) {
  const l = Math.floor(which / 3), f = l / 7, g = Object.assign(document.createElement('canvas'), { width: size, height: size }).getContext('2d', { willReadFrequently: true });
  const over = (k) => `rgb(${colour.map((v, i) => Math.round(night[i] + (v - night[i]) * k))})`, bright = 0.84 + 0.16 * f;
  g.fillStyle = over(bright * (0.46 + 0.12 * f));
  g.fillRect(0, 0, size, size);
  g.fillStyle = over(bright);
  g.font = `700 ${size * 1.1}px "JetBrains Mono", ui-monospace, monospace`;
  g.textAlign = 'center';
  g.textBaseline = 'middle';
  g.fillText(letters[Math.max(l, 2)][which % 3], size / 2, size * 0.55);
  return new Uint32Array(g.getImageData(0, 0, size, size).data.buffer);
}

// The ship, `r` cells from its middle to its ends: each cell is what is nearest. `put` gets how far each one is from
// the middle, to the right and up, how near it is, its ink and its light. Its oars go at `row`.
let ship;
export function vessel(r, { turn = -0.72, roll = 0, pitch = 0, tilt = 0.07, row = 0 }, put) {
  ship ??= points();
  const by = (a) => [Math.cos(a), Math.sin(a)], [ca, sa] = by(turn), [cr, sr] = by(roll), [cp, sp] = by(pitch), [ct, st] = by(tilt);
  const mark = (x, y, z, m, lit, nx, ny, nz) => {
    let a = x * cp - y * sp, b = x * sp + y * cp;
    x = a; y = b * cr - z * sr; z = b * sr + z * cr;
    a = x * ca + z * sa; z = -x * sa + z * ca; x = a;
    a = y * ct - z * st; z = y * st + z * ct; y = a;
    const k = r / (1 - z * 0.16);
    if (lit) return void put(x * k, y * k, z, m, lit);
    a = nx * cp - ny * sp; b = nx * sp + ny * cp; nx = a; ny = b * cr - nz * sr; nz = b * sr + nz * cr;
    a = nx * ca + nz * sa; nz = -nx * sa + nz * ca; nx = a;
    a = ny * ct - nz * st; nz = ny * st + nz * ct; ny = a;
    if (nz < 0) { nx = -nx; ny = -ny; nz = -nz; }
    put(x * k, y * k, z, m, Math.max(0.16, 0.24 + 0.86 * (nx * 0.24 + ny * 0.42 + nz * 0.84)));
  };
  for (let i = 0; i < ship.length; i += 7) mark(ship[i], ship[i + 1], ship[i + 2], ship[i + 6], 0, ship[i + 3], ship[i + 4], ship[i + 5]);
  moving(row, Math.ceil(r * 1.2), mark);
}
