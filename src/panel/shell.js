// The frame of the panel: the menu, the addresses, the state above and the search (docs/specs/panel-design.md).
import { t } from "/words.js";

// Every address there is. Anything else opens Home, and none holds a name, a code or a key.
export const places = {
  home: [], services: ["films", "password"], add: ["back"], mine: ["phone", "computer", "family", "recover"], photos: ["one", "bin", "bin-one"], files: ["one"],
  devices: ["what", "add", "visits"], backups: ["where", "key"], settings: [],
};
export function route() {
  const [at, sub = ""] = location.hash.slice(1).split("/");
  // Where these were before the two had one place.
  if (at === "files" && places.mine.includes(sub)) return { at: "mine", sub };
  if (!Object.hasOwn(places, at)) return { at: "home", sub: "" };
  return { at, sub: places[at].includes(sub) ? sub : "" };
}

const grids = {
  home: ".....#.....|....###....|...#####...|..#######..|.#########.|###########|.#########.|.###...###.|.###.#.###.|.###...###.|.###...###.",
  services: ".........|...#.....|..###....|..###..#.|.#####.##|.########|#########|.........|.........",
  add: "....###....|....###....|....###....|....###....|###########|###########|###########|....###....|....###....|....###....|....###....",
  mine: "...........|###########|#.........#|#......##.#|#......##.#|#..#......#|#.###...#.#|######.####|###########|###########|...........",
  photos: "...........|###########|#.........#|#......##.#|#......##.#|#..#......#|#.###...#.#|######.####|###########|###########|...........",
  files: ".........|####.....|#...#....|#########|#.......#|#.......#|#.......#|#########|.........",
  file: ".#####...|.#...##..|.#...###.|.#.....#.|.#.###.#.|.#.....#.|.#.###.#.|.#.....#.|.#######.",
  video: ".........|#########|#.......#|#..#....#|#..###..#|#..#....#|#.......#|#########|.........",
  sound: "....####.|....#..#.|....####.|....#..#.|....#..#.|.####..#.|.####.###|.####.###|.........",
  devices: ".#########.|.#.......#.|.#.......#.|.#.......#.|.#.......#.|.#########.|###########|#.........#|###########|...........|...........",
  backups: "...########|...#......#|...#......#|########..#|#......#..#|#......#..#|#......#..#|#......####|#......#...|#......#...|########...",
  settings: ".........|..#......|#####.###|..#......|......#..|###.#####|......#..|.........|.........",
  boat: "....#....|...##.#..|..###.##.|.####.###|....#....|#########|.#######.|..#####..",
  find: "..#####....|.#.....#...|#.......#..|#.......#..|#.......#..|#.......#..|.#.....#...|..#######..|........##.|.........##|..........#",
};
function draw(name, box, ...lines) {
  const say = "http://www.w3.org/2000/svg", svg = document.createElementNS(say, "svg");
  svg.setAttribute("viewBox", box);
  svg.setAttribute("class", name);
  svg.append(...lines.map((d) => { const path = document.createElementNS(say, "path"); path.setAttribute("d", d); return path; }));
  return svg;
}
export function icon(name) {
  const rows = grids[name].split("|"), wide = rows[0].length;
  const svg = draw("pix", `0 ${(rows.length - wide) / 2} ${wide} ${wide}`, rows.flatMap((l, y) => [...l].map((c, x) => (c === "#" ? `M${x} ${y}h1v1h-1z` : ""))).join(""));
  svg.setAttribute("aria-hidden", "true");
  return svg;
}
// The name of the identity: its shade and its letters. A server with a name of its own shows that one.
const letters = [
  "M18 6h24v8.1h-24zM58 6h32v8.1h-32zM114 6h16v8.1h-16zM146 6h32v8.1h-32zM194 6h32v8.1h-32zM234 6h8v8.1h-8zM266 6h8v8.1h-8zM290 6h32v8.1h-32zM8.72 14h16v8.1h-16zM32.72 14h16v8.1h-16zM56.72 14h8v8.1h-8zM80.72 14h16v8.1h-16zM112.72 14h16v8.1h-16zM136.72 14h16v8.1h-16zM184.72 14h16v8.1h-16zM232.72 14h8v8.1h-8zM264.72 14h8v8.1h-8zM280.72 14h16v8.1h-16zM7.44 22h8v8.1h-8zM39.44 22h8v8.1h-8zM55.44 22h8v8.1h-8zM87.44 22h8v8.1h-8zM111.44 22h16v8.1h-16zM135.44 22h32v8.1h-32zM183.44 22h32v8.1h-32zM231.44 22h8v8.1h-8zM263.44 22h8v8.1h-8zM279.44 22h32v8.1h-32zM6.16 30h8v8.1h-8zM38.16 30h8v8.1h-8zM54.16 30h8v8.1h-8zM86.16 30h8v8.1h-8zM102.16 30h16v8.1h-16zM142.16 30h32v8.1h-32zM182.16 30h16v8.1h-16zM230.16 30h8v8.1h-8zM262.16 30h8v8.1h-8zM286.16 30h32v8.1h-32zM4.88 38h16v8.1h-16zM28.88 38h16v8.1h-16zM52.88 38h8v8.1h-8zM76.88 38h16v8.1h-16zM100.88 38h16v8.1h-16zM156.88 38h16v8.1h-16zM180.88 38h16v8.1h-16zM228.88 38h16v8.1h-16zM252.88 38h16v8.1h-16zM300.88 38h16v8.1h-16zM11.6 46h24v8.1h-24zM51.6 46h32v8.1h-32zM99.6 46h16v8.1h-16zM131.6 46h32v8.1h-32zM179.6 46h40v8.1h-40zM235.6 46h24v8.1h-24zM275.6 46h32v8.1h-32z",
  "M14.4 0h24v8.1h-24zM54.4 0h32v8.1h-32zM110.4 0h16v8.1h-16zM142.4 0h32v8.1h-32zM190.4 0h32v8.1h-32zM230.4 0h8v8.1h-8zM262.4 0h8v8.1h-8zM286.4 0h32v8.1h-32zM5.12 8h16v8.1h-16zM29.12 8h16v8.1h-16zM53.12 8h8v8.1h-8zM77.12 8h16v8.1h-16zM109.12 8h16v8.1h-16zM133.12 8h16v8.1h-16zM181.12 8h16v8.1h-16zM229.12 8h8v8.1h-8zM261.12 8h8v8.1h-8zM277.12 8h16v8.1h-16zM3.84 16h8v8.1h-8zM35.84 16h8v8.1h-8zM51.84 16h8v8.1h-8zM83.84 16h8v8.1h-8zM107.84 16h16v8.1h-16zM131.84 16h32v8.1h-32zM179.84 16h32v8.1h-32zM227.84 16h8v8.1h-8zM259.84 16h8v8.1h-8zM275.84 16h32v8.1h-32zM2.56 24h8v8.1h-8zM34.56 24h8v8.1h-8zM50.56 24h8v8.1h-8zM82.56 24h8v8.1h-8zM98.56 24h16v8.1h-16zM138.56 24h32v8.1h-32zM178.56 24h16v8.1h-16zM226.56 24h8v8.1h-8zM258.56 24h8v8.1h-8zM282.56 24h32v8.1h-32zM1.28 32h16v8.1h-16zM25.28 32h16v8.1h-16zM49.28 32h8v8.1h-8zM73.28 32h16v8.1h-16zM97.28 32h16v8.1h-16zM153.28 32h16v8.1h-16zM177.28 32h16v8.1h-16zM225.28 32h16v8.1h-16zM249.28 32h16v8.1h-16zM297.28 32h16v8.1h-16zM8 40h24v8.1h-24zM48 40h32v8.1h-32zM96 40h16v8.1h-16zM128 40h32v8.1h-32zM176 40h40v8.1h-40zM232 40h24v8.1h-24zM272 40h32v8.1h-32z",
];
export function brand(called = "Odiseus") {
  if (called !== "Odiseus") return called;
  const svg = draw("name", "0 0 322 54", ...letters);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", called);
  return svg;
}

