// How the ship is made, and nothing else: to have another one, change this file.
// It gives points of a surface, seven numbers each: x y z, the direction that it faces, and its ink.
// The ship is some two units long, looks to the right (x) and floats at y = 0.
export const inks = [[226, 226, 216], [255, 106, 77], [244, 244, 238], [47, 92, 255], [255, 255, 255], [47, 92, 255], [150, 156, 170], [255, 216, 61]];
const wood = 0, rail = 1, sail = 2, band = 3, eye = 4, pupil = 5, rope = 6, gold = 7;
// The ones that never break: a ship keeps its sail.
export const whole = [sail, band, rope];

function skin(to, at, across, along, ink) {
  const h = 1e-3;
  for (let i = 0; i <= across; i++) for (let j = 0; j <= along; j++) {
    const u = i / across, v = j / along, a = at(u, v), b = at(u + h, v), c = at(u, v + h);
    const p = b.map((n, k) => n - a[k]), q = c.map((n, k) => n - a[k]);
    const x = p[1] * q[2] - p[2] * q[1], y = p[2] * q[0] - p[0] * q[2], z = p[0] * q[1] - p[1] * q[0], l = Math.hypot(x, y, z) || 1;
    to.push(...a, x / l, y / l, z / l, typeof ink === "function" ? ink(u, v) : ink);
  }
}
const half = (s) => 0.25 * Math.max(0, 1 - Math.abs(s) ** 2.6) ** 0.62 + 0.012;
const top = (s) => 0.05 + (s < 0 ? 0.5 : 0.34) * Math.abs(s) ** 4.5;
const keel = (s) => -0.27 + 0.3 * Math.abs(s) ** 3.4;
const hull = (s, q) => [s, keel(s) + (top(s) - keel(s)) * Math.abs(q) ** 1.7, half(s) * Math.sin(q * Math.PI / 2)];

// What the sail has on it, from its middle. A letter is given by who draws.
export const sails = {
  eye: (x, y) => { const e = Math.hypot(x, y); return e < 0.125 || (e > 0.225 && e < 0.325); },
  sun: (x, y) => { const e = Math.hypot(x, y), a = Math.atan2(y, x) / 2 / Math.PI * 8; return e < 0.15 || (e > 0.2 && e < 0.33 && Math.abs(a - Math.round(a)) < 0.2); },
  waves: (x, y) => Math.abs(y) < 0.3 && ((y * 4.6 + Math.sin(x * 11) * 0.3) % 1 + 1) % 1 < 0.42,
  stripes: (x) => Math.abs(Math.round(x / 0.3) * 0.3 - x) < 0.075,
  plain: () => false,
};

// The holes of a side that is open, and the boards that cover it: inks that who draws gives.
export const hole = 9, torn = 10, board = 11, seam = 12;

