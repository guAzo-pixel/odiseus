// What Odiseus talks about, drawn. Each thing says how wide it is for its height, how high for the others, and the
// colour and the light of each of its places: `u` and `v` go from 0 to 1, and `w` and `h` are its cells.
const of = (hex, light = 0.8) => [[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)), light];
const near = (a, b, by) => Math.abs(a - b) < by;
const box = (u, v, r, x0, y0, x1, y1) => {
  const x = Math.max(x0 + r - u, 0, u - x1 + r), y = Math.max(y0 + r - v, 0, v - y1 + r);
  return u >= x0 && u <= x1 && v >= y0 && v <= y1 && x * x + y * y <= r * r;
};
const edge = (inside, colour = '#f6f6ee') => (u, v, w, h) => {
  const a = 1.6 / w, b = 1.6 / h;
  return u < a || u > 1 - a || v < b || v > 1 - b ? of(colour, 0.92) : inside((u - a) / (1 - 2 * a), (v - b) / (1 - 2 * b));
};

// The symbol is always the little ship, with whole cells. When it does not fit, it is left out.
const symbol = ['.......0........', '...111111111....', '...222222222....', '...222333222....', '44.223222322....', '4..223232322....', '4..223222322..44',
  '4..222333222...4', '44.222222222..44', '.4.333333333.44.', '.44....0....442.', '.44444444444422.', '..2222222222222.', '...1111111111111'];
const symbolInks = ['#969caa', '#ffd83d', '#f3f4ef', '#3f6bff', '#ff6a4d'];
function logo(u, v, w, h, wide, high, y0 = 0.5) {
  const k = Math.floor(Math.min(w * wide / 16, h * high / 14));
  if (k < 1) return null;
  const c = symbol[Math.floor((Math.floor(v * h) - Math.round(h * y0 - 7 * k)) / k)]?.[Math.floor((Math.floor(u * w) - Math.round(w / 2 - 8 * k)) / k)];
  return c >= '0' ? of(symbolInks[c], 0.95) : null;
}