const el = (tag, name, ...children) => {
  const e = document.createElement(tag);
  if (name) e.className = name;
  e.append(...children);
  return e;
};
const link = (to, ...children) => {
  const a = el("a", "", ...children);
  a.href = `#${to}`;
  return a;
};

// Without accents or capitals.
const plain = (s) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");
export function find(text, has) {
  const words = plain(text).split(/\s+/).filter(Boolean);
  // What only matters to who looks for it is not in the chart.
  return t.finds.filter(([, name, more, needs, , why, hidden]) => (!needs || has(needs)) && (words.length || !hidden) && words.every((w) => plain(`${name} ${more} ${why}`).includes(w)));
}
// What is done at once, without going anywhere, is given by who knows how.
export const acts = {};
const entry = (to, ...inside) => {
  if (!to.startsWith("!")) return link(to, ...inside);
  const b = el("button", "", ...inside);
  b.type = "button";
  b.addEventListener("click", () => acts[to.slice(1)]?.());
  return b;
};

let has = () => true;
const box = el("dialog", "find"), field = el("input"), found = el("ul");
field.type = "search";
field.autocomplete = "off";
field.spellcheck = false;
field.maxLength = 80;
function list() {
  const all = find(field.value, has);
  // By what they are for. Where the window is small the names are enough, one under another.
  const groups = t.find_groups.map(([name, sign], i) => [name, sign, all.filter((f) => f[4] === i)]).filter(([, , some]) => some.length);
  const [soon, sign, some] = t.find_later;
  found.replaceChildren(...(all.length ? groups.map(([name, sign, some]) => el("li", "group", el("h2", "", icon(sign), name), el("ul", "", ...some.map(([to, name, , , , why]) => el("li", "", entry(to, el("b", "", name), el("span", "", why), to.startsWith("!") ? el("i", "", t.find_now) : "")))))) : [el("li", "soft", t.find_none)]),
    ...(field.value.trim() ? [] : [el("li", "group later", el("h2", "", icon(sign), soon), el("ul", "", ...some.map((x) => el("li", "", x))))]));
}
field.addEventListener("input", list);
field.addEventListener("keydown", (e) => {
  if (e.key === "Enter") found.querySelector("a, button")?.click();
});
// Also when it goes to where one is already.
found.addEventListener("click", (e) => { if (e.target.closest("a, button")) box.close(); });
box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
box.setAttribute("aria-label", t.find);
field.setAttribute("aria-label", t.find);
const close = el("button", "", t.close);
close.type = "button";
close.addEventListener("click", () => box.close());
box.append(el("div", "ask", field, close), found);
// The bar below, on a computer: what one writes is found over it.
const low = el("form", "low"), word = el("input"), some = el("div", "some-found"), every = el("button", "every"), seek = el("button", "seek", t.find_do);
every.type = "button";
every.append(el("i"), t.find_all);
word.type = "search";
word.autocomplete = "off";
word.spellcheck = false;
word.maxLength = 80;
word.setAttribute("aria-label", t.find);
some.setAttribute("role", "status");
low.setAttribute("role", "search");
low.append(some, every, word, seek);
function suggest() {
  const all = word.value.trim() ? find(word.value, has).slice(0, 4) : [];
  some.replaceChildren(...(!word.value.trim() ? [] : all.length ? all.map(([to, name, , , group, why]) => entry(to, icon(t.find_groups[group][1]), el("b", "", name), el("span", "", why))) : [el("p", "", t.find_cannot)]));
}
// It writes by itself some of what can be asked, a letter at a time.
let said = 0, letter = 0;
setInterval(() => {
  if (document.hidden || !low.offsetWidth || word.value) return;
  const now = t.find_as[said % t.find_as.length], still = document.documentElement.dataset.rests === "yes";
  if (still && letter) return;
  letter++;
  word.placeholder = `${t.find_what} ${still ? now : now.slice(0, letter)}`;
  if (letter > now.length + 42) { letter = 0; said++; }
}, 70);
const clear = () => { word.value = ""; suggest(); };
word.addEventListener("input", suggest);
low.addEventListener("submit", (e) => {
  e.preventDefault();
  if (!word.value.trim()) return search();
  some.querySelector("a, button")?.click();
});
low.addEventListener("keydown", (e) => {
  if (e.key === "Escape") { clear(); word.focus(); }
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const all = [...some.querySelectorAll("a, button")], next = all.indexOf(document.activeElement) + (e.key === "ArrowDown" ? 1 : -1);
  if (!all.length) return;
  e.preventDefault();
  (next < 0 ? word : all[next] ?? word).focus();
});
some.addEventListener("click", (e) => { if (e.target.closest("a, button")) clear(); });
low.addEventListener("focusout", (e) => { if (e.relatedTarget && !low.contains(e.relatedTarget)) clear(); });
every.addEventListener("click", () => search());
function search() {
  if (box.open || !document.body.classList.contains("in")) return;
  field.value = "";
  list();
  box.showModal();
  field.focus();
}
addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k" && document.body.classList.contains("in")) {
    e.preventDefault();
    if (low.offsetWidth && !box.open) word.focus();
    else search();
  }
});

