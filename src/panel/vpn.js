// What each VPN is, drawn by us as the ship is made: something of the country of each one, in its
// colour. No logo, and nothing that looks like one (docs/specs/protected-downloads.md, R20).

// The boards that cover the ship, and their seams. Without a known company they are of plain wood.
export const colours = (company) => ({ proton: [[146, 112, 255], [98, 62, 226]], airvpn: [[120, 200, 255], [44, 118, 200]], mullvad: [[255, 214, 50], [70, 120, 255]] })[company] ?? [[150, 156, 170], [106, 112, 128]];

// The inks of the drawings: white, rock and its shade, the tower and its openings, yellow and blue.
const inks = { 4: [255, 255, 255], 10: [146, 112, 255], 11: [98, 62, 226], 12: [120, 200, 255], 13: [24, 62, 128], 14: [255, 214, 50], 15: [70, 120, 255] };
function skin(to, at, across, along, ink) {
  const h = 1e-3;
  for (let i = 0; i <= across; i++) for (let j = 0; j <= along; j++) {
    const u = i / across, v = j / along, a = at(u, v), b = at(u + h, v), c = at(u, v + h);
    const p = b.map((n, k) => n - a[k]), q = c.map((n, k) => n - a[k]);
    const x = p[1] * q[2] - p[2] * q[1], y = p[2] * q[0] - p[0] * q[2], z = p[0] * q[1] - p[1] * q[0], l = Math.hypot(x, y, z) || 1;
    to.push(...a, x / l, y / l, z / l, typeof ink === "function" ? ink(u, v) : ink);
  }
}
const pipe = (to, line, thick, n, ink, m = 12) => skin(to, (u, v) => {
  const p = line(u), d = line(u + 0.004), t = d.map((k, i) => k - p[i]), l = Math.hypot(...t) || 1, a = v * 2 * Math.PI, r = thick(u);
  const q = [t[1] / l, -t[0] / l, 0], f = Math.hypot(q[0], q[1]) || 1;
  return [p[0] + q[0] / f * Math.cos(a) * r, p[1] + q[1] / f * Math.cos(a) * r, p[2] + Math.sin(a) * r];
}, n, m, ink);
const ball = (to, x, y, z, r, ink, n = 22) => skin(to, (u, v) => { const a = u * 6.2832, b = (v - 0.5) * 3.1416; return [x + r * Math.cos(b) * Math.cos(a), y + r * Math.sin(b), z + r * Math.cos(b) * Math.sin(a)]; }, n, n, ink);
const lump = (to, x, y, z, a, b, c, ink, n = 60) => skin(to, (u, v) => { const p = u * 6.2832, q = (v - 0.5) * 3.1416; return [x + a * Math.cos(q) * Math.cos(p), y + b * Math.sin(q), z + c * Math.cos(q) * Math.sin(p)]; }, n, n, ink);
const things = {
  // Switzerland, in the purple of Proton.
  monte() {
    const p = [], peak = (x, z, a, b, h, w, k) => { const X = x - a, Z = z - b, t = Math.atan2(Z, X), d = Math.hypot(X, Z) / w * (1 + 0.2 * Math.cos(4 * t + k) + 0.1 * Math.cos(7 * t + k * 2)); return h * Math.max(0, 1 - d) ** 1.22; };
    const top = (x, z) => Math.max(peak(x, z, 0.08, 0, 1.75, 0.98, 0.5), peak(x, z, -0.55, 0.12, 0.92, 0.62, 1.7), peak(x, z, 0.66, 0.1, 0.7, 0.5, 0.2)) + 0.03 * Math.sin(x * 23 + z * 9) * Math.sin(z * 19 - x * 7);
    skin(p, (u, v) => { const x = (u * 2 - 1) * 1.12, z = (v * 2 - 1) * 0.85, h = top(x, z); return [x - 0.1 * Math.max(0, h - 0.9) ** 2, h - 0.86, z]; }, 260, 200, (u, v) => {
      const x = (u * 2 - 1) * 1.12, z = (v * 2 - 1) * 0.85, h = top(x, z), snow = 0.86 + 0.17 * Math.sin(x * 17 + z * 6) + 0.1 * Math.sin(x * 41);
      return h < 0.02 ? -1 : h > snow || (x < -0.3 && h > 0.62 + 0.1 * Math.sin(x * 30)) ? 4 : Math.sin(x * 9 - z * 13 + h * 5) > 0.35 ? 11 : 10;
    });
    const q = []; for (let i = 0; i < p.length; i += 7) if (p[i + 6] >= 0) q.push(...p.slice(i, i + 7)); return q;
  },
  // Italy, in the light blue of AirVPN.
  torre() {
    const p = [], n = 7, y0 = -0.95, H = 1.98 / n, tip = (a) => { const [c, s] = [Math.cos(0.16), Math.sin(0.16)]; for (let i = 0; i < a.length; i += 7) { let [x, y, , nx, ny] = [a[i], a[i + 1], 0, a[i + 3], a[i + 4]]; y -= y0; a[i] = x * c + y * s - 0.12; a[i + 1] = -x * s + y * c + y0; a[i + 3] = nx * c + ny * s; a[i + 4] = -nx * s + ny * c; } return a; };
    for (let k = 0; k < n; k++) {
      const r = k === n - 1 ? 0.27 : k === 0 ? 0.39 : 0.36, a = y0 + k * H, m = k === n - 1 ? 6 : 9;
      skin(p, (u, v) => { const t = u * 6.2832; return [r * Math.cos(t), a + H * 0.78 * v, r * Math.sin(t)]; }, 240, 26, (u, v) => { const w = Math.abs(((u * m) % 1) - 0.5); return (k === 0 ? w < 0.17 && v < 0.7 : w < 0.27 && v < 0.95 - w * w * 4) ? 13 : 12; });
      skin(p, (u, v) => { const t = u * 6.2832, R = r + 0.045; return [R * Math.cos(t), a + H * (0.8 + 0.2 * v), R * Math.sin(t)]; }, 240, 8, 4);
      skin(p, (u, v) => { const t = u * 6.2832, R = (r + 0.045) * v; return [R * Math.cos(t), a + H, R * Math.sin(t)]; }, 160, 30, 4);
    }
    return tip(p);
  },
  // Sweden, in the yellow and blue of Mullvad: the painted horse of Dalarna.
  caballo() {
    const p = [], Y = 14, B = 15, W = 4;
    lump(p, -0.03, 0.02, 0, 0.56, 0.33, 0.27, (u, v) => { const x = Math.cos((v - 0.5) * 3.1416) * Math.cos(u * 6.2832), y = Math.sin((v - 0.5) * 3.1416), e = Math.hypot(x * 1.25, y - 0.42); return e < 0.2 ? W : e < 0.42 ? B : e < 0.52 ? W : Math.abs(x - 0.66) < 0.055 ? B : Y; }, 130);
    for (const x of [-0.4, 0.33]) for (const z of [-0.14, 0.14]) pipe(p, (u) => [x + (x < 0 ? -0.05 : 0.04) * u, 0 - 0.92 * u, z], (u) => 0.165 - 0.055 * u + (u > 0.88 ? 0.02 : 0), 80, (u) => (u > 0.86 ? B : u > 0.76 ? W : Y), 26);
    pipe(p, (u) => [0.3 + 0.24 * u, 0.12 + 0.62 * u, 0], (u) => 0.27 - 0.1 * u, 90, (u, v) => (u > 0.36 && u < 0.46 ? B : u > 0.2 && u < 0.26 ? W : Y), 40);
    lump(p, 0.54, 0.74, 0, 0.19, 0.17, 0.15, Y);
    pipe(p, (u) => [0.55 + 0.37 * u, 0.76 - 0.24 * u, 0], (u) => 0.155 - 0.05 * u, 70, (u) => (u > 0.5 && u < 0.62 ? B : Y), 34);
    lump(p, 0.93, 0.51, 0, 0.09, 0.1, 0.1, Y, 40);
    for (const z of [-0.08, 0.08]) pipe(p, (u) => [0.47 - 0.03 * u, 0.84 + 0.2 * u, z], (u) => 0.06 * (1.05 - u), 30, B, 14);
    for (let k = 0; k < 9; k++) lump(p, 0.42 - 0.3 * (k / 8) ** 1.1, 0.88 - 0.62 * k / 8, 0, 0.1, 0.09, 0.1, k % 2 ? W : B, 26);
    lump(p, 0.63, 0.78, 0.135, 0.035, 0.035, 0.03, 13, 14);
    pipe(p, (u) => [-0.54 - 0.12 * Math.sin(u * 2.4), 0.16 - 0.46 * u, 0], (u) => 0.085 - 0.03 * u, 60, B, 18);
    return p;
  },
};

