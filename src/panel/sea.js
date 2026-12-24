// The strip of Home: the ship on the sea. It says how the server is, and the words say it too.
import { inks, moving, points, whole } from "/ship.js";

const hash = (x, y) => {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const dots = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const dither = (x, y) => (dots[(y & 7) * 8 + (x & 7)] + 0.5) / 64;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
// Letters, from little ink to much. What belongs to the person is written, and the sea is squares.
const letters = [".'·", "-:~", "=+;", "oc*", "xsz", "XZ%", "#&8", "@MB"];
const ground = [7, 8, 12], water = ["#1a3bc4", "#2f63ff", "#7db8ff", "#ffffff"], cell = 4;
const mix = (ink, k) => `rgb(${ink.map((v, i) => Math.round(ground[i] + (v - ground[i]) * k))})`;

export function sea() {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const g = canvas.getContext("2d"), calm = matchMedia("(prefers-reduced-motion: reduce)");
  // Without a drawing the words are enough.
  if (!g) return { canvas, tell() {} };
  let ship, wide = 0, high = 0, dense = 0, tiles = {}, depth, ink, light, now = 0, before = 0, asked = 0;
  let want = { hurt: 0, known: 1 }, is = null;

  const tile = (name, paint) => tiles[name] ??= (() => {
    const t = document.createElement("canvas"), k = t.getContext("2d");
    t.width = t.height = cell * dense;
    k.scale(dense, dense);
    k.font = `700 ${cell * 1.1}px ui-monospace, monospace`;
    k.textAlign = "center";
    k.textBaseline = "middle";
    paint(k);
    return t;
  })();
  const put = (t, x, y) => g.drawImage(t, x, y, cell, cell);
  const square = (color, size) => tile(color + size, (k) => { const w = (cell - 0.9) * size / 10; k.fillStyle = color; k.fillRect((cell - w) / 2, (cell - w) / 2, w, w); });
  const letter = (m, l, v) => tile(`${m} ${l} ${v}`, (k) => {
    k.fillStyle = mix(inks[m], 0.2 + 0.36 * l / 7);
    k.fillRect(0, 0, cell, cell);
    k.fillStyle = mix(inks[m], 0.62 + 0.38 * l / 7);
    k.fillText(letters[l][v], cell / 2, cell * 0.55);
  });

  function size() {
    const box = canvas.getBoundingClientRect(), d = Math.min(2, Math.ceil(devicePixelRatio || 1));
    if (box.width === wide && box.height === high && d === dense) return;
    [wide, high, dense, tiles] = [box.width, box.height, d, {}];
    canvas.width = wide * d;
    canvas.height = high * d;
    const n = (Math.ceil(wide / cell) + 1) * (Math.ceil(high / cell) + 1);
    [depth, ink, light] = [new Float32Array(n), new Int8Array(n), new Float32Array(n)];
  }

  function draw() {
    const phone = innerWidth <= 900, cols = Math.ceil(wide / cell) + 1, rows = Math.ceil(high / cell) + 1;
    const base = high * (phone ? 0.84 : 0.82), from = phone ? 0 : wide * 0.5;
    const cx = wide * (phone ? 0.5 : 0.77), r = Math.min(high * (phone ? 0.56 : 0.5), wide * (phone ? 0.3 : 0.19)), cy = base - r * 0.08;
    const line = (x) => base + Math.sin(x * 0.02 - now * 0.8) * 3 + Math.sin(x * 0.047 + now * 0.6) * 1.5;
    g.setTransform(dense, 0, 0, dense, 0, 0);
    g.clearRect(0, 0, wide, high);
    for (let i = 0; i < 40; i++) {
      const x = from + hash(i, 1) * (wide - from), y = hash(i, 2) * base * 0.92;
      g.fillStyle = hash(i, 4) > 0.8 && Math.sin(now * 1.5 + i) > -0.6 ? "#8fd4ff" : "#46568c";
      g.fillRect(Math.round(x / cell) * cell + 1.3, Math.round(y / cell) * cell + 1.3, 1.5, 1.5);
    }

    // The ship, turned a little, each cell with the nearest point.
    depth.fill(-9);
    const turn = (a) => [Math.cos(a), Math.sin(a)];
    const [ca, sa] = turn(-0.72 + Math.sin(now * 0.23) * 0.08), [cr, sr] = turn(Math.sin(now * 0.8) * 0.045), [cp, sp] = turn(-Math.sin(now * 0.62 + 1) * 0.04), [ct, st] = turn(0.07);
    const place = (x, y, z) => {
      let a = x * cp - y * sp, b = x * sp + y * cp;
      x = a; a = b * cr - z * sr; z = b * sr + z * cr; y = a;
      a = x * ca + z * sa; z = -x * sa + z * ca; x = a;
      return [x, y * ct - z * st, y * st + z * ct];
    };
    const mark = (x, y, z, m, lit) => {
      const p = place(x, y, z), k = r / (1 - p[2] * 0.16), i = Math.floor((cx + p[0] * k) / cell), j = Math.floor((cy - p[1] * k) / cell), q = j * cols + i;
      if (i < 0 || j < 0 || i >= cols || j >= rows || p[2] <= depth[q]) return;
      depth[q] = p[2];
      ink[q] = m;
      light[q] = typeof lit === "number" ? lit : (() => { let [a, b, c] = place(...lit); if (c < 0) [a, b, c] = [-a, -b, -c]; return Math.max(0.16, 0.24 + 0.86 * (a * 0.24 + b * 0.42 + c * 0.84)); })();
    };
    for (let i = 0; i < ship.length; i += 7) mark(ship[i], ship[i + 1], ship[i + 2], ship[i + 6], [ship[i + 3], ship[i + 4], ship[i + 5]]);
    moving(now, Math.ceil(r / cell * 1.2), mark);

    const shade = new Uint8Array(cols);
    for (let i = Math.max(0, Math.floor((cx - r) / cell)); i < Math.min(cols, (cx + r) / cell); i++) shade[i] = Math.abs(i * cell - cx - r * 0.05) / r < 0.42 ? 1 : 2;
    for (let i = Math.floor(from / cell); i < cols; i++) {
      const x = i * cell, y0 = line(x), k = clamp((x - from) / (wide * 0.16), 0, 1), edge = phone ? 1 : k * k * (3 - 2 * k);
      for (let j = Math.floor(y0 / cell); j < rows; j++) {
        const y = j * cell, d = (y - y0) / (high - base), n = Math.round(edge * 10);
        if (y - y0 < cell) { if (n > 1) put(square(water[shade[i] ? 3 : 2], n), x, y); continue; }
        if (shade[i] && Math.sin(y * 0.3 - now * 2.6) > 0.2 && hash(i, j) > 0.4) { put(square(shade[i] === 1 ? "#8ea6e6" : "#7a89b8", 10), x, y); continue; }
        const wave = 0.5 + 0.5 * Math.sin((y - y0) / cell * 1.15 + Math.sin(x * 0.02 + now * 0.5) * 1.6), s = Math.round(clamp((1.1 - d * 0.7) * (0.45 + 0.55 * wave) * edge, 0, 1) * 10);
        if (s > 0) put(square(water[wave > 0.93 && d < 0.35 ? 1 : 0], s), x, y);
      }
    }

    g.globalAlpha = is.known;
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
      const q = j * cols + i, x = i * cell, y = j * cell, m = ink[q];
      if (depth[q] <= -9 || y > line(x) + cell) continue;
      // What is broken comes loose from the prow and falls to the water. A quarter of the ship at most.
      const along = (x - cx + r * 1.15) / (r * 2.3) + (hash(0, j >> 1) - 0.5) * 0.1;
      if (is.hurt > 0.01 && !whole.includes(m) && along > 1.04 - is.hurt * 0.3) {
        if (hash(i, j + 7) > 0.3) continue;
        const f = (now * (0.3 + 0.2 * hash(j, i)) + hash(i + 3, j)) % 1, fall = Math.round((y + (line(x) - y) * f * f) / cell) * cell;
        put(square(f > 0.9 ? water[3] : f > 0.72 ? water[2] : mix(inks[m], 1), Math.round(9 - f * 2)), x + Math.round(f * 7 * (hash(j, i + 4) - 0.2)) * cell, fall);
        continue;
      }
      const l = clamp(Math.floor(light[q] * 7.6 + (dither(i, j) - 0.5) * 0.7), 0, 7);
      put(letter(m, l, Math.floor(hash(i, j + (l << 4)) * 3)), x, y);
    }
    g.globalAlpha = 1;
  }

  // Thirty times a second is enough for a strip, and leaves the phone cool.
  function frame(ms) {
    asked = 0;
    if (!canvas.isConnected) return;
    const seen = canvas.offsetParent && !document.hidden, still = calm.matches || !want.known;
    if (seen && (ms - before > 30 || still)) {
      const dt = Math.min(0.05, (ms - before) / 1000);
      before = ms;
      if (!still) now += dt;
      ship ??= points();
      if (!is || still) is = { known: want.known ? 1 : 0.45, hurt: want.hurt };
      is.known += clamp((want.known ? 1 : 0.45) - is.known, -dt, dt);
      is.hurt += clamp(want.hurt - is.hurt, -dt * 0.45, dt * 0.9);
      size();
      if (wide && high) draw();
    }
    // A still one is drawn again only when something changes.
    if (seen && !still) again();
  }
  const again = () => { asked ||= requestAnimationFrame(frame); };
  for (const what of ["visibilitychange", "hashchange", "resize"]) addEventListener(what, again);
  calm.addEventListener("change", again);
  new ResizeObserver(again).observe(canvas);
  return { canvas, tell(hurt, known) { want = { hurt, known }; again(); } };
}