let moved;
// Drawn once for each entry. `mark` says how everything is, wherever one is.
export function menu(apps, called) {
  has = (name) => apps.has(name) || acts.can?.(name);
  const side = document.getElementById("menu"), links = new Map();
  // What is not in the menu of a style, or of a window that small, is hidden by its style.
  const item = (at) => {
    const count = el("em"), a = link(at, icon(at), el("span", "long", t.at[at]), el("span", "short", t.at_short[at] ?? t.at[at]), count);
    a.setAttribute("aria-label", t.at[at]);
    count.hidden = true;
    a.dataset.to = at;
    links.set(at, { a, count });
    return a;
  };
  const boat = el("i", "boat", icon("boat")), list = el("div", "places", boat, ...Object.keys(places).filter((p) => !["photos", "files", "settings"].includes(p)).map(item)), lens = el("button", "lens", icon("find")), name = el("b", "brand", brand(called));
  lens.type = "button";
  lens.setAttribute("aria-label", t.find);
  lens.addEventListener("click", search);
  side.setAttribute("aria-label", t.sections);
  side.replaceChildren(name, list, lens, item("settings"));
  // The drawing keeps away from what has no other ground than it.
  for (const e of [name, lens, links.get("settings").a]) e.dataset.room = "";
  // The ship goes to the place where one is.
  const sail = () => { const a = list.querySelector("[aria-current]"); boat.hidden = !a; if (a) boat.style.transform = `translateX(${a.offsetLeft + a.offsetWidth / 2 - 16}px)`; };
  moved?.disconnect();
  moved = new ResizeObserver(sail);
  moved.observe(list);
  const ask = el("button", "ask", icon("find"), el("span", "", t.find), el("kbd", "", "Ctrl K")), state = el("span", "state");
  ask.type = "button";
  ask.setAttribute("aria-label", t.find);
  ask.addEventListener("click", search);
  state.setAttribute("role", "status");
  document.getElementById("bar").replaceChildren(ask, state);
  field.placeholder = t.find_what;
  clear();
  document.body.append(box, low);
  return {
    here(at) {
      for (const [name, { a }] of links) {
        if (name === at || (name === "mine" && (at === "photos" || at === "files"))) a.setAttribute("aria-current", "page");
        else a.removeAttribute("aria-current");
      }
      sail();
    },
    mark(how, text, counts) {
      state.className = `state ${how}`;
      if (state.textContent !== text) state.textContent = text;
      // Without counts, the ones it has stay.
      if (!counts) return;
      for (const [name, { a, count }] of links) {
        const n = counts[name] ?? 0;
        count.hidden = !n;
        count.textContent = n || "";
        a.setAttribute("aria-label", n ? `${t.at[name]}. ${t.needs}: ${n}` : t.at[name]);
      }
    },
  };
}
export const shut = () => { if (box.open) box.close(); };
