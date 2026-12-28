// The one line of the design: what is out of the water is written with letters, and what is under it is counted
// in squares. All of it is written in one image and put at once, because the stick draws without a graphics card.
import { inks, points } from './ship.js';

const signs = ['.:', ';=', '+s', 'xz', 'ZX', '%&', '#8', 'M@'];
const night = 0xff0c0807;
const phases = 36;
export const within = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
export const mix = (a, b, k) => a + (b - a) * k;
export const chance = (i, j = 0) => {
  let h = Math.imul(i | 0, 374761393) ^ Math.imul(j | 0, 668265263);
  h = Math.imul(h ^ h >>> 13, 1274126177);
  return ((h ^ h >>> 16) >>> 0) / 4294967296;
};
const pack = (r, g, b) => (0xff000000 | (b & 255) << 16 | (g & 255) << 8 | r & 255) >>> 0;
const blues = [[20, 46, 152], [30, 66, 214], [63, 115, 255], [134, 189, 255], [255, 255, 255]].map((c) => pack(...c));
// With fewer shades there are fewer letters to keep.
const rounded = ([r, g, b]) => 0x1000000 | (r & 248) << 16 | (g & 248) << 8 | b & 248;
const shipInks = inks.map(rounded);

export function water(canvas) {
  const pen = canvas.getContext('2d', { alpha: false });
  const ship = points();
  const it = { across: 0, down: 0, cell: 0, unit: 0, tall: false, line: 0 };
  let wide = 0, high = 0, dots = 0, image, pixels, ink, light, loose, top, clock = 0, rings = [];
  let sizes = new Map(), letters = new Map(), ships = { size: 0, all: [] }, opened = { x: 0, far: 1e9, calm: 1 };

  // Whether the window has another size.
  it.fit = () => {
    if (innerWidth === wide && innerHeight === high) return false;
    [wide, high] = [innerWidth, innerHeight];
    it.tall = high > wide;
    it.cell = Math.max(5, Math.round(Math.min(wide / (it.tall ? 70 : 190), high / (it.tall ? 125 : 106))));
    dots = Math.round(it.cell * Math.min(2, devicePixelRatio || 1));
    it.across = Math.ceil(wide / it.cell);
    it.down = Math.ceil(high / it.cell);
    canvas.width = it.across * dots;
    canvas.height = it.down * dots;
    canvas.style.width = `${it.across * it.cell}px`;
    image = new ImageData(canvas.width, canvas.height);
    pixels = new Uint32Array(image.data.buffer);
    const all = it.across * it.down;
    [ink, light, loose, top] = [new Uint32Array(all), new Float32Array(all), new Uint8Array(all), new Int16Array(it.across)];
    // How high a thing is.
    it.unit = Math.round(Math.min(high / it.cell * (it.tall ? 0.3 : 0.47), wide / it.cell * (it.tall ? 0.62 : 0.3)));
    sizes = new Map();
    letters = new Map();
    ships = { size: 0, all: [] };
    return true;
  };

  // One letter, over its own colour turned down.
  function letter(colour, level, other) {
    const key = (colour & 0xffffff) * 16 + level * 2 + other;
    let kept = letters.get(key);
    if (kept) return kept;
    const c = [colour >> 16 & 255, colour >> 8 & 255, colour & 255], f = (level + 1) / 8;
    const small = Object.assign(document.createElement('canvas'), { width: dots, height: dots }), g = small.getContext('2d', { willReadFrequently: true });
    g.fillStyle = `rgb(${c.map((v) => v * (0.3 + 0.4 * f) | 0)})`;
    g.fillRect(0, 0, dots, dots);
    g.fillStyle = `rgb(${c.map((v) => Math.min(255, v * (0.58 + 0.6 * f)) | 0)})`;
    g.font = `700 ${dots * 1.08}px "JetBrains Mono", monospace`;
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    g.fillText(signs[level][other], dots / 2, dots * 0.54);
    kept = new Uint32Array(g.getImageData(0, 0, dots, dots).data.buffer);
    letters.set(key, kept);
    return kept;
  }
  function square(i, j, size, colour) {
    const s = Math.max(1, Math.round(dots * size)), edge = (dots - s) >> 1, row = it.across * dots;
    for (let y = 0, at = (j * dots + edge) * row + i * dots + edge; y < s; y++, at += row) pixels.fill(colour, at, at + s);
  }

  // A thing, `size` cells high, made once.
  it.made = (thing, size) => {
    const h = Math.max(6, Math.round(size * thing.high)), key = `${thing.id} ${h}`;
    if (!sizes.has(key)) {
      const w = Math.max(5, Math.round(h * thing.wide)), colours = new Uint32Array(w * h), lights = new Float32Array(w * h);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const seen = thing.draw((x + 0.5) / w, (y + 0.5) / h, w, h);
        if (!seen) continue;
        colours[y * w + x] = rounded(seen[0]);
        lights[y * w + x] = within(seen[1] + (chance(x, y) - 0.5) * 0.1, 0.1, 1);
      }
      sizes.set(key, { w, h, colours, lights });
    }
    return sizes.get(key);
  };
  // `out` is how much of it is out of the water, and `broken` how much of it has come loose.
  it.put = (one, x, out, { lift = 0, broken = 0 } = {}) => {
    const line = Math.round(it.line * it.down), y0 = Math.round(line - one.h * out) + lift, x0 = Math.round(x - one.w / 2);
    for (let y = 0; y < one.h; y++) for (let x1 = 0; x1 < one.w; x1++) {
      const n = y * one.w + x1;
      if (!one.colours[n]) continue;
      let i = x0 + x1, j = y0 + y, free = 0, lit = one.lights[n];
      if (broken && (x1 / one.w - 0.62) * 1.1 + (0.42 - y / one.h) > 0.06 + 0.12 * (chance(x1 / 4 | 0, y / 4 | 0) - 0.5) + 0.05 * Math.sin(x1 * 0.9 + y * 0.6)) {
        const r = chance(x1, y), k = within(broken * 1.35 - r * 0.35), was = j * it.across + i;
        // Its place stays marked.
        if (k > 0.05 && i >= 0 && i < it.across && j >= 0 && j < line) [ink[was], light[was], loose[was]] = [0x1ff6a4d, 0.3, 1];
        j = Math.round(mix(j, line + 2 + r * (it.down - line) * 0.75, k * k));
        i += Math.round(k * (r - 0.4) * 14);
        lit = 0.62;
        free = k > 0.02 ? 1 : 0;
      }
      if (i < 0 || i >= it.across || j < 0 || j >= it.down) continue;
      const at = j * it.across + i;
      [ink[at], light[at], loose[at]] = [one.colours[n], lit, free];
    }
  };

  // Each moment of its sway is made the first time that it is needed.
  function sway(size, n) {
    if (ships.size !== size) ships = { size, all: [] };
    if (ships.all[n]) return ships.all[n];
    const w = Math.ceil(2.9 * size), h = Math.ceil(1.95 * size), ox = Math.round(w * 0.48), oy = Math.round(1.52 * size);
    const depth = new Float32Array(w * h).fill(-9), colours = new Uint32Array(w * h), lights = new Float32Array(w * h);
    const t = n / phases * Math.PI * 2, roll = 0.05 * Math.sin(t + 1), pitch = 0.03 * Math.sin(t), turn = -0.42 + 0.03 * Math.sin(t + 0.5), tilt = 0.1;
    const spin = (x, y, z) => {
      const a = y * Math.cos(roll) - z * Math.sin(roll), b = y * Math.sin(roll) + z * Math.cos(roll);
      const c = x * Math.cos(pitch) - a * Math.sin(pitch), d = x * Math.sin(pitch) + a * Math.cos(pitch);
      const e = c * Math.cos(turn) + b * Math.sin(turn), f = b * Math.cos(turn) - c * Math.sin(turn);
      return [e, d * Math.cos(tilt) - f * Math.sin(tilt), f * Math.cos(tilt) + d * Math.sin(tilt)];
    };
    const [x, y, z] = [spin(1, 0, 0), spin(0, 1, 0), spin(0, 0, 1)], by = (i, k) => ship[i] * x[k] + ship[i + 1] * y[k] + ship[i + 2] * z[k];
    for (let i = 0; i < ship.length; i += 7) {
      const a = Math.round(ox + by(i, 0) * size), b = Math.round(oy - by(i, 1) * size), at = b * w + a, near = by(i, 2);
      if (a < 0 || a >= w || b < 0 || b >= h || near <= depth[at]) continue;
      depth[at] = near;
      const face = by(i + 3, 2) < 0 ? -1 : 1;
      colours[at] = shipInks[ship[i + 6]];
      lights[at] = within(0.3 + 0.78 * Math.max(0, face * (-0.38 * by(i + 3, 0) + 0.5 * by(i + 3, 1) + 0.78 * by(i + 3, 2))));
    }
    // A hole of one cell is noise.
    for (let j = 1; j < h - 1; j++) for (let i = 1; i < w - 1; i++) {
      const at = j * w + i;
      if (colours[at]) continue;
      const near = [at - 1, at + 1, at - w, at + w].filter((m) => colours[m]);
      if (near.length > 2) [colours[at], lights[at]] = [colours[near[0]], lights[near[0]]];
    }
    return ships.all[n] = { w, h, ox, oy, colours, lights };
  }
  it.shipSize = () => Math.round(it.tall ? Math.min(it.across * 0.33, it.unit * 0.8) : it.unit * 0.76);
  it.ship = (x, out, t) => {
    const size = it.shipSize(), one = sway(size, Math.floor(t * 9) % phases), line = Math.round(it.line * it.down);
    const x0 = Math.round(x) - one.ox, y0 = line - one.oy - Math.round(size * 0.17) + Math.round((1 - out) * one.oy * 1.25);
    for (let y = 0; y < one.h; y++) {
      const j = y0 + y;
      if (j < 0 || j >= it.down || j > line + (1 - out) * 200 + 2) continue;
      for (let i = 0; i < one.w; i++) {
        const n = y * one.w + i, at = j * it.across + x0 + i;
        if (!one.colours[n] || x0 + i < 0 || x0 + i >= it.across) continue;
        [ink[at], light[at], loose[at]] = [one.colours[n], one.lights[n], 0];
      }
    }
  };

  // Something that comes out, or falls, moves the water around it.
  it.splash = (x, much) => rings.push({ x, much, at: clock });
  // The opening: it is dark until the water opens from `x`.
  it.open = (x, far, calm) => { opened = { x, far, calm }; };
  it.drop = (x, y) => {
    for (const [a, b] of [[0, 0], [1, 0], [0, 1], [1, 1]]) if (y - b >= 0) { const at = (y - b) * it.across + x + a; [ink[at], light[at], loose[at]] = [0x1ffd83d, 1, 1]; }
  };

  it.begin = (t) => {
    clock = t;
    ink.fill(0);
    loose.fill(0);
    rings = rings.filter((r) => t - r.at < 5);
    for (let x = 0; x < it.across; x++) {
      let y = 1.3 * Math.sin(x * 0.052 + t * 0.9) + 0.8 * Math.sin(x * 0.021 - t * 0.55 + 1) + 0.5 * Math.sin(x * 0.13 + t * 1.5);
      for (const r of rings) {
        const age = t - r.at, away = Math.abs(x - r.x), front = age * 46;
        if (away < front + 6) y -= r.much * Math.exp(-age * 1.1) * Math.cos((away - front) * 0.17) * Math.exp(-(((away - front) / 30) ** 2));
      }
      top[x] = Math.round(it.line * it.down + y * opened.calm);
    }
  };
  it.end = (t) => {
    pixels.fill(night);
    const row = it.across * dots;
    for (let i = 0; i < it.across; i++) {
      const start = Math.max(0, top[i]), deep = Math.max(1, it.down - start), away = Math.abs(i - opened.x);
      for (let j = 0; j < Math.min(it.down, start); j++) {
        const at = j * it.across + i, c = ink[at];
        if (!c) continue;
        if (loose[at]) { square(i, j, light[at], pack(c >> 16, c >> 8, c)); continue; }
        const one = letter(c, within(light[at] * 8 | 0, 0, 7), chance(i, j) > 0.5 ? 1 : 0);
        for (let y = 0, from = 0, to = (j * dots) * row + i * dots; y < dots; y++, to += row - dots) for (let x = 0; x < dots; x++) pixels[to++] = one[from++];
      }
      const slow = Math.sin(i * 0.023 + t * 0.3) * 1.6;
      for (let j = start; j < it.down; j++) {
        const r = j - start;
        if (away + r * 0.7 + chance(i, j) * (6 + r * 0.4) > opened.far) continue;
        const x = within(i + Math.round(1.3 * Math.sin(j * 0.8 + t * 1.6) * Math.min(1, r / 5)), 0, it.across - 1), c = ink[j * it.across + x], up = 1 - r / deep;
        if (r === 0) { square(i, j, 0.9, c || chance(i >> 2, Math.floor(t * 1.2)) > 0.9 || opened.far < it.across && away > opened.far - 8 ? blues[4] : blues[3]); continue; }
        const one = 0.5 + 0.5 * Math.sin(i * 0.066 + j * 0.42 - t * 0.8 + slow), two = 0.5 + 0.5 * Math.sin(i * 0.11 - j * 0.7 + t * 0.55);
        // What is still under the water.
        if (c) {
          const k = 0.12 + 0.5 * (1 - up);
          square(i, j, within((0.42 + 0.42 * light[j * it.across + x]) * (0.55 + 0.45 * up) + 0.12 * one, 0.2, 0.86), pack(mix(c >> 16 & 255, 40, k), mix(c >> 8 & 255, 80, k), mix(c & 255, 230, k)));
          continue;
        }
        let much = r < 2 ? 0.86 : within((0.32 + 0.5 * one + 0.22 * two) * (0.35 + 0.75 * up), 0.08, 0.92);
        let colour = blues[one > 0.93 && two > 0.55 && up > 0.4 ? 3 : one > 0.75 && up > 0.3 ? 2 : one > 0.38 ? 1 : 0];
        // And what is out of it, again, upside down.
        const from = start - 1 - Math.round(r * 1.12), seen = from >= 0 && up > 0.15 && !loose[from * it.across + x] ? ink[from * it.across + x] : 0;
        if (seen && chance(i, j) * 0.7 + 0.5 * (1 - up) < 0.6 + 0.3 * Math.sin(j * 1.3 + t * 1.4)) {
          colour = pack(mix(seen >> 16 & 255, 33, 0.4), mix(seen >> 8 & 255, 72, 0.4), mix(seen & 255, 220, 0.4));
          much = 0.24 + 0.5 * up;
        }
        square(i, j, much, colour);
      }
    }
    pen.putImageData(image, 0, 0);
  };
  return it;
}