const letters = [".'·", "-:~", "=+;", "oc*", "xsz", "XZ%", "#&8", "@MB"];
const hash = (x, y) => { let h = (x * 374761393 + y * 668265263) | 0; h = Math.imul(h ^ (h >>> 13), 1274126177); return ((h ^ (h >>> 16)) >>> 0) / 4294967296; };
const made = {};

// One of the drawings in its canvas, floating on a little sea of squares. It turns a little, unless
// the panel rests. It stops by itself when its canvas is no longer in the page.
export function thing(canvas, id, resting = () => false) {
  const g = canvas.getContext("2d");
  if (!g) return;
  const points = (made[id] ??= new Float32Array(things[id]()));
  let last = 0, shown = false;
  const draw = (at) => {
    if (shown && !canvas.isConnected) return;
    shown ||= canvas.isConnected;
    requestAnimationFrame(draw);
    const still = resting(), wide = canvas.clientWidth, high = canvas.clientHeight;
    if (at - last < (still ? 500 : 60) || document.hidden || !wide) return;
    last = at;
    const dense = Math.min(2, devicePixelRatio || 1), cell = wide < 140 ? 3 : 4;
    if (canvas.width !== Math.round(wide * dense)) [canvas.width, canvas.height] = [Math.round(wide * dense), Math.round(high * dense)];
    g.setTransform(dense, 0, 0, dense, 0, 0);
    g.clearRect(0, 0, wide, high);
    const t = still ? 6 : at / 1000, cols = Math.ceil(wide / cell), rows = Math.ceil(high / cell), depth = new Float32Array(cols * rows).fill(-9), ink = new Int8Array(cols * rows), light = new Float32Array(cols * rows);
    const r = Math.min(high * 0.4, wide * 0.4), cx = wide / 2, level = high * 0.88, cy = level - r * 0.98, yaw = 0.42 + Math.sin(t * 0.45) * 0.35;
    const cs = Math.cos(yaw), sn = Math.sin(yaw), ct = Math.cos(0.12), st = Math.sin(0.12);
    const turn = (x, y, z) => { const a = x * cs + z * sn, b = -x * sn + z * cs; return [a, y * ct - b * st, y * st + b * ct]; };
    for (let i = 0; i < points.length; i += 7) {
      const [x, y, z] = turn(points[i], points[i + 1], points[i + 2]), k = r / (1 - z * 0.16), c = Math.floor((cx + x * k) / cell), l = Math.floor((cy - y * k) / cell), q = l * cols + c;
      if (c < 0 || l < 0 || c >= cols || l >= rows || z <= depth[q]) continue;
      let [nx, ny, nz] = turn(points[i + 3], points[i + 4], points[i + 5]);
      if (nz < 0) [nx, ny, nz] = [-nx, -ny, -nz];
      depth[q] = z;
      ink[q] = points[i + 6];
      light[q] = Math.max(0.16, 0.24 + 0.86 * (nx * 0.24 + ny * 0.42 + nz * 0.84));
    }
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.font = `700 ${cell * 1.1}px "JetBrains Mono", ui-monospace, monospace`;
    for (let l = 0; l < rows; l++) for (let c = 0; c < cols; c++) {
      const q = l * cols + c, x = c * cell, y = l * cell, wave = level + Math.sin(x * 0.05 - t * 1.2) * 2;
      if (y >= wave) {
        const d = (y - wave) / (high - wave), size = cell * (1 - d * 0.6);
        g.fillStyle = d < 0.2 ? "#7db8ff" : depth[q - cols * 3] > -9 ? "#2f63ff" : "#1a3bc4";
        g.fillRect(x + (cell - size) / 2, y + (cell - size) / 2, size - 0.9, size - 0.9);
      } else if (depth[q] > -9) {
        const v = Math.max(0, Math.min(7, Math.floor(light[q] * 7.6))), colour = `rgb(${inks[ink[q]]})`;
        g.globalAlpha = 0.46 + 0.12 * (v / 7);
        g.fillStyle = colour;
        g.fillRect(x, y, cell, cell);
        g.globalAlpha = 1;
        g.fillText(letters[Math.max(v, 2)][Math.floor(hash(c, l + (v << 4)) * 3)], x + cell / 2, y + cell * 0.55);
      }
    }
  };
  requestAnimationFrame(draw);
}
