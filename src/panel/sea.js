// The drawing: the sea, and on it what each section is about. It says how things are, and the words
// say it too. It asks nothing of the server: `tell` brings it what the page already knows.
// Two matters on one grid: what belongs to the person is written, with letters, and the sea is
// counted, with squares that grow with the light. They only touch in the white foam.
import { cells } from "/kinds.js";
import { rests } from "/look.js";
import { inks as made, moving, points, sails, whole } from "/ship.js";
import { colours } from "/vpn.js";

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

// Letters, from little ink to much.
const letters = [".'·", "-:~", "=+;", "oc*", "xsz", "XZ%", "#&8", "@MB"];
// What a person can choose: the ground, the sea with its land, and the paint of the ship.
export const grounds = { black: "#07080c", blue: "#0a1238", wine: "#210a1b", paper: "#f1efe6" };
// The sea goes from the deep to the foam.
const seas = {
  odyssey: [["#0e1b52", "#1a3bc4", "#2f63ff", "#7db8ff", "#ffffff"], ["#4a150f", "#8f2a18", "#d8492c", "#ff7d4f", "#ffc94a", "#fff3c4"], "#ffd83d"],
  olympus: [["#241052", "#4c22a6", "#7f45f0", "#c4a2ff", "#ffffff"], ["#4a2a08", "#8c5410", "#cf8a1c", "#f5bb3e", "#ffe08a", "#fff8dc"], "#ffc94a"],
  cyclops: [["#06332a", "#0b6a50", "#14a877", "#8cf0c2", "#ffffff"], ["#2b1650", "#50289a", "#7d4be0", "#a98bff", "#d9ccff", "#ffffff"], "#c8ff5a"],
  ithaca: [["#3a1a08", "#8a3d10", "#e0701e", "#ffbe73", "#ffffff"], ["#0c2f3d", "#14566b", "#1f8a9c", "#53c1c4", "#b4ecdf", "#ffffff"], "#ffe08a"],
};
export const tones = Object.fromEntries(Object.entries(seas).map(([name, [sea, land]]) => [name, [sea.slice(1), land]]));
export const hulls = { red: ["#ff6a4d", "#2f5cff"], blue: ["#5480ff", "#ff6a4d"], olive: ["#96ba54", "#d66034"], gold: ["#f0b848", "#962c3c"] };
const rgb = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const between = (a, b, k) => `rgb(${a.map((v, i) => Math.round(mixed(v, b[i], k)))})`;
const shine = (v) => (v[0] * 0.3 + v[1] * 0.59 + v[2] * 0.11) / 255;
// Letters cover half of their cell, so dark inks are lifted.
const vivid = (c) => { const v = rgb(c), m = Math.max(...v), k = m < 235 ? Math.min(1.5, 235 / m) : 1; return `rgb(${v.map((x) => Math.round(x * k))})`; };
const sun = "#ffd83d", red = "#ff6a4d", white = "#ffffff", spray = "#8fd4ff", night = [22, 28, 58];

// What each thing is for, nine cells wide. One without a drawing shows its first letter.
const signs = {
  cinema: ".##......|.####....|.######..|.########|.######..|.####....|.##......",
  immich: "#########|#.....#.#|#....####|#.#...#.#|####.##.#|#######.#|#########",
  opencloud: ".###.....|#########|#.......#|#.......#|#.......#|#########",
  seerr: ".#######.|#########|#..#..###|#########|.#######.|..##.....|..#......",
  radarr: "#########|#.#...#.#|###...###|#.#####.#|###...###|#.#...#.#|#########",
  sonarr: "..#...#..|...#.#...|#########|#.....#.#|#.....###|#.....#.#|#########",
  prowlarr: "..####...|.#....#..|.#....#..|.#....#..|..####...|.....##..|......##.|.......#.",
  qbittorrent: "...###...|...###...|.#######.|..#####..|...###...|....#....|#########",
  bazarr: "#########|#.......#|#.......#|#.##.##.#|#.####..#|#########",
  own: "#########|#.......#|#..###..#|#..#.#..#|#..###..#|#.......#|#########",
  music: "...######|...#....#|...#....#|...#....#|.###..###|####.####|.##...##.",
  audiobooks: "..#####..|.#.....#.|#.......#|##.###.##|##.###.##|##.###.##|...###...",
  recipes: "...###...|#########|.#######.|##.....##|##.....##|.#.....#.|.#######.",
  video: ".##..##..|####.###.|.##..##..|######..#|######.##|######.##|######..#",
  none: ".",
};
// The language that is being chosen for the films.
Object.assign(signs, {
  subs: "#########|#.......#|#.......#|#.......#|#.#####.#|#.......#|#########",
  es: "####.####|#....#...|###..####|#.......#|####.####",
  it: "###.#####|.#....#..|.#....#..|.#....#..|###...#..",
  fr: "####.###.|#....#..#|###..###.|#....#.#.|#....#..#",
  en: "####.#..#|#....##.#|###..#.##|#....#..#|####.#..#",
  de: "###..####|#..#.#...|#..#.###.|#..#.#...|###..####",
  vo: "#..#.####|#..#.#..#|#..#.#..#|#..#.#..#|.##..####",
});
signs.jellyfin = signs.multimedia = signs.cinema;
signs.photos = signs.immich;
signs.files = signs.opencloud;
signs.navidrome = signs.music;
signs.audiobookshelf = signs.audiobooks;
signs.mealie = signs.recipes;
for (const k of Object.keys(signs)) signs[k] = signs[k].split("|");
// The rock of each one, from the shadow to the light. Its top is the same evening light for them all, the
// one of the land. An app that is not here has the land of the sea that was chosen.
const rocks = {
  jellyfin: ["#2a1550", "#4d2a8c", "#7d4fd0", "#a987f0"], immich: ["#4a150f", "#8f2a18", "#d8492c", "#ff7d4f"], opencloud: ["#062f2c", "#0d5a50", "#1f9480", "#5cc9ad"],
  seerr: ["#3d1038", "#74245f", "#b8468f", "#e883bb"], sonarr: ["#0b2f42", "#155a78", "#2b8fb5", "#74c4dd"], radarr: ["#45290a", "#80500f", "#bd7f1f", "#e8ad4a"],
  prowlarr: ["#4a1d0a", "#8c3d12", "#cf6a24", "#f79a55"], qbittorrent: ["#1c2350", "#35438c", "#5a6cc8", "#98a6ee"], bazarr: ["#2b3410", "#53651f", "#879c3a", "#bccb74"],
  video: ["#3d1038", "#74245f", "#b8468f", "#e883bb"],
};
rocks.clip = rocks.video;
rocks.cinema = rocks.multimedia = rocks.jellyfin;
rocks.photos = rocks.immich;
rocks.files = rocks.opencloud;
rocks.music = rocks.navidrome = rocks.radarr;
rocks.audiobooks = rocks.audiobookshelf = rocks.sonarr;
rocks.recipes = rocks.mealie = rocks.bazarr;
const greys = ["#2a3048", "#454d6b", "#68718f", "#8a93ae", "#b3bacd", "#dfe2ea"];
// In the other seas each one takes a part of the color of their land, so that they go together.
const blend = (a, b, k) => { const to = rgb(b); return `#${rgb(a).map((v, i) => Math.round(mixed(v, to[i], k)).toString(16).padStart(2, "0")).join("")}`; };
// How high the island of each one is.
const heights = { cinema: 1, jellyfin: 0.88, qbittorrent: 0.66, immich: 0.6, radarr: 0.42, opencloud: 0.4, sonarr: 0.38, seerr: 0.25, prowlarr: 0.2, bazarr: 0.18, navidrome: 0.5, audiobookshelf: 0.34, mealie: 0.22, video: 0.45 };

// Eight by six cells of an invented picture.
const pictures = [
  (x, y) => (y > 3 ? (x === 3 && y === 4 ? sun : "#1a3bc4") : Math.hypot(x - 3.5, y - 2.6) < 1.4 ? sun : y < 2 ? "#ff8a5c" : red),
  (x, y) => (y >= 4 - (x > 4 ? 1 : 0) ? "#1c6b45" : y >= 3 - (x > 1 && x < 5 ? 1 : 0) ? "#3aa06a" : x === 6 && y === 1 ? white : "#9ed0ff"),
  (x, y) => (y < 2 && x > 1 && x < 6 ? "#3b2430" : y < 4 && x > 1 && x < 6 ? ((x === 3 || x === 5) && y === 2 ? "#2a1820" : "#f0c9a0") : y > 3 && x > 0 && x < 7 ? red : "#f1ece0"),
  (x, y) => (y > 2 - (x % 3) && x % 4 !== 3 ? ((x + y) % 3 === 0 ? sun : "#232a55") : "#5d3fa0"),
  (x, y) => (Math.hypot(x - 3.5, y - 2) < 1.2 ? sun : Math.hypot(x - 3.5, y - 2) < 2.6 ? "#ff8fb1" : x === 3 && y > 3 ? "#1c6b45" : "#dff0e4"),
  (x, y) => (y === 5 ? "#d9b98a" : (y > 2 && x > 2 && x < 6 && x - 2 <= y - 1) || (x === 5 && y === 2) ? "#c9793f" : spray),
  (x, y) => (y > 3 ? "#e9edf2" : y > 4 - Math.abs(4 - x) ? "#6e84a3" : "#223058"),
];
const tesserae = ["#f3e2b3", "#f5a52a", "#2f62b5", "#f7d27c", "#f0902a", "#6b3018", "#3d9488", "#f5f0e0", "#f7d27c", "#f3e2b3", "#f5a52a", "#a9c6e8", "#2f62b5", "#4a86d8"];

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
    if (n < 9) localStorage.setItem(`odiseus-seen-${name}`, n);
    return n;
  } catch { return 1; }
}

// The places, from left to right, and in each one: where the ship is, the level of the water, the
// size of the ship and how deep the sea is, as parts of the window. Past the edge there is no ship.
const order = ["door", "home", "services", "add", "mine", "devices", "backups"];
const spots = { door: [0.7, 0.66, 0.3, 0.42], home: [0.735, 0.6, 0.3, 0.18], services: [1.4, 0.7, 0.16, 0.17], add: [0.875, 0.62, 0.15, 0.11], mine: [1.4, 0.76, 0.16, 0.3], devices: [1.4, 0.6, 0.16, 0.12], backups: [0.71, 0.36, 0.2, 0.2] };
const placed = (name) => (order.includes(name) || beside[name] ? name : "home");
// Pages that say themselves where the water is, and the place that each one is next to.
const beside = { files: "mine", photos: "mine", trip: "devices" };
// What the pointer does by itself, so that the drawing does not take it.
const busy = "a, button, input, select, textarea, summary, label, dialog, form, [data-id], .settings, .solid, .top > *, .foot > *";

