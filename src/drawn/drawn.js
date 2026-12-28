// Draws the pages of `src/letters.rs`, and says which key was pressed: it decides nothing, and it cannot erase
// anything. What a page means, and what each key does, is the same as in letters.
//
//   GET next?seen=N   waits for a page that is not N: {"n": 7, "lang": "es", "page": {...}}, `Page` as serde gives it
//   POST key          {"n": 7, "key": "Enter" | "Esc" | "Back" | "A"}: only counts while page 7 is on the screen
//
// With `#opening`, the first page comes after the opening of Odiseus. With `#quiet`, nothing moves.
import { things } from './things.js';
import { mix, water, within } from './water.js';

const $ = (it) => document.querySelector(it), root = document.documentElement, main = $('main'), names = $('.names'), told = $('.told');
const make = (tag, className = '', text = '') => Object.assign(document.createElement(tag), { className, textContent: text });
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches || location.hash.includes('quiet');
const sea = water($('canvas'));
const middle = 0.745;
let now = { n: -1, lang: 'es', page: null }, quiet = false, low = false, stale = true, clock = 0, there = new Map(), film = location.hash.includes('opening') ? { at: null, done: new Set() } : null;

// ---- The words. What is between `**` stands out, and nothing of it is read as HTML.
function said(text, tag = 'p', className = '') {
  const it = make(tag, className);
  text.split('**').forEach((piece, i) => it.append(i % 2 ? make('b', '', piece) : piece));
  return it;
}
function words(page) {
  const all = [said(page.title, 'h1')];
  let gap = false;
  for (const line of page.words) {
    if (line) all.push(said(line, 'p', gap ? 'gap' : ''));
    gap = !line;
  }
  if (page.percent != null) { const it = make('div', 'count', String(page.percent)); it.append(make('small', '', '%')); all.push(it); }
  if (page.write) {
    const [typed, word] = page.write, box = make('div', 'word');
    box.append(...[...word].map((c, i) => make('span', i < typed.length ? 'there' : i === typed.length ? 'here' : '', typed[i] ?? c)));
    all.push(box);
  }
  if (page.fields.length) {
    const box = make('div', 'fields');
    box.append(...page.fields.map(([name, text], i) => { const it = make('div', i === page.field ? 'here' : '', name); it.append(make('b', '', text)); return it; }));
    all.push(box);
  }
  if (page.options.length) {
    const box = make('div', `options${page.options.length > 4 ? ' many' : ''}`);
    box.append(...page.options.map((text, i) => {
      const it = make('button', page.chosen === i ? 'chosen' : '');
      if (page.options.length > 1) it.append(make('i', '', String(i + 1)));
      it.append(text);
      it.dataset.key = i + 1;
      // From the keyboard. The mouse is below.
      it.onclick = (event) => { if (!event.detail) press(it.dataset.key, event.timeStamp); };
      return it;
    }));
    all.push(box);
  }
  return all;
}
function code(rows) {
  const say = 'http://www.w3.org/2000/svg', svg = document.createElementNS(say, 'svg'), path = document.createElementNS(say, 'path');
  svg.setAttribute('viewBox', `0 0 ${rows.length} ${rows.length}`);
  path.setAttribute('d', rows.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : ''))).join(''));
  svg.append(path);
  return svg;
}

// Until when nothing that is pressed counts: a key pressed twice, or pressed before a new question was painted, must
// not answer it.
const READ = 600;
let unread = 0;

