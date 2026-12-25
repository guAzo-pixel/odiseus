// The frame of the panel: the menu, the addresses, the state above and the search (docs/specs/panel-design.md).
import { t } from "/words.js";

// Every address there is. Anything else opens Home, and none holds a name, a code or a key.
export const places = {
  home: [], services: ["password"], add: ["back"], files: ["recover", "phone", "computer"],
  devices: ["what", "add", "visits"], backups: ["where", "key"], settings: [],
};
export function route() {
  const [at, sub = ""] = location.hash.slice(1).split("/");
  if (!Object.hasOwn(places, at)) return { at: "home", sub: "" };
  return { at, sub: places[at].includes(sub) ? sub : "" };
}

const grids = {
  home: "....#....|...###...|..#####..|.#######.|#########|.#######.|.##...##.|.##.#.##.|.##.#.##.",
  services: ".........|...#.....|..###....|..###..#.|.#####.##|.########|#########|.........|.........",
  add: "...###...|...###...|...###...|#########|#########|#########|...###...|...###...|...###...",
  files: ".........|#########|#.....#.#|#....####|#.#...#.#|####.##.#|#######.#|#########|.........",
  devices: ".........|.#######.|.#.....#.|.#.....#.|.#.....#.|.#######.|#########|.........|.........",
  backups: "..#######|..#.....#|#######.#|#.....#.#|#.....#.#|#.....###|#.....#..|#######..|.........",
  settings: ".........|..#......|#####.###|..#......|......#..|###.#####|......#..|.........|.........",
  find: ".####....|#....#...|#....#...|#....#...|#....#...|.#####...|.....##..|......##.|.......#.",
};
export function icon(name) {
  const say = "http://www.w3.org/2000/svg", svg = document.createElementNS(say, "svg"), path = document.createElementNS(say, "path");
  svg.setAttribute("viewBox", "0 0 9 9");
  svg.setAttribute("class", "pix");
  svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", grids[name].split("|").flatMap((l, y) => [...l].map((c, x) => (c === "#" ? `M${x} ${y}h1v1h-1z` : ""))).join(""));
  svg.append(path);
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
  return t.finds.filter(([, name, more, needs]) => (!needs || has(needs)) && words.every((w) => plain(`${name} ${more}`).includes(w)));
}

let has = () => true;
const box = el("dialog", "find"), field = el("input"), found = el("ul");
field.type = "search";
field.autocomplete = "off";
field.spellcheck = false;
field.maxLength = 80;
function list() {
  const all = find(field.value, has);
  found.replaceChildren(...(all.length ? all.map(([to, name]) => el("li", "", link(to, name))) : [el("li", "soft", t.find_none)]));
}
field.addEventListener("input", list);
field.addEventListener("keydown", (e) => {
  if (e.key === "Enter") found.querySelector("a")?.click();
});
// Also when it goes to where one is already.
found.addEventListener("click", (e) => { if (e.target.closest("a")) box.close(); });
box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
box.setAttribute("aria-label", t.find);
field.setAttribute("aria-label", t.find);
const close = el("button", "", t.cancel);
close.type = "button";
close.addEventListener("click", () => box.close());
box.append(el("div", "ask", field, close), found);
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
    search();
  }
});

// Drawn once for each entry. `mark` says how everything is, wherever one is.
export function menu(apps, called) {
  has = (name) => apps.has(name);
  const side = document.getElementById("menu"), links = new Map();
  const item = (at) => {
    const count = el("em"), a = link(at, icon(at), el("span", "long", t.at[at]), el("span", "short", t.at_short[at] ?? t.at[at]), count);
    a.setAttribute("aria-label", t.at[at]);
    count.hidden = true;
    links.set(at, { a, count });
    return a;
  };
  const list = el("div", "places", ...Object.keys(places).filter((p) => p !== "settings").map(item));
  side.setAttribute("aria-label", t.sections);
  side.replaceChildren(el("b", "brand", called), list, item("settings"));
  const ask = el("button", "ask", icon("find"), el("span", "", t.find), el("kbd", "", "Ctrl K")), state = el("span", "state");
  ask.type = "button";
  ask.setAttribute("aria-label", t.find);
  ask.addEventListener("click", search);
  state.setAttribute("role", "status");
  document.getElementById("bar").replaceChildren(ask, state);
  document.body.append(box);
  return {
    here(at) {
      for (const [name, { a }] of links) {
        if (name === at) a.setAttribute("aria-current", "page");
        else a.removeAttribute("aria-current");
      }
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