// `side`: "leak" when what one downloads shows where the home is, "patch" when a VPN covers it
// (docs/specs/protected-downloads.md, R18), and "patch0.33" while it is being covered. Without `furl` the sail is taken in.
export function points(on = sails.eye, furl = true, side = "") {
  const all = [];
  const tube = (line, thick, n, ink) => skin(all, (u, v) => {
    const p = line(u), d = line(u + 0.01), a = v * 2 * Math.PI, x = d[0] - p[0], y = d[1] - p[1], l = Math.hypot(x, y) || 1, r = thick(u);
    return [p[0] - y / l * Math.cos(a) * r, p[1] + x / l * Math.cos(a) * r, p[2] + Math.sin(a) * r];
  }, n, 12, ink);
  skin(all, (u, v) => hull(u * 2 - 1, v * 2 - 1), 230, 80, (u, v) => {
    const s = u * 2 - 1, q = Math.abs(v * 2 - 1), e = Math.hypot((s - 0.7) / 1.5, hull(s, q)[1] + 0.01);
    return e < 0.034 ? pupil : e < 0.082 ? eye : q > 0.93 ? rail : q > 0.8 && q < 0.86 ? gold : wood;
  });
  // What happened to it, on its near side.
  const done = side === "leak" ? 0 : +side.slice(5) || 1, limit = -0.36 + 0.78 * done;
  if (side) for (let i = 0; i < all.length; i += 7) {
    const x = all[i], y = all[i + 1], z = all[i + 2];
    if (z < 0.02) continue;
    const jag = 0.035 * Math.sin(y * 70) + 0.025 * Math.sin(y * 31 + 2), low = -0.17 + 0.03 * Math.sin(x * 38);
    if (x > limit) {
      if (x > -0.3 + jag && x < 0.36 - jag && y > low) all[i + 6] = Math.abs(((x + 0.3) / 0.165) % 1 - 0.5) > 0.41 && y < 0.01 + 0.03 * Math.sin(x * 50) ? torn : hole;
    } else if (x > -0.36 && done) {
      all[i + 6] = x < -0.32 || x > limit - 0.04 ? gold : Math.abs(((y + 0.27) / 0.085) % 1) < 0.2 ? seam : board;
    }
  }
  // The deck, the stern, the prow and its ram, the mast and its yard.
  skin(all, (u, v) => { const s = (u * 2 - 1) * 0.93; return [s, top(s) - 0.05, half(s) * (v * 2 - 1) * 0.95]; }, 100, 20, rope);
  tube((u) => { const a = u * 3.5; return [-1 + 0.02 * u + 0.13 * (1 - Math.cos(a)), 0.5 + 0.28 * Math.sin(a) + 0.1 * u, 0]; }, (u) => 0.05 * (1 - u * 0.6), 80, rail);
  tube((u) => [0.98 + 0.1 * Math.sin(u * 2.6), 0.34 + 0.3 * u, 0], (u) => 0.045 * (1 - u * 0.55), 45, rail);
  tube((u) => [0.9 + 0.34 * u, -0.09 + 0.02 * u, 0], (u) => 0.055 * (1 - u * 0.7), 45, gold);
  tube((u) => [0.02, 1.32 * u, 0], () => 0.018, 80, rope);
  skin(all, (u, v) => { const a = v * 2 * Math.PI; return [0.05 + 0.02 * Math.cos(a), 1.2 + 0.02 * Math.sin(a), (u * 2 - 1) * 0.68]; }, 100, 8, gold);
  // The sail, with its drawing.
  skin(all, (u, v) => {
    const a = u * 2 - 1;
    if (!furl) { const w = v * 2 * Math.PI, f = 0.075 + 0.018 * Math.cos(a * 15); return [0.05 + f * Math.cos(w), 1.13 + f * Math.sin(w), a * 0.62]; }
    return [0.06 + 0.27 * (1 - a * a * 0.8) * Math.sin(v * 2.75 + 0.15), 1.19 - 0.88 * v, a * (0.64 - 0.07 * Math.sin(v * 3.1))];
  }, 150, 130, (u, v) => {
    if (!furl) return Math.abs(Math.cos((u * 2 - 1) * 7.5)) < 0.22 ? gold : sail;
    return v > 0.93 || v < 0.05 || on((1 - u * 2) * 0.75, v - 0.48) ? band : sail;
  });
  return new Float32Array(all);
}

// What moves by itself: five oars a side, as x y z, ink and light. `step` is how many points each one has.
export function moving(t, step, put) {
  for (const side of [-1, 1]) for (let n = 0; n < 5; n++) {
    const x = -0.58 + n * 0.25, turn = t * 1.35 + n * 0.22, swing = Math.sin(turn) * 0.17, lift = Math.max(0, Math.cos(turn)) * 0.17;
    for (let q = 0; q <= step; q++) {
      const u = q / step;
      put(x + swing * u, -0.03 - (0.33 - lift) * u, side * (half(x) + 0.6 * u), u > 0.8 ? rail : gold, u > 0.8 ? 0.95 : 0.62);
    }
  }
}