// The tide goes out when there is much to read, and only then the words get smaller.
function fit() {
  const { drawing } = now.page, foot = () => main.offsetTop + main.scrollHeight + innerHeight * 0.03;
  low = 'Code' in drawing;
  for (const size of [1, 0.88, 0.76, 0.66, 0.56]) {
    root.style.setProperty('--k', size);
    if (foot() < innerHeight * (low ? 0.84 : 0.66)) return;
    low = true;
    if (foot() < innerHeight * 0.84) return;
  }
}
function show(next) {
  const before = now.page, { page } = next, same = before && before.title === page.title && String(before.words) === String(page.words);
  // Where the keyboard was is kept while it is the same question.
  const at = [...main.querySelectorAll('button')].indexOf(document.activeElement);
  // All that can fail comes before the number changes: a key never counts for words that are not on the screen.
  const all = words(page), drawn = page.drawing.Code ? [code(page.drawing.Code)] : [];
  now = next;
  if (!same) {
    unread = Infinity;
    requestAnimationFrame(() => requestAnimationFrame(() => { unread = performance.now() + READ; }));
  }
  root.lang = next.lang;
  main.className = `${page.serious ? 'serious ' : ''}${same ? '' : 'enters'}`;
  main.replaceChildren(...all);
  $('.hint').textContent = page.hint;
  $('.code').replaceChildren(...drawn);
  names.replaceChildren();
  fit();
  if (same) main.querySelectorAll('button')[at]?.focus();
  stale = true;
}

// ---- What is out of the water with each page: the thing, where, how much of it, and its size
const gigas = (text) => { const n = parseFloat(text.replace(/\.(?=\d{3})/g, '').replace(',', '.')) || 0; return /T/i.test(text) ? n * 1000 : n; };
function scene({ drawing, percent }, t) {
  const [kind, value] = Object.entries(drawing)[0], x = sea.tall ? 0.5 : middle;
  if (kind === 'Boat') return [{ id: 'ship', x, out: value, slow: percent != null }];
  if (kind === 'Sinking') { const [typed, word] = now.page.write ?? ['', ' ']; return [{ id: 'disk', x, out: 1 - typed.length / word.length * 1.14, name: value, bright: true }]; }
  if (kind === 'Disks') {
    const most = Math.max(...value.map(([name]) => gigas(name)));
    const places = sea.tall ? [0.2, 0.5, 0.8] : value.length < 3 ? [0.66, 0.86] : [0.62, 0.76, 0.9];
    return value.map(([name, bright], i) => ({ id: `disk ${i}`, x: value.length === 1 ? x : places[i], out: bright ? 1 : 0.45, size: 0.27 + 0.17 * Math.sqrt(gigas(name) / (most || 1)), name, bright }));
  }
  const size = sea.tall ? 0.75 : 1, sway = quiet ? 0 : Math.sin(t * 2);
  // Under the water until it is here, and then, while something is done to it, as far out as it is done.
  if (kind === 'Awaited') return [{ id: value, x, out: 0.2 + 0.05 * sway, size }];
  if (kind === 'Thing') return [{ id: value, x, out: percent != null ? 0.2 + 0.8 * percent / 100 : value === 'Stick' && !quiet ? 0.85 + 0.12 * sway : 1, slow: percent != null, broken: value === 'Cable' ? 1 : 0, size }];
  return [];
}
function float(t, pass) {
  const wanted = new Map(scene(now.page, t).map((it) => [it.id, it])), hurry = (speed) => (quiet ? 1 : 1 - Math.exp(-pass * speed));
  for (const [id, it] of wanted) there.set(id, Object.assign(there.get(id) ?? { is: { x: it.x, out: -0.25, broken: 0 } }, it));
  for (const [id, it] of [...there].sort(([a], [b]) => (a === 'ship') - (b === 'ship'))) {
    const stays = wanted.has(id), was = it.is.out, to = stays ? it.out : -0.3;
    it.is.out += (to - it.is.out) * hurry(it.slow ? 1.2 : stays ? 3.4 : 4.6);
    it.is.x += (it.x - it.is.x) * hurry(4);
    it.is.broken += ((stays ? it.broken ?? 0 : 0) - it.is.broken) * hurry(2.2);
    if (!stays && it.is.out < -0.2) { there.delete(id); it.label?.remove(); continue; }
    if (stays && was < 0.8 && it.is.out >= 0.8 && !quiet && !it.slow) sea.splash(it.is.x * sea.across, 2.4);
    if (id === 'ship') { sea.ship(it.is.x * sea.across, it.is.out, quiet ? 0 : t); continue; }
    const one = sea.made(things[id.split(' ')[0]], sea.unit * (it.size ?? 1));
    sea.put(one, it.is.x * sea.across, it.is.out, { broken: it.is.broken < 0.004 ? 0 : it.is.broken, lift: quiet || it.is.out < 0.9 ? 0 : Math.round(0.8 * Math.sin(t * 1.1 + it.x * 9)) });
    if (!it.name || !stays) { it.label?.remove(); continue; }
    if (!it.label?.isConnected) names.append(it.label = make('span'));
    it.label.textContent = it.name;
    it.label.className = it.bright ? 'bright' : '';
    it.label.style.transform = `translate(${it.is.x * sea.across * sea.cell}px, ${(sea.line * sea.down - Math.max(0, one.h * it.is.out) - 3) * sea.cell}px) translate(-50%, -100%)`;
  }
}