const all = {
  photo: { wide: 1.3, high: 0.86, draw: edge((u, v) => {
    if (Math.hypot((u - 0.62) * 1.25, v - 0.42) < 0.15) return of('#ffd83d', 1);
    if (v > 0.78 + 0.05 * Math.sin(u * 7)) return of('#f0c98a', 0.85);
    if (v > 0.56) return Math.sin(v * 70 + u * 16) > 0.72 || near(u, 0.62, 0.1) && Math.sin(v * 60) > 0 ? of('#ffb45c', 0.95) : of('#2b57d8', 0.75);
    return of(v < 0.2 ? '#7a3fb5' : v < 0.4 ? '#b45a96' : '#ec7f68');
  }) },
  film: { wide: 0.68, high: 1.04, draw: edge((u, v) => {
    const x = (u - 0.5) * 0.68, d = Math.hypot(x, v - 0.4);
    if (Math.abs(v - 0.42 + x * 0.35) < 0.016 && Math.abs(x) < 0.31 && (d > 0.21 || v > 0.4)) return of('#ffd83d', 1);
    if (d < 0.21) return of(Math.sin(v * 44 + x * 8) > 0.35 ? '#c9412c' : '#ff7a4d', Math.min(1, Math.max(0.45, 0.95 - (x + 0.1) * 1.4)));
    return v > 0.78 ? of(v > 0.8 + 0.05 * Math.sin(u * 9) ? '#8a3f9e' : '#b54fb0', 0.75) : of('#3a2fa0', 0.55 + 0.3 * v);
  }) },
  files: { wide: 1.3, high: 0.84, draw: (u, v) => {
    if (v < 0.17) return u > 0.04 && u < 0.42 ? of('#45a4dc', 0.75) : null;
    if (v < 0.26 && u > 0.08 && u < 0.92) return of('#f6f6ee', 0.95);
    if (v < 0.24) return of('#2f9ad8', 0.6);
    const x = (u - 0.5) * 1.3, y = v - 0.62;
    return near(y, -x * 0.4, 0.045) && Math.abs(x) < 0.26 || Math.abs(x) < 0.05 && Math.abs(y) < 0.2 ? of('#f6f6ee', 1) : of('#2f9ad8', 0.7 + 0.25 * (1 - v));
  } },
  Computer: { wide: 1.5, high: 0.8, draw: (u, v, w, h) => {
    if (v > 0.9) return of('#c9cfdd', Math.sin(u * 90) > 0 ? 0.9 : 0.6);
    if (u < 0.07 || u > 0.93) return null;
    const x = (u - 0.07) / 0.86, y = v / 0.9;
    return x < 2 / w || x > 1 - 2 / w || y < 2 / h || y > 1 - 2 / h ? of('#e4e6ee', 0.9) : logo(u, v, w, h, 0.62, 0.7, 0.45) ?? of('#1f49d8', 0.55 + 0.25 * (1 - y));
  } },
  Phone: { wide: 0.52, high: 1, draw: (u, v, w, h) => {
    const a = 2.2 / w, b = 2.2 / h;
    if ((u < a * 0.6 || u > 1 - a * 0.6) && (v < b * 0.6 || v > 1 - b * 0.6)) return null;
    return u < a || u > 1 - a || v < b || v > 1 - b ? of('#e4e6ee', 0.9) : logo(u, v, w, h, 0.8, 0.8) ?? of('#1f49d8', 0.55 + 0.25 * (1 - v));
  } },
  Stick: { wide: 0.5, high: 0.95, draw: (u, v, w, h) => {
    if (v < 0.26) return !near(u, 0.5, 0.3) ? null : near(Math.abs(u - 0.5), 0.14, 0.06) && v > 0.07 && v < 0.15 ? of('#5b6aa8', 0.6) : of('#dfe3ee', 0.65 + 0.35 * (1 - v * 2));
    return box(u, v, 0.13, 0, 0.26, 1, 1) ? logo(u, v, w, h, 0.94, 0.6, 0.62) ?? of('#7a55dc', 0.58 + 0.35 * (1 - v)) : null;
  } },
  Cable: { wide: 0.62, high: 1, draw: (u, v) => {
    if (v > 0.55) return near(u, 0.5 + 0.1 * Math.sin((v - 0.55) * 9), 0.11) ? of('#ff8a5c', Math.sin(v * 70) > 0 ? 0.95 : 0.6) : null;
    if (v > 0.44) return near(u, 0.5, 0.27) ? of('#3f73ff', 0.7) : null;
    if (!box(u, v, 0.05, 0.06, 0, 0.94, 0.45)) return null;
    return v < 0.17 && v > 0.03 && u > 0.14 && u < 0.86 ? (Math.sin((u - 0.14) * 70) > -0.2 ? of('#ffd83d', 1) : of('#c98a20', 0.7)) : of('#9fd4f5', 0.6 + 0.35 * (1 - u));
  } },
  Memory: { wide: 2.1, high: 0.5, draw: (u, v) => {
    if (v > 0.84) return !near(u, 0.45, 0.02) && Math.sin(u * 150) > -0.3 ? of('#ffd83d', 0.95) : null;
    return v > 0.2 && v < 0.68 && u > 0.05 && u < 0.95 && (u * 6) % 1 > 0.18 && (u * 6) % 1 < 0.86 ? of('#5f7bd8', 0.65 + 0.2 * (1 - v)) : of('#2fb06f', 0.6 + 0.25 * (1 - v));
  } },
  disk: { wide: 1.05, high: 1, draw: edge((u, v) => {
    const x = (u - 0.5) * 1.05, y = v - 0.46, d = Math.hypot(x, y);
    if (d < 0.07) return of('#dfe3ee', 0.95);
    // The arm that reads it.
    if (near(x + y * 0.9, 0.62, 0.035) && y > 0.06 && y < 0.42 || Math.hypot(x - 0.24, y - 0.42) < 0.06) return of('#c9cfdd', 0.8);
    return d < 0.4 ? of(near(d, 0.27, 0.02) ? '#a9bcff' : '#8fa6ff', 0.62 + 0.35 * Math.max(0, Math.cos(2 * Math.atan2(y, x) + 1))) : of('#4d68d8', 0.4 + 0.25 * v);
  }, '#c9cfdd') },
};
for (const id in all) all[id].id = id;
export const things = all;
