// The drawing: the sea, and on it what each section is about. It says how things are, and the words
// say it too. It asks nothing of the server: `tell` brings it what the page already knows.
import { rests } from "/look.js";
import { inks as made, moving, points, sails, whole } from "/ship.js";

const hash = (x, y) => {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const dots = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const dither = (x, y) => (dots[(y & 7) * 8 + (x & 7)] + 0.5) / 64;
const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const smooth = (v) => { const k = clamp(v); return k * k * (3 - 2 * k); };
const mixed = (a, b, k) => a + (b - a) * k;
const noise = (x, y) => {
  const i = Math.floor(x), j = Math.floor(y), u = smooth(x - i), v = smooth(y - j);
  return mixed(mixed(hash(i, j), hash(i + 1, j), u), mixed(hash(i, j + 1), hash(i + 1, j + 1), u), v);
};
const seed = (id) => [...id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 9973, 7);

// Letters, from little ink to much. What belongs to the person is written, and the sea is squares.
const letters = [".'·", "-:~", "=+;", "oc*", "xsz", "XZ%", "#&8", "@MB"];
// What a person can choose: the ground, the sea with its land, and the paint of the ship.
export const grounds = { black: "#07080c", blue: "#0a1238", wine: "#210a1b", paper: "#f1efe6" };
export const tones = {
  odyssey: [["#1a3bc4", "#2f63ff", "#7db8ff", "#ffffff"], ["#4a150f", "#8f2a18", "#d8492c", "#ff7d4f", "#ffc94a", "#fff3c4"]],
  olympus: [["#4c22a6", "#7f45f0", "#c4a2ff", "#ffffff"], ["#4a2a08", "#8c5410", "#cf8a1c", "#f5bb3e", "#ffe08a", "#fff8dc"]],
  cyclops: [["#0b6a50", "#14a877", "#8cf0c2", "#ffffff"], ["#2b1650", "#50289a", "#7d4be0", "#a98bff", "#d9ccff", "#ffffff"]],
  ithaca: [["#8a3d10", "#e0701e", "#ffbe73", "#ffffff"], ["#0c2f3d", "#14566b", "#1f8a9c", "#53c1c4", "#b4ecdf", "#ffffff"]],
};
// What is far, over the water and deep in it.
const deeps = { odyssey: "#0e1b52", olympus: "#241052", cyclops: "#06332a", ithaca: "#3a1a08" };
export const hulls = { red: ["#ff6a4d", "#2f5cff"], blue: ["#5480ff", "#ff6a4d"], olive: ["#96ba54", "#d66034"], gold: ["#f0b848", "#962c3c"] };
// What is written on the ground, by night and on paper.
const over_night = { text: "#f3f4ef", mark: "#f4f4ee", bad: "#ff8a75", off: "#9aa3b8", high: "#ffd83d", offer: "#8fb0ff", star: "#46568c", bright: "#8fd4ff", board: "#0b0d16" };
const over_paper = { text: "#12162a", mark: "#12162a", bad: "#a82c18", off: "#555c72", high: "#8a4b00", offer: "#1a3bc4", star: "#a9b4d2", bright: "#6f86c4", board: "#ffffff" };
let far = deeps.odyssey, night = [7, 8, 12], [water, land] = tones.odyssey, inks = made, on = over_night, ground = grounds.black;
const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const ink = (c, k) => `rgb(${c.map((v, i) => Math.round(night[i] + (v - night[i]) * k))})`;

// What each thing is for, nine cells wide. One without a drawing shows its first letter.
const signs = {
  cinema: ".##......|.####....|.######..|.########|.######..|.####....|.##......",
  immich: "#########|#.....#.#|#....####|#.#...#.#|####.##.#|#######.#|#########",
  opencloud: ".###.....|#########|#.......#|#.......#|#.......#|#########",
  seerr: ".#######.|#########|#..#..###|#########|.#######.|..##.....|..#......",
  phone: ".#######.|.#.....#.|.#.....#.|.#.....#.|.#.....#.|.#..#..#.|.#######.",
  computer: ".#######.|.#.....#.|.#.....#.|.#.....#.|.#######.|#########",
  unknown: "..#####..|.##...##.|......##.|....###..|....##...|.........|....##...",
};
signs.jellyfin = signs.multimedia = signs.cinema;
signs.photos = signs.immich;
signs.files = signs.opencloud;
for (const k of Object.keys(signs)) signs[k] = signs[k].split("|");

// Eight by six cells of an invented picture.
const pictures = [
  (x, y) => (y > 3 ? (x === 3 && y === 4 ? "#ffd83d" : "#1a3bc4") : Math.hypot(x - 3.5, y - 2.6) < 1.4 ? "#ffd83d" : y < 2 ? "#ff8a5c" : "#ff6a4d"),
  (x, y) => (y >= 4 - (x > 4 ? 1 : 0) ? "#1c6b45" : y >= 3 - (x > 1 && x < 5 ? 1 : 0) ? "#3aa06a" : x === 6 && y === 1 ? "#ffffff" : "#9ed0ff"),
  (x, y) => (y < 2 && x > 1 && x < 6 ? "#3b2430" : y < 4 && x > 1 && x < 6 ? ((x === 3 || x === 5) && y === 2 ? "#2a1820" : "#f0c9a0") : y > 3 && x > 0 && x < 7 ? "#ff6a4d" : "#f1ece0"),
  (x, y) => (y > 2 - (x % 3) && x % 4 !== 3 ? ((x + y) % 3 === 0 ? "#ffd83d" : "#232a55") : "#5d3fa0"),
  (x, y) => (Math.hypot(x - 3.5, y - 2) < 1.2 ? "#ffd83d" : Math.hypot(x - 3.5, y - 2) < 2.6 ? "#ff8fb1" : x === 3 && y > 3 ? "#1c6b45" : "#dff0e4"),
  (x, y) => (y === 5 ? "#d9b98a" : (y > 2 && x > 2 && x < 6 && x - 2 <= y - 1) || (x === 5 && y === 2) ? "#c9793f" : "#8fd4ff"),
  (x, y) => (y > 3 ? "#e9edf2" : y > 4 - Math.abs(4 - x) ? "#6e84a3" : "#223058"),
];

// The first letter of a name, as the drawing of a sail.
function initial(name) {
  const side = 32, c = document.createElement("canvas"), k = c.getContext("2d", { willReadFrequently: true });
  c.width = c.height = side;
  const text = [...name][0].toLocaleUpperCase(), sized = (px) => { k.font = `600 ${px}px "Host Grotesk", sans-serif`; };
  k.textAlign = "center";
  // One with an accent is made smaller, and a wide one is narrowed, until it fits.
  sized(40);
  sized(40 * Math.min(1, 29 / k.measureText(text).actualBoundingBoxAscent));
  k.fillText(text, side / 2, 30, side);
  const { data } = k.getImageData(0, 0, side, side), at = (v) => Math.floor((v / 0.62 + 0.5) * side);
  return (x, y) => { const i = at(x), j = at(y); return i >= 0 && j >= 0 && i < side && j < side && data[(j * side + i) * 4 + 3] > 110; };
}

// How many times a place has been seen in this browser. Where it cannot be kept, it is the first.
function visit(name) {
  try {
    const n = (+localStorage.getItem(`odiseus-seen-${name}`) || 0) + 1;
    if (scenes_told.has(name) && n < 9) localStorage.setItem(`odiseus-seen-${name}`, n);
    return n;
  } catch { return 1; }
}
const scenes_told = new Set(["mine"]);

export function sea(pick = () => {}) {
  const canvas = document.createElement("canvas");
  canvas.className = "sea";
  canvas.setAttribute("aria-hidden", "true");
  const g = canvas.getContext("2d"), big = matchMedia("(min-width: 68.75em)");
  // Without a drawing the words are enough.
  if (!g) return { canvas, tell() {}, at() {}, wear() {} };
  let ship, wide = 0, high = 0, dense = 0, cell = 4, cols = 0, rows = 0, tiles = {}, depth, matter, light, shade, tall;
  let now = 0, before = 0, asked = 0, place = "home", came = 0, touch = [], over = null;
  let want = { hurt: 0, known: true, islands: [], offers: [], boats: [], copies: [], photos: false }, is = null;
  const grown = new Map();
  let look = { sail: "eye", motion: "auto", labels: "yes" };
  const resting = () => rests(look);

  const tile = (name, paint) => tiles[name] ??= (() => {
    const t = document.createElement("canvas"), k = t.getContext("2d");
    t.width = t.height = Math.round(cell * dense);
    k.scale(t.width / cell, t.width / cell);
    k.font = `700 ${cell * 1.1}px ui-monospace, Menlo, Consolas, monospace`;
    k.textAlign = "center";
    k.textBaseline = "middle";
    paint(k);
    return t;
  })();
  const snap = (v) => Math.round(v / cell) * cell;
  const put = (t, x, y) => g.drawImage(t, x, y, cell, cell);
  const square = (c, size = 9) => tile(c + size, (k) => { const w = cell * 0.9 * size / 10; k.fillStyle = c; k.fillRect((cell - w) / 2, (cell - w) / 2, w, w); });
  const point = (c) => tile(`.${c}`, (k) => { k.fillStyle = c; k.fillRect(cell * 0.32, cell * 0.32, cell * 0.36, cell * 0.36); });
  const letter = (c, l, v) => tile(`${c} ${l} ${v}`, (k) => {
    k.fillStyle = ink(c, 0.2 + 0.36 * l / 7);
    k.fillRect(0, 0, cell, cell);
    k.fillStyle = ink(c, 0.62 + 0.38 * l / 7);
    k.fillText(letters[l][v], cell / 2, cell * 0.55);
  });
  let colors = {};
  const written = (c, x, y) => {
    const v = colors[c] ??= rgb(c), i = Math.round(x / cell), j = Math.round(y / cell);
    put(letter(v, Math.round(clamp((v[0] * 0.3 + v[1] * 0.59 + v[2] * 0.11) / 255 * 1.1 + 0.36) * 7), Math.floor(hash(i, j + 77) * 3)), x, y);
  };
  const reflect = (x, half, kind, h) => {
    for (let i = Math.max(0, Math.floor((x - half) / cell)); i < Math.min(cols, (x + half) / cell); i++) { shade[i] = kind; tall[i] = h; }
  };

  function size() {
    const box = canvas.getBoundingClientRect(), d = Math.min(2, Math.ceil(devicePixelRatio || 1));
    // What is far bigger than the strip is seen as a whole, and small cells there are only work.
    const c = box.height > 420 ? clamp(Math.round(box.width / 190), 6, 10) : box.width > 700 ? 4 : place === "home" ? 4 : 3.5;
    if (box.width === wide && box.height === high && d === dense && c === cell) return;
    [wide, high, dense, cell, tiles] = [box.width, box.height, d, c, {}];
    canvas.width = Math.round(wide * d);
    canvas.height = Math.round(high * d);
    cols = Math.ceil(wide / cell) + 1;
    rows = Math.ceil(high / cell) + 1;
    [depth, matter, light, shade, tall] = [new Float32Array(cols * rows), new Int8Array(cols * rows), new Float32Array(cols * rows), new Uint8Array(cols), new Float32Array(cols)];
  }

  // A thing that appears or goes little by little.
  const slow = (name, to, speed, dt, from = to) => {
    const v = grown.get(name) ?? from, w = resting() ? to : v + clamp(to - v, -dt * speed, dt * speed);
    grown.set(name, w);
    return w;
  };

  // The ship, turned a little: each cell is what is nearest. `line` is where the water covers it.
  function vessel(cx, cy, r, { line, hurt = 0, alpha = 1, dim = 1, shift = 0, oars = true }) {
    ship ??= points(look.sail === "letter" ? initial(look.server || "Odiseus") : sails[look.sail]);
    depth.fill(-9);
    const t = now + shift, turn = (a) => [Math.cos(a), Math.sin(a)];
    const [ca, sa] = turn(-0.72 + Math.sin(t * 0.23) * 0.08), [cr, sr] = turn(Math.sin(t * 0.8) * 0.045), [cp, sp] = turn(-Math.sin(t * 0.62 + 1) * 0.04), [ct, st] = turn(0.07);
    const mark = (x, y, z, m, lit, nx, ny, nz) => {
      let a = x * cp - y * sp, b = x * sp + y * cp;
      x = a; y = b * cr - z * sr; z = b * sr + z * cr;
      a = x * ca + z * sa; z = -x * sa + z * ca; x = a;
      a = y * ct - z * st; z = y * st + z * ct; y = a;
      const k = r / (1 - z * 0.16), i = Math.floor((cx + x * k) / cell), j = Math.floor((cy - y * k) / cell), q = j * cols + i;
      if (i < 0 || j < 0 || i >= cols || j >= rows || z <= depth[q]) return;
      depth[q] = z;
      matter[q] = m;
      if (lit) { light[q] = lit; return; }
      a = nx * cp - ny * sp; b = nx * sp + ny * cp; nx = a; ny = b * cr - nz * sr; nz = b * sr + nz * cr;
      a = nx * ca + nz * sa; nz = -nx * sa + nz * ca; nx = a;
      a = ny * ct - nz * st; nz = ny * st + nz * ct; ny = a;
      if (nz < 0) { nx = -nx; ny = -ny; nz = -nz; }
      light[q] = Math.max(0.16, 0.24 + 0.86 * (nx * 0.24 + ny * 0.42 + nz * 0.84));
    };
    for (let i = 0; i < ship.length; i += 7) mark(ship[i], ship[i + 1], ship[i + 2], ship[i + 6], 0, ship[i + 3], ship[i + 4], ship[i + 5]);
    if (oars) moving(t, Math.ceil(r / cell * 1.2), mark);
    g.globalAlpha = alpha;
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
      const q = j * cols + i, x = i * cell, y = j * cell, m = matter[q];
      if (depth[q] <= -9 || (line && y > line(x) + cell)) continue;
      // What is broken comes loose from the prow and falls. A quarter of the ship at most.
      const along = (x - cx + r * 1.15) / (r * 2.3) + (hash(0, j >> 1) - 0.5) * 0.1;
      if (hurt > 0.01 && !whole.includes(m) && along > 1.04 - hurt * 0.3) {
        if (hash(i, j + 7) > 0.3) continue;
        const f = (t * (0.3 + 0.2 * hash(j, i)) + hash(i + 3, j)) % 1, end = line ? line(x) : cy;
        put(square(f > 0.9 ? water[3] : f > 0.72 ? water[2] : ink(inks[m], 1), Math.round(9 - f * 2)), x + Math.round(f * 7 * (hash(j, i + 4) - 0.2)) * cell, snap(y + (end - y) * f * f));
        continue;
      }
      const l = Math.floor(clamp(light[q] * dim * 7.6 + (dither(i, j) - 0.5) * 0.7, 0, 7));
      put(letter(inks[m], l, Math.floor(hash(i, j + (l << 4)) * 3)), x, y);
    }
    g.globalAlpha = 1;
    if (line) { reflect(cx + r * 0.05, r, 2, r * 0.35); reflect(cx + r * 0.05, r * 0.42, 1, r * 0.95); }
  }

  // An island with a shape of its own. `up`: how much of it is out of the water. `lines`: only its edge.
  const shape = (id) => {
    const n = seed(id), side = hash(n, 3) > 0.5 ? 1 : -1;
    const tops = [[0, 0.3 + hash(n, 2) * 0.1, 1], [side * (0.34 + hash(n, 4) * 0.2), 0.2 + hash(n, 5) * 0.12, 0.42 + hash(n, 6) * 0.3], [-side * (0.45 + hash(n, 7) * 0.15), 0.18, 0.22 + hash(n, 8) * 0.18]];
    return (u) => (Math.abs(u) >= 1 ? 0 : tops.reduce((h, [c, w, a]) => Math.max(h, a * Math.max(0, 1 - (Math.abs(u - c) / w / 1.7) ** 1.25)), 0.09 * (1 - u ** 4)));
  };
  function island(x, half, h, line, id, { up = 1, lines = false, alpha = 1, hurt = 0 }) {
    const at = shape(id), n = seed(id), height = (X) => at((X - x) / half) * h * (0.9 + 0.2 * noise(X / cell * 0.45 + n, 2));
    g.globalAlpha = alpha;
    for (let i = Math.max(0, Math.floor((x - half) / cell)); i <= Math.min(cols - 1, Math.ceil((x + half) / cell)); i++) {
      const X = i * cell, a = height(X), b = height(X + cell), c = height(X - cell), foot = line(X) + cell * 2;
      if (a < cell / 2) continue;
      if (up > 0.01) {
        shade[i] = 3;
        tall[i] = a * up * 0.9;
        for (let j = Math.floor((foot - a * up - cell * 1.4) / cell); j * cell < foot; j++) {
          const Y = j * cell, e = (foot - Y + a * (1 - up)) / h;
          if (hurt && (X - x) / half > 0.12 && hash(i >> 1, j >> 1) < hurt * 0.6) {
            if (hash(i, j + 7) > 0.3) continue;
            const f = (now * (0.3 + 0.2 * hash(j, i)) + hash(i + 3, j)) % 1;
            put(square(f > 0.8 ? water[2] : land[3], 8), X, snap(Y + (foot - Y) * f * f));
            continue;
          }
          const slope = clamp((c - b) / (cell * 2.6), -1, 1), v = clamp(0.9 + e * 2.7 + slope * 1.15 + (noise(i * 0.33 + n, j * 0.55) - 0.5) * 1.1 + (dither(i, j) - 0.5) * 0.75, 0, 5.4);
          written(land[Math.floor(v)], X, Y);
        }
      }
      if (lines && (i & 1) === 0) {
        const Y = snap(line(X) - a) - cell * 2, steps = Math.max(1, Math.round(Math.abs(a - c) / cell));
        for (let r = 0; r < steps; r += 2) { const y = Y + (a > c ? r : -r) * cell; if (y < line(X)) put(point(on.offer), X, y); }
      }
    }
    g.globalAlpha = 1;
    return height(x) * up;
  }
  function sign(id, name, x, y, c) {
    const grid = signs[id];
    if (!grid) {
      g.font = `600 ${cell * 7}px "Host Grotesk", sans-serif`;
      g.textAlign = "center";
      g.textBaseline = "alphabetic";
      g.fillStyle = c;
      return g.fillText([...name][0]?.toLocaleUpperCase() ?? "?", x, y);
    }
    const x0 = snap(x) - 4 * cell, y0 = snap(y - grid.length * cell + Math.sin(now * 1.3 + x * 0.01) * cell * 0.6);
    grid.forEach((l, j) => [...l].forEach((p, i) => { if (p === "#") put(square(c), x0 + i * cell, y0 + j * cell); }));
  }
  // A name under its thing, inside its room.
  function name(text, x, y, room, c = on.text) {
    g.font = `500 ${high > 420 ? 16 : 13}px "Host Grotesk", system-ui, sans-serif`;
    g.textAlign = "center";
    g.textBaseline = "top";
    let s = text;
    while (s.length > 2 && g.measureText(s).width > room) s = `${s.replace(/…$/, "").slice(0, -1).trimEnd()}…`;
    const w = g.measureText(s).width;
    g.globalAlpha = 0.94;
    g.fillStyle = ground;
    g.fillRect(x - w / 2 - 7, y - 4, w + 14, high > 420 ? 26 : 21);
    g.globalAlpha = 1;
    g.fillStyle = c;
    g.fillText(s, x, y);
  }

  // A boat with the drawing of its device on the sail. One that waits for a yes is made of the sea.
  function boat(x, line, n, d, up) {
    const lean = Math.sin(now * 1.1 + x) * 0.07, foot = line(x) - cell * 2.6 + (1 - up) * cell * 26, red = d.waiting, grid = signs[red ? "unknown" : d.kind];
    const dim = d.blocked ? 0.4 : d.online || red ? 1 : 0.62;
    g.globalAlpha = dim;
    const c = (i, j, color, mark) => {
      const X = snap(x + i * cell), Y = snap(foot) + Math.round(j + i * lean) * cell;
      if (Y > line(X) + cell) return;
      if (red || mark) put(square(color), X, Y); else written(color, X, Y);
    };
    for (let j = 0; j < 5; j++) {
      const a = n - Math.floor(j * j * 0.42 + j * 0.5);
      for (let i = -a; i <= a; i++) c(i, j, j === 0 ? "#ff6a4d" : j === 1 && i % 3 === 0 ? "#ffd83d" : j > 2 ? "#767b89" : "#c9cbd0");
    }
    for (let q = 1; q < 5; q++) { c(-n - Math.floor(q / 3), -q, "#ff6a4d"); c(n + Math.floor(q / 2), -q, "#ff6a4d"); }
    for (let j = -19; j < 0; j++) c(0, j, "#9a9ca3");
    const half = n < 7 ? 5 : 7;
    for (let j = -18; j <= -4; j++) for (let i = -half; i <= half + (n < 7 ? 0 : Math.round(Math.sin((j + 18) / 14 * Math.PI) * 1.4)); i++) {
      const on = grid[j + 14]?.[i + 4] === "#";
      c(i, j, j === -18 ? "#ffd83d" : on ? (red ? "#ffffff" : "#1a3bc4") : j === -4 ? (red ? "#b83a22" : "#b9bbb8") : red ? "#ff6a4d" : "#e6e6de", on);
    }
    g.globalAlpha = 1;
    reflect(x, n * cell, 2, cell * 5);
    reflect(x, Math.min(8, n) * cell, 1, cell * 11);
  }

  function mountain(x0, width, high, line) {
    const n = Math.max(1, Math.floor(width / cell / 9)), most = Math.floor(high / cell / 7);
    for (let c = 0; c < n; c++) {
      const u = (c + 0.5) / n * 2 - 1, tallest = Math.max(1, Math.round(most * Math.max(0, 1 - Math.abs(u + 0.06)) ** 0.62 * (0.86 + 0.22 * hash(c, 5))));
      const X = snap(x0) + c * 9 * cell, foot = Math.floor((line(X + 4 * cell) + cell * 3) / cell), fall = resting() ? 1 : clamp(came * 2.4 - hash(c, 1) * 0.6);
      reflect(X + 4 * cell, 4 * cell, 4, tallest * 3.5 * cell);
      for (let r = 0; r < tallest; r++) {
        const Y = (foot - (r + 1) * 7 + 1) * cell - (1 - smooth(fall)) * (r + 1) * cell * 5, draw = pictures[Math.floor(hash(c + 3, r) * pictures.length)];
        g.globalAlpha = fall;
        for (let q = 0; q < 6; q++) for (let p = 0; p < 8; p++) if (Y + q * cell < line(X) + cell * 3) put(scenes[place] ? wet(draw(p, q)) : square(draw(p, q), 9), X + p * cell, snap(Y) + q * cell);
      }
    }
    g.globalAlpha = 1;
  }

  // A round gate of tiles. It opens when somebody is in.
  function gate(cx, cy, r) {
    const l = Math.ceil(r / cell), tesserae = ["#ff6a4d", "#ffd83d", "#e6e6de", "#2f63ff", "#7db8ff"], open = clamp(0.12 + came * 0.25, 0.12, 0.42);
    for (let j = -l; j <= l; j++) for (let i = -l; i <= l; i++) {
      const u = Math.hypot(i, j) / l, a = (Math.atan2(j, i) / 2 / Math.PI + 1 + now * 0.004) % 1;
      if (u > 1) continue;
      const X = snap(cx) + i * cell, Y = snap(cy) + j * cell, q = Math.floor(a * 40), f = a * 40 - q;
      if (u > 0.84) put(square(q % 3 === 0 && f > 0.25 && f < 0.75 ? "#33508f" : i + j < 0 ? "#8fa6cf" : "#5b74a8"), X, Y);
      else if (u > 0.68) put(square(f < 0.13 ? "#0b1228" : tesserae[q % 5]), X, Y);
      else if (u > open) put(square(((Math.atan2(j, i) + u * 1.8) * 8 / 2 / Math.PI % 1 + 1) % 1 < 0.12 ? "#1b2745" : "#3f5688"), X, Y);
      else put(square(hash(i, j) > 0.9 ? "#ffffff" : u < open * 0.6 ? "#a9d4ff" : "#4f8bff"), X, Y);
    }
  }

  // The places where the whole window is the drawing, and what is written goes over it: how high the
  // water is, how deep, and which one it is from left to right.
  const scenes = { mine: { level: 0.76, deep: 0.3, turn: 4 } };
  const swell = { x: -999, y: -999 };
  // Where something is written, and nothing is drawn.
  let rooms = [];
  const free = (x, y, more) => rooms.every((r) => x + cell < r[0] - more || x > r[2] + more || y + cell < r[1] - more || y > r[3] + more);
  // A square with less air than the others, some with a letter hardly seen on it.
  const wet = (c, l = "") => tile(`wet ${c}${l}`, (k) => {
    k.fillStyle = c;
    k.fillRect(0.45, 0.45, cell - 0.9, cell - 0.9);
    if (!l) return;
    k.fillStyle = "rgb(7 8 12 / .42)";
    k.fillText(l, cell / 2, cell * 0.54);
  });
  function scene() {
    const { level, deep: part, turn } = scenes[place], cam = turn * wide * 1.12, box = canvas.getBoundingClientRect();
    rooms = [...document.querySelectorAll(".scene:not([hidden]) > *")].filter((e) => e !== canvas && e.offsetWidth).map((e) => {
      const q = document.createRange();
      q.selectNodeContents(e);
      const b = q.getBoundingClientRect();
      return [b.left - box.left, b.top - box.top, b.right - box.left, b.bottom - box.top];
    });
    // In a low window the water goes down, so that it does not cover what is written.
    const base = Math.min(high * 0.88, Math.max(high * level, ...rooms.map((r) => r[3] + cell * 4))), rises = high * 0.0135, deep = high * part;
    const line = (x) => {
      const q = (x + cam * 0.85) / wide, d = (x - swell.x) / 80;
      const y = Math.sin(q * 9 - now * 0.8) * rises + Math.sin(q * 21 + now * 0.65) * rises * 0.36 + Math.sin(q * 4 + now * 0.32) * rises * 0.8;
      return base + (d * d < 9 && !resting() ? y - Math.exp(-d * d) * Math.max(0, 1 - Math.abs(swell.y - base) / 180) * 18 : y);
    };
    g.setTransform(dense, 0, 0, dense, 0, 0);
    g.clearRect(0, 0, wide, high);
    shade.fill(0);
    touch = [];
    for (let i = 0; i < 54; i++) {
      const x = ((hash(i, 1) * wide * 1.3 - cam * 0.05) % (wide * 1.3) + wide * 1.3) % (wide * 1.3), y = hash(i, 2) * base * 0.9;
      if (y < base - 60 && free(x, y, 24)) put(point(hash(i, 4) > 0.8 && Math.sin(now * 1.5 + i) > -0.6 ? on.bright : on.star), snap(x), snap(y));
    }
    // The last light over the water.
    for (let i = 0; i < cols; i++) {
      const x = i * cell, y0 = line(x), w = i + Math.floor(cam * 0.12 / cell), up = high * 0.2;
      for (let j = Math.max(0, Math.floor((y0 - up) / cell)); j * cell < y0; j++) {
        const q = 1 - (y0 - j * cell) / up;
        if (dither(w, j) < q * q * 0.36 && free(x, j * cell, cell * 2)) put(wet(far), x, j * cell);
      }
    }
    if (place === "mine" && want.photos) {
      mountain(wide * 0.5, wide * 0.47, base - 90, line);
      touch.push([wide * 0.5, base - high * 0.45, wide * 0.97, base + 20, "photos"]);
    }
    const shown = [far, ...water], beat = Math.floor(now * 7);
    for (let i = 0; i < cols; i++) {
      const x = i * cell, y0 = line(x + cell / 2), w = i + Math.floor(cam * 0.85 / cell), X = x + cam * 0.85;
      for (let j = Math.max(0, Math.floor(y0 / cell)); j < rows && j * cell < y0 + deep * 1.25; j++) {
        const y = j * cell, d = (y - y0) / deep, n = dither(w, j);
        if (d < 0) continue;
        const flow = Math.sin(X * 0.019 - now * 1.5 + Math.sin(y * 0.03 + now * 0.4) * 1.5) * 0.5 + Math.sin(X * 0.008 + y * 0.045 - now * 0.7) * 0.5;
        if (n > 1.14 - d * 0.98 + flow * 0.1 || !free(x, y, cell * 2.4)) continue;
        const crest = y - y0 < cell, run = Math.max(0, Math.sin(X * 0.0062 * (1440 / wide) - now + d * 1.2)) ** 16;
        const v = 0.72 - d * 0.78 + flow * 0.4 + run * 0.9 + (n - 0.5) * 0.42 + (crest ? 0.62 : 0);
        // What stands above, trembling on the water.
        const q = (y - y0) / Math.max(1, tall[i]);
        if (shade[i] && !crest && q < 1 && Math.sin(y * 0.16 - now * 2.6 + Math.sin(x * 0.05 + now) * 1.4) > q * 1.7 - 0.55 && hash(i, j + (beat >> 2)) > 0.22 + q * 0.4) { put(wet("#7f8fd0"), x, y); continue; }
        put(wet(shown[v < 0.12 ? 0 : v < 0.58 ? 1 : v < 1.05 ? 2 : v < 1.5 ? 3 : 4], hash(w, j) > 0.93 ? letters[1 + (j & 3)][((w % 3) + 3) % 3] : ""), x, y);
      }
    }
    if (place === "mine" && want.photos && came > 1) told(want.guide, wide * 0.46, base - high * 0.07, wide * 0.515);
  }
  // What a thing in the drawing means, written beside it. After some visits it is not needed.
  let visits = 0;
  function told(text, x, y, to) {
    if (!text || visits > 6 || look.labels !== "yes") return;
    g.font = '500 16px "Host Grotesk", system-ui, sans-serif';
    g.textAlign = "left";
    g.textBaseline = "middle";
    const lines = [""];
    for (const w of text.split(" ")) {
      const more = `${lines.at(-1)} ${w}`.trim();
      if (g.measureText(more).width > 240 && lines.at(-1)) lines.push(w); else lines[lines.length - 1] = more;
    }
    const w = Math.max(...lines.map((l) => g.measureText(l).width)) + 24, h = lines.length * 21 + 16, X = Math.max(10, x - w), Y = y - h / 2;
    if (rooms.some((r) => r[0] < X + w + 10 && r[2] > X - 10 && r[1] < Y + h + 8 && r[3] > Y - 8)) return;
    for (let a = X + w + cell; a < to; a += cell * 1.7) put(point(on.high), snap(a), snap(y));
    g.fillStyle = on.board;
    g.fillRect(X, Y, w, h);
    g.strokeStyle = on.high;
    g.lineWidth = 1.5;
    g.strokeRect(X + 0.75, Y + 0.75, w - 1.5, h - 1.5);
    g.fillStyle = on.text;
    lines.forEach((l, i) => g.fillText(l, X + 12, Y + 8 + 21 * (i + 0.5)));
  }

  function draw(dt) {
    if (big.matches && high > 420 && scenes[place]) return scene();
    const full = high > 420, strip = !full && wide > 700, narrow = !full && !strip;
    const from = narrow ? 0 : full ? wide * 0.46 : wide * 0.5, room = wide - from, mid = from + room * (full ? 0.52 : 0.54);
    const under = place === "backups", base = high * (under ? (full ? 0.4 : 0.42) : place === "home" || narrow ? (full ? 0.66 : 0.84) : full ? 0.7 : 0.8);
    const wave = full ? high * 0.008 : 3;
    const line = (x) => base + Math.sin(x * 0.02 * 4 / cell - now * 0.8) * wave + Math.sin(x * 0.047 * 4 / cell + now * 0.6) * wave / 2;
    g.setTransform(dense, 0, 0, dense, 0, 0);
    g.clearRect(0, 0, wide, high);
    shade.fill(0);
    touch = [];
    for (let i = 0; i < (full ? 70 : 40); i++) {
      const x = from + hash(i, 1) * room, y = hash(i, 2) * base * 0.92;
      put(point(hash(i, 4) > 0.8 && Math.sin(now * 1.5 + i) > -0.6 ? on.bright : on.star), snap(x), snap(y));
    }

    const rise = smooth(came * 1.6), names = [];
    if (place === "door") gate(narrow ? wide / 2 : mid, high * 0.46, Math.min(high * 0.4, room * 0.36));
    else if (place === "services" || place === "add") {
      const all = (place === "services" ? want.islands : want.offers).slice(0, narrow ? 5 : 8), each = room / Math.max(all.length, full ? 2 : 3);
      const start = from + (room - each * all.length) / 2;
      all.forEach((s, i) => {
        const x = start + each * (i + 0.5), half = each * (full ? 0.56 : 0.5), h = Math.min(base - cell * 13, each * 0.9, high * (full ? 0.4 : 0.55)) * (0.72 + 0.28 * hash(seed(s.id), 9));
        const up = place === "services" ? rise : slow(`offer ${s.id}`, s.step ?? 0, 0.3, dt, 0), dark = slow(`dark ${s.id}`, s.off ? 0.42 : 1, 1.2, dt);
        const top = island(x, half, h, line, s.id, { up, lines: place === "add" && up < 0.97, alpha: want.known || place === "add" ? dark : 0.45, hurt: s.wrong ? 1 : 0 });
        if (rise > 0.6) sign(s.id, s.name, x, line(x) - (place === "add" && up < 0.6 ? h * 0.35 : top) - cell * 4, over === s.id ? on.high : s.wrong ? on.bad : s.off ? on.off : place === "add" ? on.offer : on.mark);
        names.push([s.name, x, line(x) + cell * 3, each - 18, s.wrong ? on.bad : on.text]);
        touch.push([x - half * 0.8, base - h - cell * 12, x + half * 0.8, base + cell * 8, s.id]);
      });
      if (!all.length) vessel(mid, base - 10, Math.min(high * 0.3, room * 0.36), { line, hurt: is.hurt, alpha: is.known });
    } else if ((place === "files" || place === "mine") && want.photos) {
      mountain(from + room * 0.06, room * 0.9, (base - cell * 3) * (full ? 0.8 : 0.96), line);
      touch.push([from, 0, wide, base, "photos"]);
    } else if (place === "devices" && want.boats.length) {
      const n = narrow ? 5 : cell < 6 ? 7 : 8, fit = Math.max(1, Math.min(narrow ? 5 : 6, Math.floor(room / cell / (n * 2 + 5)))), all = want.boats.slice(0, fit), each = room / all.length;
      all.forEach((d, i) => {
        const x = from + each * (i + 0.5) + (d.waiting ? Math.sin(now * 0.7) * cell * 2 : 0);
        boat(x, line, n, d, slow(`boat ${d.id}`, 1, 0.9, dt, 0));
        names.push([d.name, x, line(x) + cell * 4, each - 18, d.waiting ? on.bad : d.blocked ? on.off : on.text]);
        touch.push([x - n * cell, base - cell * 24, x + n * cell, base + cell * 9, d.id]);
      });
    } else {
      const r = Math.min(high * (under ? (full ? 0.2 : 0.24) : full ? 0.34 : narrow ? 0.56 : 0.5), room * 0.38, (base - 8) / 1.5);
      vessel(mid, base - r * 0.08, r, { line, hurt: is.hurt, alpha: is.known });
      // Below, how it was: a copy for each thing that is kept.
      if (under) want.copies.forEach((c, i) => {
        const y = base + r * (1.75 + i * 1.95);
        if (y - r > high) return;
        vessel(mid, y, r * 0.94, { alpha: rise * (i ? 0.45 : 0.75), dim: 0.62, shift: 2 + i * 2, oars: false });
        names.push([c, mid, y + r * 0.36, room * 0.8, on.high]);
      });
    }

    for (let i = Math.floor(from / cell); i < cols; i++) {
      const x = i * cell, y0 = line(x), edge = narrow ? 1 : smooth((x - from) / (wide * 0.16)), deep = high - base;
      for (let j = Math.floor(y0 / cell); j < rows; j++) {
        const y = j * cell, d = (y - y0) / deep, n = Math.round(edge * 10);
        if (y - y0 < cell) { if (n > 1) put(square(water[shade[i] ? 3 : 2], n), x, y); continue; }
        // The copies are seen through the water.
        if (under && y > base + cell * 3 && hash(i, j) > 0.14 + 0.86 * smooth((Math.abs(x - mid) / room - 0.24) / 0.22)) continue;
        const q = (y - y0) / Math.max(cell * 4, tall[i]);
        if (shade[i] && q < 1 && Math.sin(y * 0.3 * 4 / cell - now * 2.6) > 0.2 + q * 0.4 && hash(i, j) > 0.3) { put(square(["", "#8ea6e6", "#7a89b8", land[2], "#7f8fd0"][shade[i]], 9), x, y); continue; }
        const swell = 0.5 + 0.5 * Math.sin((y - y0) / cell * 1.15 + Math.sin(x * 0.02 + now * 0.5) * 1.6), s = Math.round(clamp((1.1 - d * (full ? 1.05 : 0.7)) * (0.45 + 0.55 * swell) * edge) * 10);
        if (s > 0) put(square(water[swell > 0.93 && d < 0.35 ? 1 : 0], s), x, y);
      }
    }
    if (rise > 0.6 && look.labels === "yes") for (const n of names) name(...n);
  }

  // Thirty times a second is enough, and leaves the phone cool. Where drawing is slow, fewer.
  let cost = 0;
  function frame(ms) {
    asked = 0;
    if (!canvas.isConnected) return;
    const seen = canvas.offsetWidth && !document.hidden, still = resting();
    if (seen && (ms - before > Math.max(30, Math.min(cost * 2.5, 120)) || still)) {
      const dt = Math.min(0.2, (ms - before) / 1000), began = performance.now();
      before = ms;
      // Not known: it does not move.
      if (want.known && !still) now += look.motion === "calm" ? dt / 2 : dt;
      came = still ? 9 : came + dt;
      if (!is || still) is = { known: want.known ? 1 : 0.45, hurt: want.hurt };
      is.known += clamp((want.known ? 1 : 0.45) - is.known, -dt, dt);
      is.hurt += clamp(want.hurt - is.hurt, -dt * 0.45, dt * 0.9);
      // A drawing that fails leaves the page as it is.
      try { size(); if (wide && high) draw(dt); } catch (e) { console.warn(e); return canvas.remove(); }
      cost += (performance.now() - began - cost) / 8;
    }
    // A still one is drawn again only when something changes.
    if (seen && !still) again();
  }
  const again = () => { asked ||= requestAnimationFrame(frame); };
  for (const what of ["visibilitychange", "resize"]) addEventListener(what, again);
  big.addEventListener("change", again);
  new ResizeObserver(again).observe(canvas);
  document.fonts?.ready.then(() => { tiles = {}; if (look.sail === "letter") ship = null; again(); });
  const what = (e) => { const b = canvas.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top; return touch.find((z) => x > z[0] && y > z[1] && x < z[2] && y < z[3])?.[4] ?? null; };
  canvas.addEventListener("pointermove", (e) => { swell.x = e.clientX; swell.y = e.clientY; over = what(e); canvas.classList.toggle("on", over != null); });
  canvas.addEventListener("click", (e) => { const id = what(e); if (id != null) pick(place, id); });
  return {
    canvas,
    // The strip of Classic is always black.
    wear(now) {
      const paper = now.style === "modern" && now.ground === "paper";
      if (now.sail !== look.sail || now.server !== look.server) ship = null;
      look = now;
      ground = grounds[now.style === "modern" ? now.ground : "black"];
      on = paper ? over_paper : over_night;
      // A thing on paper keeps its own shadow, or it would not be seen.
      night = rgb(paper ? "#12162a" : ground);
      [water, land] = tones[now.tone];
      far = deeps[now.tone];
      if (paper) { const l = rgb(ground), w = rgb(water[1]); far = `rgb(${l.map((v, i) => Math.round(mixed(v, w[i], 0.34)))})`; water = [...water.slice(0, 3), water[1]]; }
      inks = made.map((c, i) => (i === 1 ? rgb(hulls[now.hull][0]) : i === 3 ? rgb(hulls[now.hull][1]) : c));
      tiles = {};
      colors = {};
      again();
    },
    tell(now) { want = { ...want, ...now }; again(); },
    at(name) { if (name !== place) { place = name; came = 0; visits = visit(name); over = null; if (is) is.hurt = want.hurt; canvas.classList.remove("on"); } again(); },
  };
}
