// The frame of the panel: the menu, the addresses, the state above and the search (docs/specs/panel-design.md).
import { t } from "/words.js";

// Every address there is. Anything else opens Home, and none holds a name, a code or a key.
export const places = {
  home: [], services: [...["jellyfin", "seerr", "radarr", "sonarr", "prowlarr", "qbittorrent", "bazarr", "navidrome", "audiobookshelf", "mealie"].map((a) => `enter-${a}`), "films", "player-name", "downloads", "choose", "compare", "hire", "key", "give", "password", "language", "subtitles", "account", "other", "others", "video", "songs", "books", "data", "quit", ...["quit", "gone", "wipe"].flatMap((a) => ["multimedia", "photos", "files", "music", "audiobooks", "recipes"].map((p) => `${a}-${p}`))], add: ["back"], mine: ["phone", "computer", "family", "recover"], photos: ["one", "bin", "bin-one"], files: ["one", "bin"],
  devices: ["away", "add", "invite", "visits"], backups: ["where", "key"], settings: [],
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
  files: ".........|####.....|#...#....|#########|#.......#|#.......#|#.......#|#########|.........",
  devices: ".#########.|.#.......#.|.#.......#.|.#.......#.|.#.......#.|.#########.|###########|#.........#|###########|...........|...........",
  backups: "...########|...#......#|...#......#|########..#|#......#..#|#......#..#|#......#..#|#......####|#......#...|#......#...|########...",
  settings: ".........|..#......|#####.###|..#......|......#..|###.#####|......#..|.........|.........",
  boat: "....#....|...##.#..|..###.##.|.####.###|....#....|#########|.#######.|..#####..",
  find: "..#####....|.#.....#...|#.......#..|#.......#..|#.......#..|#.......#..|.#.....#...|..#######..|........##.|.........##|..........#",
  order: "..#......|.###.####|#.#.#....|..#..####|..#......|..#..###.|..#......|..#..##..|..#......",
  list: "##.######|##.######|.........|##.######|##.######|.........|##.######|##.######|.........",
  big: "####.####|####.####|####.####|####.####|.........|####.####|####.####|####.####|####.####",
  more: ".........|.........|.........|##..##..#|##..##..#|.........|.........|.........|.........",
  up: "....#....|...###...|..#####..|.#######.|....#....|....#....|....#....|#.......#|#########",
  make: ".........|###......|#..#####.|#.......#|#...#...#|#..###..#|#...#...#|#.......#|#########",
  whole: ".........|###......|#..#####.|#...#...#|#..###..#|#.#.#.#.#|#...#...#|#.......#|#########",
  pick: "#########|#.......#|#......##|#.....#.#|#.#..#..#|#..##...#|#...#...#|#.......#|#########",
  down: "....#....|....#....|....#....|.#######.|..#####..|...###...|....#....|#.......#|#########",
  move: ".........|....#....|....##...|########.|#########|########.|....##...|....#....|.........",
  name: "......##.|.....####|....####.|...####..|..####...|.####....|.###.....|.#.......|#########",
  bin: "...###...|#########|.........|.#######.|.#.#.#.#.|.#.#.#.#.|.#.#.#.#.|.#.#.#.#.|.#######.",
  videos: "#########|#.#.#.#.#|#########|#..#....#|#..###..#|#..#....#|#########|#.#.#.#.#|#########",
  favorites: ".........|.##...##.|####.####|#########|#########|.#######.|..#####..|...###...|....#....",
  date: ".#.....#.|#########|#########|#.......#|#.#.#.#.#|#.......#|#.#.#.#.#|#.......#|#########",
};
function draw(name, box, ...lines) {
  const say = "http://www.w3.org/2000/svg", svg = document.createElementNS(say, "svg");
  svg.setAttribute("viewBox", box);
  svg.setAttribute("class", name);
  svg.append(...lines.map((d) => { const path = document.createElementNS(say, "path"); path.setAttribute("d", d); return path; }));
  return svg;
}
export function icon(name) {
  const rows = grids[name === "photos" ? "mine" : name].split("|"), wide = rows[0].length;
  const svg = draw("pix", `0 ${(rows.length - wide) / 2} ${wide} ${wide}`, rows.flatMap((l, y) => [...l].map((c, x) => (c === "#" ? `M${x} ${y}h1v1h-1z` : ""))).join(""));
  svg.setAttribute("aria-hidden", "true");
  return svg;
}
// The name of the identity: its shade and its letters. A server with a name of its own shows that one.
const letters = ".###..####...##..####..####.#...#..####|##.##.#..##..##.##....##....#...#.##|#...#.#...#..##.####..####..#...#.####|#...#.#...#.##...####.##....#...#..####|##.##.#..##.##.....##.##....##.##....##|.###..####..##..####..#####..###..####";
export function brand(called = "Odiseus") {
  if (called !== "Odiseus") return called;
  // Each row leans a little more than the one below, and the pieces of one touch.
  const line = letters.split("|").flatMap((l, y) => [...l.matchAll(/#+/g)].map((m) => `M${(m.index * 8 + 6.4 - y * 1.28).toFixed(2)} ${y * 8}h${m[0].length * 8}v8.1h-${m[0].length * 8}z`)).join("");
  const svg = draw("name", "0 0 322 54", line, line);
  svg.firstChild.setAttribute("transform", "translate(3.6 6)");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", called);
  return svg;
}

export const el = (tag, name, ...children) => {
  const e = document.createElement(tag);
  if (name) e.className = name;
  e.append(...children);
  return e;
};
// A button of a bar or of what a bar opens: its drawing and its word. `full` is what is read aloud when it says more.
export function tool(b, sign, text, full = "") {
  b.replaceChildren(icon(sign), el("span", "", text));
  if (full) { b.setAttribute("aria-label", full); b.title = full; }
  return b;
}
// What a button opens under it. `fill` gives what is in it each time.
export function drops(b, fill) {
  const pop = el("div", "pop"), all = el("div", "has-pop", b, pop);
  const set = (on) => { pop.hidden = !on; b.setAttribute("aria-expanded", on); };
  const shut = () => { const on = pop.contains(document.activeElement); set(false); if (on) b.focus({ preventScroll: true }); };
  b.addEventListener("click", () => { if (pop.hidden) pop.replaceChildren(...fill().filter(Boolean)); set(pop.hidden); });
  pop.addEventListener("click", (e) => { if (e.target.closest("button")) shut(); });
  all.addEventListener("keydown", (e) => { if (e.key === "Escape" && !pop.hidden) { e.stopPropagation(); set(false); b.focus({ preventScroll: true }); } });
  all.addEventListener("focusout", (e) => { if (e.relatedTarget && !all.contains(e.relatedTarget)) set(false); });
  document.addEventListener("pointerdown", (e) => { if (!all.contains(e.target)) set(false); });
  set(false);
  return Object.assign(all, { shut: () => set(false) });
}
// What goes together in it, under its name.
export function set_of(title, ...inside) {
  const e = el("div", "set", ...(title ? [el("b", "", title)] : []), ...inside.filter(Boolean));
  e.setAttribute("role", "group");
  if (title) e.setAttribute("aria-label", title);
  return e;
}
// A button that waits for what it does. `failed` is told what went wrong, `done` comes after, and `not_yet` stops it.
// What is deleted sinks, and what is recovered comes out (docs/specs/one-line.md). The sea covers it.
export const sink = (list, back = false) => {
  if (!list.length || document.documentElement.dataset.rests === "yes" || !document.body.classList.contains("afloat")) return null;
  const here = { transform: "none" }, under = { transform: "translateY(100vh)" };
  for (const e of list) for (const old of e.getAnimations()) old.cancel();
  for (const e of list) e.animate(back ? [under, here] : [here, under], { duration: 650, easing: back ? "cubic-bezier(.2,.8,.3,1)" : "cubic-bezier(.6,0,.9,.6)", fill: back ? "none" : "forwards" });
  return new Promise((ok) => setTimeout(ok, back ? 0 : 620));
};
export const presser = (failed, done = () => {}, not_yet = () => false) => (label, action, name = "") => {
  const b = el("button", name, label);
  b.type = "button";
  b.addEventListener("click", async (e) => {
    // Not `disabled`, which would take the focus away.
    if (not_yet(e) || b.getAttribute("aria-disabled") === "true") return;
    b.setAttribute("aria-disabled", "true");
    try { await action(); } catch (e) { failed(e); } finally { b.removeAttribute("aria-disabled"); done(); }
  });
  return b;
};
// One photo or one file, whole. `step` goes to the one before or after it.
export function whole(step, before_name, after_name) {
  const large = el("dialog", "large"), stage = el("div", "stage"), title = el("p"), count = el("span", "soft"), get = el("a", "button", "↓");
  const act = (label, sign, action, name) => { const b = el("button", name, sign); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.addEventListener("click", action); return b; };
  const close = act(t.close, "✕", () => history.back()), before = act(before_name, "‹", () => step(-1), "before"), after = act(after_name, "›", () => step(1), "after"), acts = el("div", "acts", get, close);
  title.setAttribute("role", "status");
  // The original, as it was uploaded.
  get.setAttribute("aria-label", t.original);
  get.title = t.original;
  get.setAttribute("download", "");
  large.append(el("div", "cap-of", el("div", "", title, count), acts), stage, before, after);
  large.addEventListener("cancel", (e) => { e.preventDefault(); history.back(); });
  large.addEventListener("keydown", (e) => {
    // The arrows move what is playing when one is on it.
    if (["VIDEO", "AUDIO"].includes(e.target.tagName) || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "ArrowLeft") step(-1); else if (e.key === "ArrowRight") step(1);
  });
  // A button that goes away leaves the focus on the other one, or the keys would not be heard.
  const ends = (first, last) => {
    const on = document.activeElement, lost = (first && on === before) || (last && on === after);
    before.hidden = first; after.hidden = last;
    if (lost) (first && last ? close : first ? after : before).focus();
  };
  return { large, stage, title, count, get, close, acts, ends };
}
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