// The inks of what the downloads do to the ship: the hole, its torn edge, the boards and their seams.
const patched = (state) => [[30, 33, 50], [120, 104, 78], ...colours(state?.company)];

export function sea(pick = () => {}) {
  const canvas = document.createElement("canvas");
  canvas.className = "sea";
  canvas.setAttribute("aria-hidden", "true");
  const g = canvas.getContext("2d");
  // Without a drawing the words are enough.
  if (!g) return { canvas, tell() {}, at() {}, wear() {} };
  let ship, wide = 0, high = 0, dense = 0, cell = 4, cols = 0, rows = 0, tiles = {}, depth, matter, light, shade, tall;
  let now = 6, before = 0, asked = 0, place = "door", touch = [], over = null, was = null, slowness = 1, pace = 0.016, eased = 0, stirred = 0, ticked = 0;
  let want = { hurt: 0, known: true, islands: [], offers: [], nights: [], night: 0, tunnel: true, photos: false, guides: {} };
  let look = { sail: "eye", motion: "auto", labels: "yes" };
  let paper = false, ground = rgb(grounds.black), [water, land, high_light] = seas.odyssey, inks = [...made, [90, 130, 255], ...patched()];
  const resting = () => rests(look), grown = new Map();
  // How things are now, on their way to how they have to be.
  const is = { cam: 0, on: 1, long: 1, way: 1, from: null, hurt: 0, sure: 1, under: 0, night: 0, turn: 0, open: 0, rise: 1, tunnel: null, level: null, x: 0.7, b: 0.66, r: 0.3, d: 0.42 };
  const mouse = { x: -1e4, y: -1e4, to_x: 0, to_y: 0, a: 0, b: 0 };

  // ---- Cells
  const tile = (name, paint) => tiles[name] ??= (() => {
    const t = document.createElement("canvas"), k = t.getContext("2d");
    t.width = t.height = Math.round(cell * dense);
    k.scale(t.width / cell, t.width / cell);
    k.textAlign = "center";
    k.textBaseline = "middle";
    paint(k);
    return t;
  })();
  const snap = (v) => Math.round(v / cell) * cell;
  const put = (t, x, y) => g.drawImage(t, x, y, cell, cell);
  // Of the sea: a square of ten sizes.
  const square = (c, size = 9) => tile(`q${c}${size}`, (k) => { const w = (cell - 0.9) * size / 10; k.fillStyle = c; k.fillRect((cell - w) / 2, (cell - w) / 2, w, w); });
  const point = (c) => tile(`.${c}`, (k) => { k.fillStyle = c; k.fillRect(cell * 0.32, cell * 0.32, cell * 0.36, cell * 0.36); });
  const full = (c) => tile(`f${c}`, (k) => { k.fillStyle = paper && c === white ? "#1f45e0" : c; k.fillRect(0.45, 0.45, cell - 0.9, cell - 0.9); });
  // Of the person: a letter, and under it its own colour without a gap. What is yours has a body.
  const letter = (k, c, sign, body, under = c) => {
    k.fillStyle = `rgb(${ground})`;
    k.fillRect(0, 0, cell, cell);
    k.globalAlpha = body;
    k.fillStyle = under;
    k.fillRect(0, 0, cell, cell);
    k.globalAlpha = 1;
    k.font = `700 ${cell * 1.1}px "JetBrains Mono", ui-monospace, monospace`;
    k.fillStyle = c;
    k.fillText(sign, cell / 2, cell * 0.55);
  };
  const any = (x, y) => Math.floor(hash(Math.round(x / cell), Math.round(y / cell) + 77) * 3);
  const written = (c, x, y, body = 0.48) => {
    const v = any(x, y);
    put(tile(`e${body}${c}${v}`, (k) => {
      const s = shine(rgb(c)), l = Math.round(clamp(s * 1.1 + 0.36) * 7);
      if (paper) letter(k, s > 0.6 ? between(rgb(c), night, body > 0.6 ? 0.3 : 0.5) : c, letters[clamp(9 - l, 2, 7)][v], Math.max(0.8, body), c);
      else letter(k, vivid(c), letters[clamp(l, 2, 7)][v], body);
    }), x, y);
  };
  // On paper what was white turns to ink, and the rest keeps the shades of the night.
  const pale = [0, 2, 4];
  const plank = (m, l, v) => tile(`w${m} ${l}${v}`, (k) => {
    const f = l / 7, c = inks[m];
    if (paper) letter(k, between(c, night, pale.includes(m) || m === 6 ? 0.78 - 0.42 * f : 0.34 - 0.24 * f), letters[pale.includes(m) ? clamp(7 - l, 1, 6) : clamp(l, 3, 7)][v], (m === 2 ? 0.16 : 0.34) + 0.2 * f);
    else letter(k, between(ground, m === 3 ? c.map((x) => Math.min(255, x + (255 - x) * 0.14)) : c, 0.84 + 0.16 * f), letters[Math.max(l, 2)][v], 0.46 + 0.12 * f);
  });

  // ---- Where something is written, and nothing is drawn
  let rooms = [], top_end = 0, foot_top = 0, measured = 0, stage = false, centers = new Map();
  const room = (x, y, d) => {
    let f = 1;
    for (const r of rooms) {
      const a = Math.max(r[0] - x, 0, x - r[2]), b = Math.max(r[1] - y, 0, y - r[3]);
      if (a < d && b < d) f = Math.min(f, Math.hypot(a, b) / d);
    }
    return f;
  };
  function measure() {
    measured = 0;
    const box = canvas.getBoundingClientRect(), rect = (r) => [r.left - box.left, r.top - box.top, r.right - box.left, r.bottom - box.top];
    const of = (e) => {
      // Closed, only its name is there.
      if (e.matches("details:not([open])")) e = e.firstElementChild;
      if (e.matches("button, a, input, select, textarea, canvas, .solid, .tail") || !e.childNodes.length) return e.getBoundingClientRect();
      const q = document.createRange();
      q.selectNodeContents(e);
      return q.getBoundingClientRect();
    };
    const all = [], leaves = (e) => { if (e === canvas || !e.offsetWidth) return; if (e.matches("section, .part")) [...e.children].forEach(leaves); else all.push(rect(of(e))); };
    document.querySelectorAll("[data-room], .out header > *").forEach(leaves);
    const inside = document.body.classList.contains("in"), here = inside ? document.querySelector(".at:not([hidden])") : document.getElementById("main"), top = inside ? here?.querySelector(":scope > .top") : here, foot = here?.querySelector(":scope > .foot");
    // While one travels, only what stays has its place.
    if (is.on > 0.5 && top) [...top.children].forEach(leaves);
    top_end = top ? Math.max(90, ...[...top.children].filter((e) => e !== canvas && e.offsetWidth && !(innerWidth >= 900 && e.matches(".aside"))).map((e) => rect(e.getBoundingClientRect())[3])) : 0;
    foot_top = foot?.offsetHeight ? rect(foot.getBoundingClientRect())[1] : 0;
    centers = new Map();
    if (foot) for (const e of foot.querySelectorAll("li, h2, p")) {
      if (!e.offsetWidth) continue;
      const r = rect(e.getBoundingClientRect());
      if (is.on > 0.5) all.push(r);
      if (e.dataset.id) centers.set(e.dataset.id, [(r[0] + r[2]) / 2, r[2] - r[0], r[1]]);
    }
    rooms = all.filter((r) => r[2] > r[0]);
  }
  // The lowest thing written above the water, between two sides.
  const roof = (x0, x1, b) => rooms.reduce((t, r) => (r[0] < x1 && r[2] > x0 && r[1] < b - 6 ? Math.max(t, r[3]) : t), 72);

  function size() {
    const on = canvas.parentElement === document.body, box = canvas.getBoundingClientRect(), d = Math.min(2, Math.max(1, devicePixelRatio || 1));
    if (!box.width || !box.height) return false;
    const narrow = innerWidth < 760;
    const c = on ? Math.round((narrow ? 5.5 * slowness : clamp(box.width / 176, 6.5, 10) * slowness) * d) / d : 4;
    if (box.width === wide && box.height === high && d === dense && c === cell && on === stage) return true;
    [wide, high, dense, cell, tiles, stage] = [box.width, box.height, d, c, {}, on];
    canvas.width = Math.round(wide * d);
    canvas.height = Math.round(high * d);
    cols = Math.ceil(wide / cell) + 1;
    rows = Math.ceil(high / cell) + 1;
    [depth, matter, light, shade, tall] = [new Float32Array(cols * rows), new Int8Array(cols * rows), new Float32Array(cols * rows), new Uint8Array(cols), new Float32Array(cols)];
    is.level = null;
    measured = 99;
    return true;
  }

  // ---- What changes little by little
  const slow = (name, to, speed, from = to) => {
    const v = grown.get(name) ?? from, w = resting() ? to : v + clamp(to - v, -eased * speed, eased * speed);
    grown.set(name, w);
    return w;
  };
  const near = (name, to, speed) => { is[name] = resting() ? to : is[name] + (to - is[name]) * (1 - Math.exp(-eased * speed)); };
  const drops = [];
  const splash = (x, y, n, colors, f = 1) => {
    if (resting()) return;
    for (let i = 0; i < n && drops.length < 500; i++) drops.push({ x: x + (Math.random() - 0.5) * 40 * f, y, vx: (Math.random() - 0.5) * 190 * f, vy: -(60 + Math.random() * 230) * f, t: 0.6 + Math.random() * 0.6, c: colors[Math.floor(Math.random() * colors.length)] });
  };
  // What breaks comes loose from its letters. Its place stays marked, and the piece falls with its own
  // colour until the water takes it.
  function loose(i, j, x, y, end, c) {
    const v = Math.floor(hash(i, j + 5) * 3);
    put(tile(`l${c}${v}`, (k) => { k.globalAlpha = paper ? 0.6 : 0.42; k.font = `700 ${cell * 1.1}px "JetBrains Mono", ui-monospace, monospace`; k.fillStyle = c; k.fillText(letters[3][v], cell / 2, cell * 0.55); }), x, y);
    if (hash(i, j + 7) > 0.3) return;
    const q = (now * (0.3 + 0.2 * hash(j, i)) + hash(i + 3, j)) % 1, Y = snap(mixed(y, end, q * q)), X = x + snap(q * cell * 7 * (hash(j, i + 4) - 0.2));
    if (Y < end && Y > y + cell && room(X, Y, cell) >= 1) put(square(q > 0.9 ? water[4] : q > 0.72 ? water[3] : c, Math.round(9 - q * 2)), X, Y);
  }

  // ---- The ship, turned a little: each cell is what is nearest. `line` is where the water covers it
  // `state`: what the downloads do to it. The ships of the nights that are kept have none.
  function vessel(cx, cy, r, { line = null, turn = -0.72, pitch = 0, hurt = 0, alpha = 1, there = 1, tint = null, dim = 1, shift = 0, oars = false, step = 1, state = null }) {
    const { side = "", cut = false } = state ?? {}, key = `${side} ${cut}`, sail = () => (look.sail === "letter" ? initial(look.server || "Odiseus") : sails[look.sail]);
    // Two are kept: the one of now and the whole one of the nights.
    ship ??= {};
    const built = ship[key] ??= points(sail(), !cut, side);
    // How much of the side is still open, from all of it to none.
    const open = side === "leak" ? 1 : side.length > 5 ? 1 - +side.slice(5) : 0, leaks = open > 0;
    if (cut) oars = false;
    const i0 = Math.max(0, Math.floor((cx - r * 1.6) / cell)), i1 = Math.min(cols - 1, Math.ceil((cx + r * 1.7) / cell)), j0 = Math.max(0, Math.floor((cy - r * 1.6) / cell)), j1 = Math.min(rows - 1, Math.ceil((cy + r * 0.8) / cell));
    if (i1 <= i0 || j1 <= j0) return;
    for (let j = j0; j <= j1; j++) depth.fill(-9, j * cols + i0, j * cols + i1 + 1);
    const t = now + shift, by = (a) => [Math.cos(a), Math.sin(a)];
    // Open on one side, it leans to it.
    const [ca, sa] = by(turn + Math.sin(t * 0.23) * 0.08), [cr, sr] = by(Math.sin(t * 0.8) * (cut ? 0.022 : 0.045) - 0.24 * open), [cp, sp] = by(-(Math.sin(t * 0.62 + 1) * 0.04 + pitch - 0.05 * open)), [ct, st] = by(0.07 + mouse.b * 0.12);
    const mark = (x, y, z, m, lit, nx, ny, nz) => {
      let a = x * cp - y * sp, b = x * sp + y * cp;
      x = a; y = b * cr - z * sr; z = b * sr + z * cr;
      a = x * ca + z * sa; z = -x * sa + z * ca; x = a;
      a = y * ct - z * st; z = y * st + z * ct; y = a;
      const k = r / (1 - z * 0.16), i = Math.floor((cx + x * k) / cell), j = Math.floor((cy - y * k) / cell), q = j * cols + i;
      if (i < i0 || j < j0 || i > i1 || j > j1 || z <= depth[q]) return;
      depth[q] = z;
      matter[q] = m;
      if (lit) { light[q] = lit; return; }
      a = nx * cp - ny * sp; b = nx * sp + ny * cp; nx = a; ny = b * cr - nz * sr; nz = b * sr + nz * cr;
      a = nx * ca + nz * sa; nz = -nx * sa + nz * ca; nx = a;
      a = ny * ct - nz * st; nz = ny * st + nz * ct; ny = a;
      if (nz < 0) { nx = -nx; ny = -ny; nz = -nz; }
      light[q] = Math.max(0.16, 0.24 + 0.86 * (nx * 0.24 + ny * 0.42 + nz * 0.84));
    };
    for (let i = 0; i < built.length; i += 7 * step) mark(built[i], built[i + 1], built[i + 2], built[i + 6], 0, built[i + 3], built[i + 4], built[i + 5]);
    // No oars where the side is open.
    if (oars) moving(t, Math.ceil(r / cell * 1.2), (x, y, z, ...rest) => { if (!(leaks && z > 0 && x > -0.45)) mark(x, y, z, ...rest); });
    g.globalAlpha = alpha;
    for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
      const q = j * cols + i, x = i * cell, y = j * cell, m = tint ?? matter[q];
      if (depth[q] <= -9 || (there < 1 && hash(i, j) > there) || (line && y > line(x) + cell) || room(x, y, cell * 2.2) < 1) continue;
      // From the prow, and a quarter of the ship at most.
      const along = (x - cx + r * 1.15) / (r * 2.3) + (hash(0, j >> 1) - 0.5) * 0.1;
      if (hurt > 0.01 && !whole.includes(m) && along > 1.04 - hurt * 0.3) {
        loose(i, j, x, y, line ? line(x) : cy, `#${inks[m].map((v) => v.toString(16).padStart(2, "0")).join("")}`);
        continue;
      }
      const l = Math.floor(clamp(light[q] * dim * 7.6 + (dither(i, j) - 0.5) * 0.7, 0, 7));
      put(plank(m, l, Math.floor(hash(i, j + (l << 4)) * 3)), x, y);
    }
    g.globalAlpha = 1;
    if (leaks && line) {
      // From the middle of the hole, turned as the ship is.
      let x = 0.03 + 0.25 * (1 - open), y = -0.1, z = 0.24, a = x * cp - y * sp, b = x * sp + y * cp;
      x = a; y = b * cr - z * sr; z = b * sr + z * cr;
      a = x * ca + z * sa; z = -x * sa + z * ca; x = a;
      a = y * ct - z * st; z = y * st + z * ct; y = a;
      const k = r / (1 - z * 0.16);
      spill(cx + x * k, cy - y * k, r, line, t, open);
    }
    if (line) for (let i = Math.max(0, Math.floor((cx - r) / cell)); i < Math.min(cols, (cx + r) / cell); i++) {
      const u = Math.abs(i * cell - cx) / r, v = Math.abs(i * cell - cx - r * 0.05) / r;
      shade[i] = v < 0.42 ? 1 : 2;
      tall[i] = r * (v < 0.42 ? 0.95 : 0.35 * (1.1 - u));
    }
  }

  // What gets out by the breach: yours while it is written, of the sea when it touches it.
  function spill(x0, y0, r, line, t, flow) {
    const n = Math.round(r / cell * 4.2 * flow);
    for (let i = 0; i < n; i++) {
      const a = hash(i, 11), b = hash(i, 12), q = (t * (0.1 + 0.05 * b) + a) % 1, fall = 0.2, c = ["#ffd83d", "#ff6a4d", paper ? "#12307a" : "#f4f4ee"][i % 3];
      const from = x0 + (b - 0.5) * r * 0.5, end = line(from) + cell;
      if (q < fall) {
        const f = q / fall, x = from - f * r * 0.05, y = mixed(y0, end, f * f);
        if (room(x, y, cell) >= 1) written(c, snap(x), snap(y), 0.5);
        continue;
      }
      const f = (q - fall) / (1 - fall), x = from - r * 0.05 - f * r * (1.5 + b * 0.9), y = line(x) + cell * (1 + Math.floor(hash(i, 13) * 5) * (0.4 + 0.6 * f)), size = Math.round(9 - 7 * f);
      if (size > 1 && x > -cell && room(x, y, cell) >= 1) put(square(c, size), snap(x), snap(y));
    }
  }

  let stone = {}, own = [];
  const rock = (id) => stone[id] ??= rocks[id] ? land.map((c, i) => (rocks[id][i] ? blend(rocks[id][i], c, land === seas.odyssey[1] ? 0 : 0.3) : c)) : land;
  // ---- An island with a shape of its own. `up`: how much of it is out of the water
  const shapes = {};
  const shape = (id) => shapes[id] ??= (() => {
    const n = seed(id), side = hash(n, 3) > 0.5 ? 1 : -1;
    const tops = [[0, 0.3 + hash(n, 2) * 0.1, 1], [side * (0.34 + hash(n, 4) * 0.2), 0.2 + hash(n, 5) * 0.12, 0.42 + hash(n, 6) * 0.3], [-side * (0.45 + hash(n, 7) * 0.15), 0.18, 0.22 + hash(n, 8) * 0.18]];
    return (u) => (Math.abs(u) >= 1 ? 0 : tops.reduce((h, [c, w, a]) => Math.max(h, a * Math.max(0, 1 - (Math.abs(u - c) / w / 1.7) ** 1.25)), 0.09 * (1 - u ** 4)));
  })();
  // `edge`: how its outline is drawn, "lit" the one that is looked at, "dots" the one that is not here yet.
  function island(x, half, h, line, id, { up = 1, hurt = 0, alpha = 1, lit = false, edge = "", foreign = false }) {
    const of = foreign ? greys : rock(id), at = shape(id), n = seed(id), height = (X) => at((X - x) / half) * h * (0.9 + 0.2 * noise(X / cell * 0.45 + n, 2)), beat = Math.floor(now * 7);
    g.globalAlpha = alpha;
    for (let i = Math.max(0, Math.floor((x - half) / cell)); i <= Math.min(cols - 1, Math.ceil((x + half) / cell)); i++) {
      const X = i * cell, a = height(X), b = height(X + cell), c = height(X - cell), foot = line(X) + cell * 2;
      if (a < cell / 2) continue;
      const crown = foot - a * up - cell * 1.4;
      if (up > 0.01) {
        shade[i] = 3;
        own[i] = of[2];
        tall[i] = a * up * 0.9;
        for (let j = Math.floor(crown / cell); j * cell < foot; j++) {
          const Y = j * cell;
          if (room(X, Y, cell * 1.6) < 1) continue;
          // Its crown sparkles while it rises.
          if (up < 0.985 && Y - crown < cell * 1.4 && hash(i, j + beat) > 0.35) { written(["#2f5cff", spray, sun, red, white][Math.floor(hash(j, i) * 5)], X, Y); continue; }
          if (hurt > 0.02 && (X - x) / half > 0.12 && hash(i >> 1, j >> 1) < hurt * 0.8) { loose(i, j, X, Y, foot, of[3]); continue; }
          const e = (foot - Y + a * (1 - up)) / h, slope = clamp((c - b) / (cell * 2.6), -1, 1);
          const v = clamp(0.9 + e * 2.7 + slope * 1.15 + (noise(i * 0.33 + n, j * 0.55) - 0.5) * 1.1 + (dither(i, j) - 0.5) * 0.75 + (lit ? 0.7 : 0), 0, 5.4);
          // What Odiseus did not make has no letters: nothing of it was written by Odiseus.
          if (foreign) put(square(of[Math.floor(v)], Math.round(4 + v)), X, Y);
          else written(of[Math.floor(v)], X, Y);
        }
      }
      if (!edge) continue;
      const k = edge === "lit" ? up : 1, Y = snap(line(X) - a * k) - cell * 2, steps = Math.max(1, Math.round(Math.abs(a - c) / cell));
      for (let r = 0; r < steps; r++) {
        const y = snap(Y + (a > c ? r : -r) * cell * k);
        if (y > line(X) || room(X, y, cell) < 1) continue;
        if (edge === "lit") put(full(high_light), X, y);
        else if ((i + r) % 2 === 0) put(point(edge === "later" ? "#3a4157" : paper ? "#1a3bc4" : "#8fb0ff"), X, y);
      }
    }
    g.globalAlpha = 1;
    return height(snap(x)) * up;
  }
  function sign(id, name, x, y, k, c) {
    if (k < 0.55) return;
    const grid = signs[id];
    if (!grid) {
      g.font = `600 ${cell * 8}px "Host Grotesk", sans-serif`;
      g.textAlign = "center";
      g.textBaseline = "alphabetic";
      g.fillStyle = c;
      return g.fillText([...name][0]?.toLocaleUpperCase() ?? "?", x, y);
    }
    const x0 = snap(x) - 4 * cell, y0 = snap(y - (grid.length + 1) * cell + Math.sin(now * 1.3 + x * 0.01) * cell * 0.6);
    grid.forEach((l, j) => [...l].forEach((p, i) => { if (p === "#" && hash(i + 9, j + seed(id)) < (k - 0.55) * 2.4 && room(x0 + i * cell, y0 + j * cell, cell) >= 1) put(full(c), x0 + i * cell, y0 + j * cell); }));
  }

  // ---- The mountain of photos
  function mountain(x0, width, most, line) {
    const n = Math.floor(width / cell / 9), rises = Math.floor(most / cell / 7);
    for (let c = 0; c < n; c++) {
      const u = (c + 0.5) / n * 2 - 1, tallest = Math.max(1, Math.round(rises * Math.max(0, 1 - Math.abs(u + 0.06)) ** 0.62 * (0.86 + 0.22 * hash(c, 5)))), X = snap(x0) + c * 9 * cell;
      for (let i = 0; i < 8; i++) { const q = Math.round(X / cell) + i; if (q >= 0 && q < cols) { shade[q] = 5; tall[q] = tallest * 3.5 * cell; } }
      const foot = Math.floor((line(X + 4 * cell) + cell * 3) / cell);
      for (let r = 0; r < tallest; r++) {
        const Y = (foot - (r + 1) * 7 + 1) * cell, paint = pictures[Math.floor(hash(c + 3, r) * pictures.length)];
        for (let q = 0; q < 6; q++) for (let p = 0; p < 8; p++) if (room(X + p * cell, Y + q * cell, cell * 2) >= 1) written(paint(p, q), X + p * cell, Y + q * cell, 0.78);
      }
    }
  }

  // ---- A round gate with its rim of tiles. `shut`: from 0, open, to 1
  function gate(cx, cy, size, { open, there = 1 }) {
    const inner = size / cell * 0.68, rim = inner * 1.24, out = inner * 1.5, n = tesserae.length, l = Math.ceil(out) + 1;
    for (let j = -l; j <= l; j++) for (let i = -l; i <= l; i++) {
      const r = Math.hypot(i, j), x = snap(cx) + i * cell, y = snap(cy) + j * cell;
      if (r > out + 0.3 || (there < 1 && hash(i + 40, j + 40) > there + 0.02) || room(x, y, cell * 1.5) < 1) continue;
      const a = (Math.atan2(j, i) / 6.2832 + 1 + now * 0.004) % 1 * n, q = Math.floor(a), f = a - q, gap = inner > 8 ? 0.09 : 0.13;
      let c;
      if (r > rim + 0.2) c = r > out - 0.6 ? "#3c5388" : (q + (r > (rim + out) / 2 ? 1 : 0)) % 3 === 0 && f > 0.25 && f < 0.75 ? "#33508f" : i + j < 0 ? "#8fa6cf" : "#5b74a8";
      else if (r > inner) c = f < gap || f > 1 - gap * 0.6 ? "#0b1228" : tesserae[q];
      else if (r > inner * open) c = ((Math.atan2(j, i) + r * 0.09) * 8 / 6.2832 % 1 + 1) % 1 < 0.12 ? "#1b2745" : q % 2 ? "#3f5688" : "#4b659c";
      else {
        const u = i / inner, v = j / inner, glow = Math.exp(-(u * u + v * v) * 9), lines = [Math.abs(Math.hypot(u + 0.5, v + 0.75) - 1.05), Math.abs(Math.hypot(u - 0.7, v - 0.35) - 0.95), Math.abs(u * 0.5 + v * 0.9 - 0.05 - 0.1 * Math.sin(now * 0.6))];
        const w = (glow * 1.5 + Math.max(0, 1 - Math.min(...lines) * 16) * 0.75) * (1 - 0.75 * is.open) + (hash(i + 9, j + 3) > 0.955 ? 0.9 * (0.6 + 0.4 * Math.sin(now * 2 + i)) : 0) + (dither(i + 64, j + 64) - 0.5) * 0.42;
        c = w < 0.2 ? "#0b1c63" : w < 0.5 ? "#1a3bc4" : w < 0.85 ? "#4f8bff" : w < 1.2 ? "#a9d4ff" : white;
      }
      put(full(c), x, y);
    }
  }
  // Where there is no water, a river of stars.
  function river(dry, cam) {
    const middle = high * 0.62, half = high * 0.2;
    for (let i = 0; i < cols; i++) {
      if (!dry(i)) continue;
      const x = i * cell, X = x + cam * 0.5, c = middle + Math.sin(X * 0.0021 + 1) * half * 0.45 - (x / wide - 0.5) * half * 0.7, w = half * (0.75 + 0.35 * Math.sin(X * 0.004)), at = i + Math.floor(cam * 0.5 / cell);
      for (let j = Math.max(0, Math.floor((c - w * 1.7) / cell)); j < rows && j * cell < c + w * 1.7; j++) {
        const y = j * cell, f = Math.exp(-(((y - c) / w) ** 2) * 1.5), v = f * (noise(X * 0.011 + now * 0.02, y * 0.02) * 0.75 + noise(X * 0.034 - now * 0.015, y * 0.06) * 0.55) - 0.12;
        if (dither(at, j) > v * 1.05 || room(x, y, cell * 2.4) < 1) continue;
        const h = hash(at, j), c1 = h > 0.985 ? white : h > 0.96 ? water[3] : v > 0.62 ? water[2] : v > 0.36 ? water[1] : water[0];
        put(h > 0.985 || v < 0.3 ? point(c1) : full(c1), x, y);
      }
    }
  }

  // ---- What a thing in the drawing means, written beside it. After some visits it is not needed
  let visits = 0, noted = "";
  function guide(line) {
    if (!stage || look.labels !== "yes" || is.on < 1) return;
    const small = innerWidth < 900, say = want.guides ?? {}, key = place === "home" && want.hurt ? "home-hurt" : place;
    const first = want.islands[0], offer = want.offers.find((o) => !o.have && !o.later && !o.tight && !o.step), at_first = first && centers.get(first.id), at_offer = offer && centers.get(offer.id);
    // Where it is, what it says, on which side, and where its line goes.
    const all = {
      home: () => [is.sx, is.sy - is.size * 0.95, want.hurt ? say.hurt : !want.known ? say.unknown : want.empty ? say.empty : say.home, "left", is.sx - is.size * 0.5],
      services: () => want.picked || want.group || !at_first || want.islands.length > 6 ? null : [at_first[0], line(at_first[0]) - (grown.get(`h ${first.id}`) ?? 0) * 0.5, say.services, "over", at_first[0] + cell * 6],
      add: () => at_offer && [at_offer[0], line(at_offer[0]) - cell * 11, say.add, "above"],
      mine: () => want.photos && [wide * 0.46, is.base - high * 0.07, say.mine, "left", wide * 0.515],
    }[place]?.();
    if (!all || !all[2] || want.quiet || !isFinite(all[0]) || !isFinite(all[1])) return;
    if (noted !== key) { noted = key; visits = visit(key); }
    if (visits > 6) return;
    const [x, y, text, side, to] = all, f = (small ? 14 : 16) * (look.size === "large" ? 1.15 : 1), lines = [""];
    g.font = `500 ${f}px "Host Grotesk", system-ui, sans-serif`;
    for (const w of text.split(" ")) {
      const more = `${lines.at(-1)} ${w}`.trim();
      if (g.measureText(more).width > (small ? wide - 60 : 240) && lines.at(-1)) lines.push(w); else lines[lines.length - 1] = more;
    }
    const w = Math.max(...lines.map((l) => g.measureText(l).width)) + 24, h = lines.length * (f + 5) + 16;
    let X = { left: (place === "home" ? x - is.size * 1.25 : x) - w, right: x + Math.min(130, wide * 0.12), over: x + wide * 0.115, above: x - cell * 6 }[side] ?? x - w / 2;
    let Y = side === "over" ? y - h - high * 0.07 : side === "above" ? y - h : y - h / 2;
    if (small) { X = (wide - w) / 2; Y = is.base + 18; }
    X = clamp(X, 10, wide - w - 10);
    Y = Math.max(76, Y);
    if (rooms.some((r) => r[0] < X + w + 10 && r[2] > X - 10 && r[1] < Y + h + 8 && r[3] > Y - 8)) return;
    if (to != null && !small) {
      const ax = side === "left" ? X + w : X, ay = Y + h / 2, n = Math.ceil(Math.hypot(to - ax, y - ay) / cell / 1.7);
      for (let i = 1; i <= n; i++) put(point(paper ? "#1335c4" : sun), snap(mixed(ax, to, i / n)), snap(mixed(ay, y, i / n)));
    }
    g.fillStyle = paper ? white : "#0b0d16";
    g.beginPath();
    g.roundRect(X, Y, w, h, { round: 20, soft: 12 }[look.edges]);
    g.fill();
    g.strokeStyle = paper ? "#1335c4" : high_light;
    g.lineWidth = 1.5;
    g.stroke();
    g.fillStyle = paper ? "#12162a" : "#f3f4ef";
    g.textAlign = "left";
    g.textBaseline = "middle";
    lines.forEach((l, i) => g.fillText(l, X + 12, Y + 8 + (f + 5) * (i + 0.5)));
  }

  // ---- One picture of the whole window. The camera travels from a place to another
  const turn_of = () => -0.72 + mouse.a * 0.42;
  // The pages of the downloads are of the services, and have the ship of Home beside them.
  const spot = () => spots[place === "services" && want.boat ? "home" : place];
  function level(small) {
    // A long page does not make a bigger sea.
    const page = Math.min(high, innerHeight * 1.2), [, l, , d] = spot();
    if (small) return (top_end + wide * (place === "backups" ? 0.42 : 0.52)) / high;
    // Two heights in the whole panel: one thing at a time, or many. Only words that do not fit lower it.
    if (place !== "backups" && place !== "door") return Math.max((place === "mine" ? 0.82 : 0.64) * innerHeight, top_end + 24) / high;
    return foot_top ? Math.min(high > page ? 1 : 0.8, (foot_top - Math.min(page * d * 0.86, page * 0.17)) / high) : l * page / high;
  }
  const wipe = () => { g.setTransform(dense, 0, 0, dense, 0, 0); g.clearRect(0, 0, wide, high); };
  function draw(dt) {
    const small = innerWidth < 900, [spot_x, , spot_r, spot_d] = spot(), t = now, page = Math.min(high, innerHeight * 1.2), still = resting();
    if (measured++ > 10) measure();
    shade.fill(0);
    touch = [];
    is.on = still ? 1 : Math.min(1, is.on + dt / is.long);
    const e = is.on < 0.5 ? 4 * is.on ** 3 : 1 - (-2 * is.on + 2) ** 3 / 2, from = is.from, speed = is.on < 1 ? Math.sin(is.on * Math.PI) : 0;
    const to_level = level(small);
    is.level = is.level === null || is.on < 0.3 || still ? to_level : is.level + (to_level - is.level) * Math.min(1, dt * 4);
    let x_to = small && spot_x < 1 ? 0.5 : spot_x;
    if (spot_x > 1 && from) x_to = is.way > 0 ? 1.4 : -0.4;
    const aim = { cam: order.indexOf(place), x: x_to, b: is.level, r: spot_r, d: spot_d };
    for (const k of Object.keys(aim)) is[k] = from && is.on < 1 ? mixed(from[k], aim[k], e) : aim[k];
    is.hurt = still ? want.hurt : is.hurt + clamp(want.hurt - is.hurt, -dt * 0.45, dt * 0.9);
    is.sure = still ? (want.known ? 1 : 0.45) : is.sure + clamp((want.known ? 1 : 0.45) - is.sure, -dt, dt);
    is.tunnel ??= want.tunnel ? 1 : 0;
    is.tunnel = still ? (want.tunnel ? 1 : 0) : is.tunnel + clamp((want.tunnel ? 1 : 0) - is.tunnel, -dt * 0.6, dt * 0.45);
    near("night", place === "backups" ? want.night : 0, 3);
    near("turn", speed > 0.12 && is.way < 0 ? 1 : 0, 3.4);
    near("under", place === "backups" ? 1 : 0, place === "backups" ? 2.4 : 6);
    near("open", place === "door" ? 0 : 1, 2.2);
    // While a number is written, the ship comes out of the water (start-on-a-computer, R16).
    near("rise", place === "home" ? want.rise ?? 1 : 1, 4);
    mouse.a += (mouse.to_x - mouse.a) * (1 - Math.exp(-dt * 3));
    mouse.b += (mouse.to_y - mouse.b) * (1 - Math.exp(-dt * 3));
    wipe();

    const step = wide * 1.12, cam = is.cam * step, under = is.under, small_ship = Math.min(small ? wide * 0.27 : page * 0.215, wide * 0.16, (is.b * high - 92) / 1.52), jump = small_ship * 1.95, down = is.night * jump;
    const base = is.b * high - down, rises = (small ? 7 : page * 0.0135) * (1 - under * 0.5), deep = small ? wide * 0.24 : page * is.d, box = canvas.getBoundingClientRect(), mx = mouse.x - box.left, my = mouse.y - box.top;
    is.base = base;
    const line = (X) => {
      const q = (X + cam * 0.85) / wide, d = (X - mx) / 80;
      const y = Math.sin(q * 9 - t * 0.8) * rises + Math.sin(q * 21 + t * 0.65) * rises * 0.36 + Math.sin(q * 4 + t * 0.32) * rises * 0.8;
      return base + (d * d < 9 && !still ? y - Math.exp(-d * d) * Math.max(0, 1 - Math.abs(my - base) / 180) * 18 : y);
    };
    const left = (name) => (order.indexOf(name) - is.cam) * step, close = (name) => Math.abs(left(name)) < wide * 1.1;
    const dry = (i) => is.cam < 1 && is.cam + i * cell / step + (dither(i, 3) - 0.5) * 0.05 < 0.95;
    // The sky: a few stars, and the river of them before the sea begins.
    for (let i = 0; i < (is.cam < 0.9 ? 130 : 54); i++) {
      const X = ((hash(i, 1) * wide * 1.3 - cam * 0.05) % (wide * 1.3) + wide * 1.3) % (wide * 1.3), Y = hash(i, 2) * (i > 53 ? high : base * 0.9);
      if ((i > 53 ? dry(Math.floor(X / cell)) : Y < base - 60) && room(X, Y, 24) >= 1) put(point(hash(i, 4) > 0.8 ? (Math.sin(t * 1.5 + i) > -0.6 ? (paper ? "#6f86c4" : spray) : paper ? "#a9b4d2" : "#4a5478") : paper ? "#a9b4d2" : "#3a4468"), snap(X), snap(Y));
    }
    if (is.cam < 1) river(dry, cam);

    const here = (id) => (small ? null : centers.get(id)), spread = (n, i, a = 0.03, b = 0.97) => wide * mixed(a, b, (i + 0.5) / n), foam = [spray, white, "#3f7bff"];
    if (close("services")) {
      const x0 = left("services"), all = want.islands.slice(0, small && !want.group ? 7 : 99), n = all.length, most = Math.max(small ? wide * 0.14 : 90, Math.min(base - (small ? 0 : want.picked ? page * 0.4 : page * 0.3), small ? wide * 0.42 : page * 0.36));
      // The one that is looked at stays out of the water, and the others sink a little.
      const tops = new Map(), one = all.find((s) => s.id === over || s.id === want.picked)?.id;
      all.forEach((s, i) => {
        // A screen can say where each one stands: `x` and `near` on a small screen, `span` how wide.
        const c = place !== "services" ? null : s.x ? [wide * (small ? s.near ?? 0.5 : s.x), wide * (small ? s.thin ?? (s.near ? 0.32 : 0.36) : s.span ?? 0.36)] : here(s.id), k = slow(`up ${s.id}`, s.sunk ? 0 : s.updating ? 0.3 : one && one !== s.id ? 0.6 : 1, 0.75), x = x0 + (c ? c[0] : spread(n, i)), w = (c ? c[1] : wide * 0.94 / n) * (small ? 0.62 : 0.56), side = Math.max(w * 0.8, cell * 6);
        const space = line(x) - roof(x - side, x + side, base) - cell * (small ? 15 : 16), fits = small || space > cell * 6 ? 1 : 0, there = slow(`fits ${s.id}`, fits, 1.6), alpha = slow(`on ${s.id}`, (s.off ? 0.42 : 1) * (want.known ? 1 : 0.6), 1.2);
        if (there < 0.03) return;
        if (k < 1 && k > 0.3 && Math.random() < 0.5) splash(x + (Math.random() - 0.5) * w, line(x), 2, foam, 0.6);
        const h0 = most * (s.x ? s.high ?? 1 : 0.38 + 0.62 * (heights[s.id] ?? 0.4)), lim = roof(x - cell * 11, x + cell * 11, base), h = slow(`h ${s.id}`, Math.min(h0, Math.max(cell * 5, base - lim - cell * (small ? 17 : 18))), small ? 200 : 320);
        // What is being deleted gets lower as it goes.
        const lit = over === s.id || want.picked === s.id || !!s.lit, tall = h * (1 - (s.gone ?? 0)), up = island(x, w, tall, line, s.id, { up: k * there, hurt: s.wrong ? is.hurt : 0, alpha, lit, edge: s.sunk ? "dots" : lit && k > 0.5 || s.changed ? "lit" : "", foreign: s.foreign });
        tops.set(s.id, [x, up]);
        const blink = Math.sin(t * 7) > -0.3;
        if (!small || !want.group) sign(s.sign ?? s.id, s.name, x, line(x) - (s.sunk ? tall : up) - cell * (small ? 3 : 4), s.sunk ? there : k * there, s.wrong ? (blink ? red : "#8a2f20") : s.sunk ? (paper ? "#1a3bc4" : "#8fb0ff") : s.off ? "#5a6172" : lit ? (paper ? "#c8500f" : sun) : paper ? "#12307a" : "#f4f4ee");
        touch.push([x - w * 0.8, line(x) - Math.max(h, 60) - cell * 13, x + w * 0.8, line(x) + 60, s.still ? null : s.id]);
      });
      // Who needs whom, only around the one that is looked at.
      if (want.group) for (const s of all) for (const [q, u] of (s.uses ?? []).entries()) {
        const a = tops.get(s.id), b = tops.get(u), f = want.picked ?? over;
        if (!a || !b || s.off || (f !== s.id && f !== u)) continue;
        const y0 = line(a[0]) - a[1] - cell * 4, y1 = line(b[0]) - b[1] - cell * 4, m = Math.ceil(Math.abs(b[0] - a[0]) / cell / 2), bow = Math.min(most * 0.34, Math.abs(b[0] - a[0]) * 0.2) + cell * 3;
        for (let i = 0; i <= m; i++) {
          const v = i / m, X = mixed(a[0], b[0], v), Y = mixed(y0, y1, v) - Math.sin(v * Math.PI) * bow, beat = ((v - t * 0.38 + q * 0.5 + a[0] * 0.001) % 1 + 1) % 1;
          if (room(X, Y, cell * 2) >= 1) put(beat > 0.86 ? full(paper ? "#1335c4" : white) : point(paper ? "#c8500f" : sun), snap(X), snap(Y));
        }
      }
    }
    if (close("add")) {
      const x0 = left("add"), n = want.offers.length, most = small ? wide * 0.3 : Math.max(page * 0.1, Math.min(page * 0.25, base - (want.quiet ? page * 0.34 : top_end) - cell * 12));
      want.offers.forEach((s, i) => {
        const c = place === "add" ? here(s.id) : null, k = slow(`offer ${s.id}`, s.have ? 1 : s.step ?? (s.chosen ? 0.5 : 0), s.have || s.step || s.chosen ? 0.8 : 0.31), x = x0 + (c ? c[0] : spread(n, i, 0.03, small ? 0.97 : 0.66)), w = (c ? c[1] : wide * (small ? 0.9 : 0.63) / n) * 0.5;
        const space = small ? 1e3 : line(x) - roof(x - w * 0.9, x + w * 0.9, base) - cell * 13, there = slow(`fits+ ${s.id}`, space > cell * 7 ? 1 : 0, 1.6);
        if (there < 0.03) return;
        if (s.step != null && Math.random() < 0.6) splash(x + (Math.random() - 0.5) * w * 1.4, line(x), 2, [spray, white, sun], 0.8);
        const lit = over === s.id, up = island(x, w, Math.min(most * (0.62 + 0.38 * hash(seed(s.id), 9)), space), line, s.id, { up: k * there, lit, edge: there > 0.9 && k < 0.97 ? (s.later ? "later" : "dots") : "" });
        if (!small || k < 0.5) sign(s.id, s.name, x, line(x) - (k > 0.6 ? up + cell * 2 : cell * 1.5), there, lit ? (paper ? "#c8500f" : sun) : s.have || s.step != null || s.chosen ? (paper ? "#12307a" : "#f4f4ee") : paper ? "#1a3bc4" : "#8fb0ff");
        touch.push([x - w, line(x) - most, x + w, line(x) + 40, s.later || s.step != null ? null : s.id]);
      });
    }
    if (close("mine") && want.photos) {
      mountain(left("mine") + (small ? wide * 0.07 : wide * 0.5), small ? wide * 0.86 : wide * 0.47, small ? wide * 0.62 : Math.min(base, page * 0.8) - 90, line);
      if (!small && !want.quiet) touch.push([wide * 0.5, base - page * 0.45, wide * 0.97, base + 20, "photos"]);
    }
    if (close("devices") && is.tunnel < 0.99) {
      const r = small ? wide * 0.24 : Math.min(page * 0.25, wide * 0.16), x = left("devices") + wide * (small ? 0.5 : 0.75), y = small ? line(wide * 0.5) - r * 1.02 : Math.max(r * 1.75, base - r * 0.75);
      gate(x, y, r, { open: 0.1 + 0.95 * is.tunnel, there: 1 - is.tunnel });
      if (!small && !want.tunnel) touch.push([x - r, y - r, x + r, y + r, want.quiet ? null : "gate"]);
    }

    // ---- The ship, after the gate
    const sea_at = line(is.x * wide);
    let r = small ? (place === "add" ? 0 : wide * (place === "home" || place === "door" || want.boat ? 0.31 : 0.21)) : Math.min(wide * 0.2, page * is.r, (sea_at - 88) / 1.52);
    if (place === "add" && wide < 1180) r = 0;
    if (place === "backups") r = mixed(r, small_ship, under);
    const gx = (small ? 0.5 : 0.7) * wide + left("door"), gr = small ? wide * 0.3 : Math.min(page * 0.33, wide * 0.2), gy = small ? sea_at - gr * 0.7 : page * 0.46;
    if (gx > -gr * 1.2) gate(gx, gy, gr, { open: 0.12 + 0.95 * is.open });
    const sx = is.x * wide + (1 - clamp(is.cam)) * wide * 1.1;
    if (r > 44 && is.x > -0.3 && is.x < 1.3 && base > -high * 0.2 && is.cam > 0.05) {
      const pitch = (line(sx + r * 0.5) - line(sx - r * 0.5)) / r * 0.3 + speed * 0.05 * (is.way > 0 ? 1 : -1);
      vessel(sx, sea_at - r * 0.15 + (1 - is.rise) * r * 1.15, r, { turn: turn_of() - is.turn * 1.75, pitch, hurt: is.hurt, alpha: is.sure, oars: true, line: under > 0.3 ? null : line, state: under > 0.3 ? null : want.downloads });
      if (speed > 0.25) splash(sx + r * (is.way > 0 ? 0.95 : -0.95), sea_at, 2, [white, spray], 0.55);
      [is.sx, is.sy, is.size] = [sx, sea_at, r];
    }
    // Under the water, how it was: one ship for each night that is kept.
    const names = [], kept = want.nights.length;
    if (kept && under > 0.03) {
      const cx = (small ? 0.5 : 0.71) * wide;
      for (let n = kept - 1; n >= 0; n--) {
        const Y = is.b * high - down + (n + 1) * jump - small_ship * 0.08, q = Math.abs(n - is.night), focus = Math.max(0, 1 - q);
        if (Y < -small_ship || Y > high + small_ship * 1.6) continue;
        vessel(cx + Math.sin(t * 0.4 + n * 1.3) * small_ship * 0.05 + (n % 2 ? -1 : 1) * small_ship * 0.12 * Math.min(1, q), Y, small_ship * (1 - 0.1 * Math.min(1, q)), { turn: -0.72 + mouse.a * 0.3, shift: n * 2, there: under * mixed(0.8, 1, focus), step: focus > 0.4 ? (small ? 2 : 1) : small ? 6 : 3, tint: focus > 0.45 ? null : 8, dim: focus > 0.45 ? (n ? 1 : 0.8) : 0.42 });
        if (place !== "backups" || under < 0.75) continue;
        if (q < 1.4 && !small && Y - small_ship * 0.4 > Math.max(90, base + 20)) names.push([want.nights[n], cx + small_ship * 1.45, Y - small_ship * 0.4, focus > 0.5 ? sun : "#8b93ab"]);
        touch.push([cx - small_ship, Y - small_ship * 1.4, cx + small_ship, Y + small_ship * 0.3, `night ${n}`]);
      }
      if (!small && under > 0.75 && place === "backups" && is.night < 0.4 && base > 120) names.push([want.guides.now, cx + small_ship * 1.45, base - small_ship * 0.55, "#f3f4ef"]);
      if (want.copying) for (let q = 0; q < 40; q++) { const h = hash(q, 3); put(full(q % 3 ? spray : sun), snap(cx + (h - 0.5) * small_ship * 1.6), snap(is.b * high + jump * ((t * 1.2 + h) % 1))); }
    }

    // ---- The sea
    const foams = (X, h) => {
      if (!is.sx || under > 0.3 || is.x > 1.2) return 0;
      const u = (X - is.sx) / is.size, p = (c, w, f) => Math.exp(-(((u - c - Math.sin(t * 1.1 + c * 3) * 0.03) / w) ** 2)) * f, f = p(1, 0.17, 1) + p(-1.02, 0.3, 0.9);
      return f * Math.exp(-h / (cell * (1.2 + 1.6 * f)));
    };
    const bands = (x, y0, y, flow) => 0.5 + 0.5 * Math.sin((y - y0) / cell * 1.15 + Math.sin(x * 0.011 + t * 0.5) * 1.6 + flow * 1.2);
    const mirror = [, "#c3cdea", "#c2563f", null, "#6a7284", "#7f8fd0"], middle = wide * (small ? 0.5 : 0.71);
    for (let i = 0; i < cols; i++) {
      if (dry(i)) continue;
      const x = i * cell, y0 = line(x + cell / 2), X = x + cam * 0.85, side = under > 0.02 && !small ? mixed(1, smooth((x / wide - (kept ? 0.36 : 0.475)) / 0.16), under) : 1, end = under > 0.05 ? high : y0 + deep * 1.25;
      for (let j = Math.max(0, Math.floor(y0 / cell)); j * cell < end && j < rows; j++) {
        const y = j * cell, d = (y - y0) / deep;
        if (d < 0) continue;
        const flow = Math.sin(X * 0.019 - t * 1.5 + Math.sin(y * 0.03 + t * 0.4) * 1.5) * 0.5 + Math.sin(X * 0.008 + y * 0.045 - t * 0.7) * 0.5;
        let thick = 1.14 - d * 0.98 + flow * 0.1;
        if (under > 0.05) {
          const p = d > 0.32 ? 0.13 + 0.09 * Math.sin(X * 0.012 + y * 0.004 - t * 0.25) * Math.max(0, 1 - d * 0.12) : thick;
          thick = d > 0.32 ? mixed(d < 1.2 ? 1.14 - d : 0, p, under) : mixed(thick, Math.min(thick, p), under);
        }
        if (thick * side <= 0.03 || room(x, y, cell * 2.4) < 1) continue;
        if (under > 0.05 && d > 0.3 && (y < 72 || (kept && depth[j * cols + i] > -9 && Math.abs(x - middle) < small_ship * 1.25))) continue;
        const run = Math.max(0, Math.sin(X * 0.0062 * (1440 / wide) - t + d * 1.2)) ** 16, crest = y - y0 < cell, w = clamp(thick * side), band = bands(X, y0, y, flow), lit = run * (0.45 + 0.55 * band);
        let k = w * (1 - 0.55 * (1 - band) * clamp(d * 5)) + run * 0.35 * w, c = water[1];
        if (under > 0.05 && d > 0.32) k = mixed(k, 0.4 + 0.16 * Math.sin(X * 0.012 + y * 0.02 - t * 0.4) + 0.06 * flow - 0.05 * clamp(d * 0.3), under) * side;
        const around = shade[i] === 1 || shade[i] === 2 ? foams(x, y - y0) : 0, touches = crest && shade[i] && under < 0.3;
        if (around > 0.3 || touches) { c = water[4]; k = touches ? 1 : 0.55 + 0.45 * around; }
        else if (crest) { c = run > 0.35 ? water[4] : water[3]; k = side; }
        else if (lit > 0.45 && d < 0.6) { c = lit > 0.88 && d < 0.22 ? water[4] : lit > 0.7 ? water[3] : water[2]; k = Math.max(k, (0.35 + 0.5 * lit) * (1 - d * 0.7)) * Math.min(1, w + 0.15); }
        else if (shade[i] && under < 0.3) {
          // What stands above, trembling on the water.
          const q = (y - y0) / Math.max(1, tall[i]);
          if (q < 1 && Math.sin(y * 0.16 - t * 2.6 + Math.sin(x * 0.05 + t) * 1.4) > q * 1.7 - 0.45) { c = paper ? water[2] : mirror[shade[i]] ?? own[i]; k = (0.88 - 0.5 * q) * Math.min(1, w + 0.25); }
        }
        const s = Math.round(clamp(k) * 10);
        if (s > 0) put(square(paper && c === water[4] ? water[3] : c, s), x, y);
      }
    }
    for (const [text, x, y, c] of names) {
      g.font = '600 18px "Host Grotesk", system-ui, sans-serif';
      g.textAlign = "left";
      g.textBaseline = "alphabetic";
      g.fillStyle = `rgb(${ground})`;
      const w = g.measureText(text).width;
      g.fillRect(x - 10, y - 20, w + 20, 29);
      g.fillStyle = paper ? "#1335c4" : c;
      g.fillText(text, x, y);
    }
    guide(line);
    rain(dt, line);
    is.line = line;
  }
  function rain(dt, line) {
    for (const p of drops) {
      p.t -= dt; p.vy += 560 * dt; p.x += p.vx * dt; p.y += p.vy * dt;
      if (p.t > 0 && p.y < line(p.x) + cell * 2 && room(p.x, p.y, cell * 2) >= 1) put(p.t < 0.25 ? point(p.c) : full(p.c), snap(p.x), snap(p.y));
    }
    for (let i = drops.length; i--;) if (drops[i].t <= 0) drops.splice(i, 1);
  }

  // ---- What is being sent comes out of the water as it arrives: `data-on` is how much of it is here, from 0 to 1.
  function rise(e, line) {
    const { all, end } = cells(e.dataset.rise), n = 22, k = clamp(+e.dataset.on || 0), X0 = snap(wide - Math.max(40, wide * 0.05)) - n * cell, at = line(X0 + n * cell / 2), top = snap(at - n * cell * end / 16 * k);
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const c = all[Math.floor((j + 0.5) * 16 / n) * 16 + Math.floor((i + 0.5) * 16 / n)], X = X0 + i * cell, Y = top + j * cell;
      if (c && Y < at) written(c, X, Y, 0.5);
      else if (c) { g.fillStyle = `rgb(${ground})`; g.fillRect(X, Y, cell, cell); put(square(c, 6), X, Y); }
    }
  }

  // ---- What one takes away from home. Until it gets in, it is of the sea; then it is written, and it carries the ship.
  function gadget(e, line, still) {
    const r = e.getBoundingClientRect(), phone = e.dataset.device === "phone", W = Math.round(r.width / cell), H = Math.round(r.height / cell), X0 = snap(r.left), at = line((r.left + r.right) / 2), foot = r.bottom < at - cell * 3 ? r.bottom : at, Y0 = snap(e.dataset.on === "water" ? foot - H * cell + cell : r.top);
    if (W < 4 || r.bottom < -40 || r.top > high + 40) return;
    const mine = "mine" in e.dataset, was = made_mine.get(e.dataset.device) ?? (mine && !still ? 0 : +mine), so = still ? +mine : was + clamp(mine - was, -eased, eased * 0.8);
    made_mine.set(e.dataset.device, so);
    // Where its glass is, in cells, and what is under a laptop.
    const lid = phone ? H : Math.round(H * 0.84), in_x = phone ? 0 : Math.round(W * 0.085), rim = Math.max(1, Math.round((phone ? 0.09 : 0.045) * W)), up = Math.max(1, Math.round((phone ? 0.08 : 0.07) * H)), low = lid - Math.max(1, Math.round((phone ? 0.12 : 0.07) * H)), left = in_x + rim, right = W - in_x - rim, level = up + (low - up) * 0.66, middle = W / 2;
    const [body, base, dark] = paper ? ["#a3a9ba", "#878ea3", "#4c5470"] : ["#e9ebf2", "#c4cadb", "#7d86a6"];
    for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) {
      const X = X0 + i * cell, Y = Y0 + j * cell, glass = i >= left && i < right && j >= up && j < low, on = hash(i + 7, j) < so;
      if (e.dataset.on === "water" && Y > line(X) + cell) continue;
      let c = body;
      if (j >= lid) { const a = in_x * (1 - (j - lid) / Math.max(1, H - lid - 2)); if (i < a || i >= W - a) continue; c = Math.abs(i - middle + 0.5) < W * 0.1 && j === lid + Math.floor((H - lid) / 2) ? dark : base; }
      else if (glass) c = !on ? (paper ? "#b9c0d8" : "#34407a") : j > level + 1 ? "#2f5cff" : j > level ? "#f4fbff" : "#0c1a4c";
      else if (i < in_x || i >= W - in_x || ((i === in_x || i === W - in_x - 1) && (j === 0 || (phone && j === H - 1)))) continue;
      else if (phone && j === H - Math.ceil((H - low) / 2) && Math.abs(i - middle + 0.5) < W * 0.14) c = dark;
      if (!on) { put(square(c, glass ? 5 : 9), X, Y); continue; }
      if (glass && "broken" in e.dataset && hash(i, j + 31) < 0.3) continue;
      written(c, X, Y);
    }
    if (so < 1) return;
    const k = Math.min((right - left) * cell / 2.5, (low - up) * cell / 2.3);
    rooms = [];
    vessel(X0 + middle * cell, Y0 + level * cell + cell - k * 0.12, k, { turn: turn_of(), there: "broken" in e.dataset ? 0.62 : 1 });
  }
  const made_mine = new Map();
  // One buoy for each step. The ones that were passed have their light on, also in the water.
  function buoy(e, line) {
    const r = e.getBoundingClientRect(), u = r.width / 7, x = r.left, y = line(r.left + r.width / 2) + 5 - 11 * u, on = "lit" in e.dataset;
    const part = (c, a, b, w, h) => { g.fillStyle = c; g.fillRect(x + a * u, y + b * u, w * u - 0.5, h * u - 0.5); };
    if (on) for (let j = 0; j < 9; j++) for (let i = -2; i < 3; i++) if (hash(i + Math.round(x), j + Math.floor(now * 1.5)) > 0.35 + j * 0.05 && Math.abs(i) < 2 - j * 0.15) { g.fillStyle = `rgba(255, 226, 140, ${0.85 - j * 0.085})`; g.fillRect(x + r.width / 2 + i * 6 - 3, y + 11 * u + 2 + j * 6, 5.4 - j * 0.45, 5.4 - j * 0.45); }
    const off = paper ? ["#8791b5", "#a3abc8"] : ["#33406e", "#26315c"];
    [[2.5, 0, 2, 2, "#fff3b8", 0], [3, 2, 1, 2, "#b9c0d4", 0], [2, 4, 3, 2, "#ff6a4d", 1], [1, 6, 5, 2, "#f4f4ee", 0], [0, 8, 7, 3, "#ff6a4d", 1]].forEach(([a, b, w, h, c, q]) => part(on ? (paper && !q ? "#5b6480" : c) : off[q], a, b, w, h));
  }
  // What one writes to somebody: a roll, with its two rods.
  function roll(e) {
    const r = e.getBoundingClientRect(), i0 = Math.round(r.left / cell), i1 = Math.round(r.right / cell), j0 = Math.round(r.top / cell), j1 = Math.round(r.bottom / cell);
    for (let j = j0 - 1; j < j1 + 1; j++) for (let i = i0 - 1; i < i1 + 1; i++) {
      const rod = j < j0 + 2 || j >= j1 - 2;
      if (!rod && (i < i0 || i >= i1)) continue;
      written(!rod ? "#e9d29a" : i < i0 + 1 || i >= i1 - 1 ? "#8a5a1e" : "#c98f3a", i * cell, j * cell);
    }
  }

  // ---- The files, and what is for away from home. The page says where: `data-sea` is where the water begins,
  // `data-thing` a place for something written, as large as that place, and `data-boat` the one of the ship.
  // What is broken comes back to squares. `data-buoy`, `data-device` and `data-roll` are the three above.
  const born = new WeakMap(), seen = (e) => e.getClientRects().length;
  function afloat(dt) {
    const t = now, still = resting(), edge = [...document.querySelectorAll("[data-sea]")].find(seen), to = edge ? edge.getBoundingClientRect().top : high, deep = edge?.dataset.sea === "deep";
    // The water comes from where it was.
    is.lift = still ? 0 : (is.lift ?? clamp((is.base ?? to) - to, -high, high)) * Math.exp(-dt * 4);
    const base = to + is.lift, line = (X) => base + Math.sin(X * 0.0075 + t * 0.55) * 7 + Math.sin(X * 0.021 + 1.3 - t * 0.7) * 3;
    wipe();
    shade.fill(0);
    touch = [];
    if (edge && "stars" in edge.dataset) for (let i = 0; i < 60; i++) {
      const X = hash(i, 7) * wide, Y = 90 + hash(i, 8) * (Math.min(base, high) - 90);
      if (Y > 80 && Y < base - 150 && room(X, Y, 24) >= 1) put(point(hash(i, 4) > 0.8 && Math.sin(t * 1.5 + i) > -0.6 ? (paper ? "#6f86c4" : spray) : paper ? "#a9b4d2" : "#3a4468"), snap(X), snap(Y));
    }
    const far = deep ? Math.max(high, 700) : Math.max(60, high - to) * 1.05, glare = wide * (0.62 + 0.24 * Math.sin(t * 0.09));
    for (let i = 0; i < cols; i++) {
      const X = i * cell, y0 = line(X), j0 = Math.max(0, Math.ceil(y0 / cell));
      if (j0 >= rows) continue;
      // What goes under the water is not seen through it.
      g.fillStyle = `rgb(${ground})`;
      g.fillRect(X, j0 * cell, cell, high - j0 * cell);
      const bend = Math.sin(X * 0.006 + t * 0.12) * 2.6, a = X * 0.004 + t * 0.03, b = X * 0.006 + 3;
      for (let j = j0; j < rows; j++) {
        const Y = j * cell, y = Y - y0, d = clamp(y / far);
        if (y < cell) { put(square(water[hash(i >> 1, 3) > 0.25 ? 4 : 3], 10), X, Y); continue; }
        const w = Math.sin(y * 0.09 + bend + noise(a, y * 0.02) * 7 - t * 0.35), l = noise(b, y * 0.022 + t * 0.05), lit = Math.max(0, 1 - Math.hypot((X - glare + y * 1.4) / 150, (y - 30) / 46));
        const k = clamp(0.52 + w * 0.34 + (l - 0.5) * 0.5 - d * 0.62 + (y < cell * 3 ? 0.35 : 0) + lit * 0.7, 0.1);
        const c = lit * k > 0.45 ? (paper ? water[3] : water[4]) : k > 0.86 ? water[3] : k > 0.6 ? water[2] : k > 0.36 ? water[1] : water[0];
        put(square(c, Math.max(1, Math.round((0.22 + k * 0.68) * (1 - d * 0.35) * 10))), X, Y);
      }
    }
    if (place === "trip") {
      const all = (name) => [...document.querySelectorAll(`[data-${name}]`)].filter(seen);
      for (const e of all("roll")) roll(e);
      for (const e of all("device")) gadget(e, line, still);
      for (const e of all("buoy")) buoy(e, line);
    }
    const ship_at = [...document.querySelectorAll("[data-boat]")].find(seen)?.getBoundingClientRect();
    if (ship_at && ship_at.bottom > -40 && base > -60) {
      const r = ship_at.width / 2.5, to = (ship_at.left + ship_at.right) / 2;
      // Between two steps it sails.
      if (place === "trip") is.sail = still || is.sail == null ? to : is.sail + clamp((to - is.sail) * 2.2 * dt, -wide * dt * 0.4, wide * dt * 0.4);
      const cx = place === "trip" ? is.sail : to;
      if (Math.abs(to - cx) > 12) splash(cx + r * Math.sign(to - cx) * 0.9, line(cx), 1, [white, spray], 0.5);
      rooms = place === "trip" ? [] : rooms.filter((q) => q[0] > ship_at.right);
      vessel(cx, line(cx) - r * 0.15, r, { line, oars: true, turn: turn_of(), state: want.downloads });
    }
    for (const e of document.querySelectorAll("[data-thing]")) {
      const r = e.getBoundingClientRect();
      if (!r.width || r.bottom < -40 || r.top > high + 40) continue;
      if (!born.has(e)) born.set(e, t);
      const { all, end } = cells(e.dataset.thing), n = Math.max(8, Math.round(r.width / cell)), broken = +e.dataset.broken || 0, there = still ? 1 : clamp((t - born.get(e)) / 0.45);
      const floats = broken > 0, s = r.left * 0.02 + r.top * 0.003, X0 = snap(r.left + (floats ? Math.sin(t * 0.5 + s) * cell * 1.4 : 0)), Y0 = snap(r.top + (floats ? Math.sin(t * 0.8 + s) * cell * 1.2 : (1 - end / 16) * n * cell)), lean = floats ? Math.sin(t * 0.4 + s * 3) * 0.09 : 0;
      for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
        const c = all[Math.floor((j + 0.5) * 16 / n) * 16 + Math.floor((i + 0.5) * 16 / n)];
        if (!c || (there < 1 && hash(i + 5, j) > there)) continue;
        const X = X0 + (i + Math.round((n / 2 - j) * lean)) * cell, Y = Y0 + (j + Math.round((i - n / 2) * lean)) * cell;
        if (hash(i, j + 31) >= broken) { written(c, X, Y, 0.42); continue; }
        // Some of what comes loose goes with the water, and the rest is not there any more.
        if (hash(i + 3, j) > 0.45) put(square(c, 4 + Math.round(hash(j, i) * 4)), X + (hash(i, j) - 0.5) * 60 * broken + Math.sin(t + i) * 3, Y + (hash(j, i + 9) - 0.5) * 50 * broken + Math.sin(t * 0.7 + j) * 3);
      }
    }
    if (matchMedia("(min-width: 56.3125em)").matches) for (const e of document.querySelectorAll("[data-rise]")) if (seen(e.parentElement)) rise(e, line);
    rain(dt, line);
    is.base = base;
    is.line = line;
  }

  // ---- In Classic the same ship and the same water fit in a strip
  function strip(dt) {
    const narrow = wide < 700, base = high * (narrow ? 0.9 : 0.84), x0 = narrow ? 0 : wide * 0.34, r = narrow ? Math.min(high * 0.56, wide * 0.3) : Math.min(high * 0.5, wide * 0.2), x1 = wide * (narrow ? 0.5 : 0.74);
    const line = (X) => base + Math.sin(X * 0.02 - now * 0.8) * 3 + Math.sin(X * 0.047 + now * 0.6) * 1.5;
    rooms = [];
    touch = [];
    shade.fill(0);
    is.hurt = resting() ? want.hurt : is.hurt + clamp(want.hurt - is.hurt, -dt * 0.45, dt * 0.9);
    is.sure = want.known ? 1 : 0.45;
    wipe();
    for (let i = 0; i < 40; i++) put(point(hash(i, 4) > 0.8 && Math.sin(now * 1.5 + i) > -0.6 ? spray : "#46568c"), snap(x0 + hash(i, 1) * (wide - x0)), snap(hash(i, 2) * base * 0.92));
    vessel(x1, base - r * 0.08, r, { line, hurt: is.hurt, alpha: is.sure, oars: true, state: want.downloads });
    for (let i = Math.floor(x0 / cell); i < cols; i++) {
      const x = i * cell, y0 = line(x), edge = narrow ? 1 : smooth((x - x0) / (wide * 0.16));
      for (let j = Math.floor(y0 / cell); j < rows; j++) {
        const y = j * cell, d = (y - y0) / (high - base);
        if (shade[i] && y - y0 > cell && Math.sin(y * 0.3 - now * 2.6) > 0.2 && hash(i, j) > 0.4) { put(square(shade[i] === 1 ? "#8ea6e6" : "#7a89b8"), x, y); continue; }
        if (y - y0 < cell) { put(square(water[shade[i] ? 4 : 3], Math.max(2, Math.round(edge * 10))), x, y); continue; }
        const band = 0.5 + 0.5 * Math.sin((y - y0) / cell * 1.15 + Math.sin(x * 0.02 + now * 0.5) * 1.6), q = Math.round(clamp((1.1 - d * 0.7) * (0.45 + 0.55 * band) * edge) * 10);
        if (q > 0) put(square(water[band > 0.93 && d < 0.35 ? 2 : 1], q), x, y);
      }
    }
  }

  function frame(at) {
    asked = 0;
    if (document.hidden || !canvas.isConnected) { before = ticked = 0; return; }
    // A slow device gets bigger cells, never a jerky sea.
    pace += (Math.min(0.05, ticked ? (at - ticked) / 1000 : 0.016) - pace) * 0.04;
    ticked = at;
    // Waves need no more than 30 pictures a second. A journey and the pointer have them all.
    if (before && at - before < 30 && !(is.on < 1 || at - stirred < 400) && !resting()) return again();
    const still = resting(), dt = before ? Math.min(0.05, (at - before) / 1000) : 0.016;
    before = at;
    if (!still && at > 4000 && pace > 0.032 && slowness < 1.5) { slowness += 0.25; pace = 0.016; }
    if (!size()) { if (!still) again(); return; }
    eased = dt;
    // Nobody knows how it is: it does not move either.
    if (!still && want.known) now += dt * (look.motion === "calm" ? 0.4 : 1);
    if (stage) { if (still || measured > 10) measure(); if (beside[place]) { measured++; afloat(dt); } else draw(dt); } else strip(dt);
    // A still one is drawn again only when something changes.
    if (!still) again();
  }
  const again = () => { asked ||= requestAnimationFrame(frame); };
  // What is written has moved.
  const moved = () => { measured = 99; again(); };
  for (const what of ["visibilitychange", "resize"]) addEventListener(what, again);
  new ResizeObserver(moved).observe(canvas);
  // A sea that is still is drawn again when the places of the files change or are scrolled.
  const still_files = () => { if (beside[place] && resting()) moved(); };
  addEventListener("scroll", still_files, { passive: true });
  new MutationObserver(still_files).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "data-mode", "data-on", "data-device"] });
  document.addEventListener("animationend", moved);
  document.addEventListener("toggle", moved, true);
  Promise.all([document.fonts?.load('700 16px "JetBrains Mono"'), document.fonts?.ready]).catch(() => {}).then(() => { tiles = {}; if (look.sail === "letter") ship = null; moved(); });
  // The drawing can be touched too. What is touched has a button in the page that does the same.
  const what = (e) => {
    if (!stage || is.on < 1 || !canvas.isConnected || e.target.closest?.(busy)) return null;
    const b = canvas.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    return touch.find((z) => x > z[0] && y > z[1] && x < z[2] && y < z[3])?.[4] ?? null;
  };
  const point_at = (id, hand) => {
    if (id === over && hand === was) return;
    [over, was] = [id, hand];
    document.body.classList.toggle("hand", hand);
    for (const e of document.querySelectorAll(".foot [data-id]")) e.classList.toggle("lit", hand && e.dataset.id === id);
    if (resting()) again();
  };
  document.addEventListener("pointermove", (e) => {
    if (!canvas.isConnected) return;
    stirred = e.timeStamp;
    [mouse.x, mouse.y, mouse.to_x, mouse.to_y] = [e.clientX, e.clientY, e.clientX / innerWidth - 0.5, e.clientY / innerHeight - 0.5];
    const id = what(e);
    point_at(id ?? e.target.closest?.(".foot [data-id]")?.dataset.id ?? null, id != null);
  });
  document.addEventListener("click", (e) => {
    const id = what(e);
    if (id != null) return pick(place, id);
    if (!stage || !canvas.isConnected || is.on < 1 || !is.line || e.target.closest?.(busy)) return;
    const b = canvas.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    if (y > is.line(x) - cell * 3) splash(x, Math.max(y, is.line(x)), 14, [water[2], water[3], water[4]], 0.7);
  });
  return {
    canvas,
    // The strip of Classic is always black.
    wear(now_look) {
      const modern = now_look.style === "modern";
      if (now_look.sail !== look.sail || now_look.server !== look.server) ship = null;
      look = now_look;
      paper = modern && now_look.ground === "paper";
      ground = rgb(grounds[modern ? now_look.ground : "black"]);
      [water, land, high_light] = seas[now_look.tone];
      stone = {};
      if (paper) water = [between(ground, rgb(water[1]), 0.34), ...water.slice(1, 4), "#d9e4ff"];
      inks = [...made.map((c, i) => (i === 1 ? rgb(hulls[now_look.hull][0]) : i === 3 ? rgb(hulls[now_look.hull][1]) : c)), [90, 130, 255], ...patched(want.downloads)];
      tiles = {};
      moved();
    },
    tell(news) {
      const company = want.downloads?.company;
      want = { ...want, ...news };
      // Boards of another colour.
      if (want.downloads?.company !== company) { inks = [...inks.slice(0, 9), ...patched(want.downloads)]; tiles = {}; }
      moved();
    },
    // `travel`: the camera goes there. Without it, one is there already.
    at(name, travel = false) {
      const to = placed(name);
      if (beside[to] && to !== place) {
        place = to;
        is.cam = order.indexOf(beside[to]);
        is.on = 1;
        is.lift = null;
        point_at(null, false);
      } else if (to !== place) {
        const n = Math.abs(order.indexOf(to) - is.cam);
        is.way = order.indexOf(to) >= is.cam ? 1 : -1;
        is.from = travel ? { cam: is.cam, x: is.x > 1.2 || is.x < -0.2 ? (is.way > 0 ? -0.35 : 1.4) : is.x, b: is.b, r: is.r, d: is.d } : null;
        is.on = travel ? 0 : 1;
        is.long = 1.15 + 0.17 * Math.min(5, n);
        if (!travel) is.open = to === "door" ? 0 : 1;
        is.level = null;
        place = to;
        noted = "";
        point_at(null, false);
      }
      moved();
    },
  };
}