// ---- The opening, in one take: a drop falls, the sea opens, what is yours comes out, and then the ship
const lines = {
  es: [[2.3, 'Tus cosas andan por ahí.'], [4.8, 'Yo las traigo a casa.'], [7.9, 'Tus fotos.'], [9.6, 'Tus películas.'], [11.1, 'Tus archivos.'], [13.6, '']],
  en: [[2.3, 'Your things are out there.'], [4.8, 'I bring them home.'], [7.9, 'Your photos.'], [9.6, 'Your films.'], [11.1, 'Your files.'], [13.6, '']],
};
const ease = (v) => { const k = within(v); return k * k * (3 - 2 * k); };
const yours = [['photo', 0.12, 0.21, 8.2], ['film', 0.27, 0.52, 9.8], ['files', 0.41, 0.81, 11.3]];
function opening(t) {
  const { across, down, unit, tall } = sea, x = across / 2, line = sea.line * down, once = (name, act) => { if (!film.done.has(name)) { film.done.add(name); act(); } };
  sea.open(x, t < 1.15 ? -50 : t < 3 ? ((t - 1.15) / 1.5) ** 1.6 * across * 0.62 : 1e9, t < 1.15 ? 0 : ease((t - 1.15) / 2));
  sea.begin(t);
  if (t < 1.15) sea.drop(Math.round(x), Math.min(down - 1, Math.max(0, Math.round(mix(-2, line, (t / 1.15) ** 2))))); else once('drop', () => sea.splash(x, 9));
  if (t >= 2) yours.forEach(([id, wide_x, tall_x, at], n) => {
    const to = across * (tall ? tall_x : wide_x), k = ease((t - at) / 1.25), come = within((t - 2) / 1.4);
    if (k > 0.55) once(id, () => sea.splash(to, 3.4));
    const from = to + Math.sin(t * 0.35 + n * 2) * across * 0.05 + across * (0.16 - 0.05 * n) * (1 - come);
    sea.put(sea.made(things[id], unit * (tall ? 0.5 : 0.55)), mix(from, to, k), mix(mix(mix(-1.05, -0.16 - 0.1 * n, ease(come)), 1, k), -0.3, ease((t - 12.9) / 1.1)), { lift: k >= 1 ? Math.round(0.8 * Math.sin(t * 1.1 + n)) : 0 });
  });
  const out = tall && t > 7.4 ? 1 - ease((t - 7.4) / 0.8) : ease((t - 5.1) / 2.3), at = across * (tall ? 0.5 : middle);
  if (out > 0.5) once('ship', () => sea.splash(at, 6));
  if (t > 5 && out > 0) sea.ship(at, out, t);
  sea.end(t);
  const line_now = lines[now.lang].findLast(([from]) => t >= from)?.[1] ?? '';
  if (line_now) told.textContent = line_now;
  told.classList.toggle('on', !!line_now);
  if (t >= 14) begin(tall ? 0 : 1);
}
// The opening ends, or somebody does not want to wait.
function begin(out = 1) {
  film = null;
  root.classList.remove('opening');
  told.classList.remove('on');
  main.className += ' enters';
  sea.open(0, 1e9, 1);
  there = new Map([['ship', { is: { x: sea.tall ? 0.5 : middle, out, broken: 0 } }]]);
  stale = true;
}

// ---- The keys. One that is held down counts once, so that no question is answered by the last one
let sent = Promise.resolve();
function press(key, at) {
  if (film) return begin();
  if (at < unread) return;
  if (!now.page) return;
  // One after another, or the letters of a word could arrive in another order.
  const { n } = now;
  sent = sent.then(() => fetch('key', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ n, key }) })).catch(() => {});
}
// The browser of the stick says when the mouse goes down and up, but not that it was a click.
let held = null;
const under = (event) => (event.button ? null : event.target.closest?.('button[data-key]') ?? null);
addEventListener('pointerdown', (event) => {
  held = film ? null : under(event);
  if (film) begin();
});
addEventListener('pointerup', (event) => {
  if (held?.isConnected && held === under(event)) press(held.dataset.key, event.timeStamp);
  held = null;
});
addEventListener('keydown', (event) => {
  const { key } = event, on = document.activeElement, all = [...main.querySelectorAll('button')];
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  if (key === 'Tab' && !film) return;
  if (key === 'Enter' && on?.tagName === 'BUTTON' && !event.repeat && !film) return;
  event.preventDefault();
  if (event.repeat && key !== 'Backspace') return;
  if (key.startsWith('Arrow') && !film) {
    const step = /Down|Right/.test(key) ? 1 : -1, from = all.indexOf(on) < 0 ? now.page?.chosen ?? (step > 0 ? -1 : all.length) : all.indexOf(on);
    return void all[(from + step + all.length) % all.length]?.focus();
  }
  if (key === 'Enter') press('Enter', event.timeStamp);
  else if (key === 'Escape') press('Esc', event.timeStamp);
  else if (key === 'Backspace') press('Back', event.timeStamp);
  else if ([...key].length === 1) press(key.toUpperCase(), event.timeStamp);
  else if (film) begin();
});

// ---- Each picture. When the computer cannot follow, the water stays still
function be_quiet() {
  quiet = true;
  root.classList.add('quiet');
  if (film) begin();
  stale = true;
}
let slow = 0;
function frame(ms) {
  requestAnimationFrame(frame);
  if (!now.page || document.hidden || (quiet ? !stale : ms - clock < 33)) return;
  const pass = ms - clock;
  if (!quiet && pass < 1000) { slow = pass > 110 ? slow + pass : Math.max(0, slow - pass); if (slow > 3000) be_quiet(); }
  clock = ms;
  stale = false;
  if (sea.fit()) fit();
  if (!sea.line || film) sea.line = 0.66;
  if (film) return opening(ms / 1000 - (film.at ??= ms / 1000));
  const t = quiet ? 2 : ms / 1000;
  sea.line = quiet ? (low ? 0.84 : 0.66) : mix(sea.line, low ? 0.84 : 0.66, 1 - Math.exp(-Math.min(0.12, pass / 1000) * 3.2));
  sea.begin(t);
  float(t, Math.min(0.12, pass / 1000));
  sea.end(t);
}
// All that is heavy is made before the drop falls.
function ready() {
  sea.fit();
  sea.line = 0.66;
  if (!film) return;
  root.classList.add('opening');
  sea.begin(0);
  for (const [id, x] of yours) sea.put(sea.made(things[id], sea.unit * 0.55), x * sea.across, 1);
  for (let t = 0; t < 4; t += 1 / 9) sea.ship(middle * sea.across, 1, t);
  sea.open(0, 1e9, 1);
  sea.end(0);
  sea.open(0, -50, 0);
  sea.begin(0);
  sea.end(0);
}
addEventListener('resize', () => { stale = true; });

if (calm) be_quiet();
await Promise.all(['700 20px "JetBrains Mono"', '600 20px "Host Grotesk"', '20px "Odiseus"'].map((f) => document.fonts.load(f, 'M0'))).catch(() => {});
ready();
requestAnimationFrame(frame);
for (;;) {
  try {
    const answer = await fetch(`next?seen=${now.n}`);
    if (!answer.ok) throw new Error(answer.status);
    const next = await answer.json();
    if (next.n !== now.n) show(next);
  } catch {
    await new Promise((done) => setTimeout(done, 1000));
  }
}
