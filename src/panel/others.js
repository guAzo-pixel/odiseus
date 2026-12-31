// What is in the server and Odiseus did not make (spec: not-managed). It is only shown.
import { lang, t } from "/words.js";

export const screen = "others";
// How long what was asked is good for.
const FRESH = 20000;

export function others(k) {
  const { make, button } = k, w = t.theirs;
  let seen = null, at = 0, asking = false;
  const opened = new Set();

  // Asked for when the page of the services is drawn. It draws again only if it says another thing.
  async function ask(now = false) {
    if (asking || (!now && Date.now() - at < FRESH)) return;
    asking = true;
    // Asked by hand, it says that it is looking.
    if (now) { seen = null; k.again(); }
    try {
      const said = await k.call("/api/others");
      // Somebody else is asking: once more in a moment.
      if (said.looking) return void setTimeout(() => ask(), 2000);
      const other = JSON.stringify(said) !== JSON.stringify(seen);
      [seen, at] = [said, Date.now()];
      if (other) k.again();
    } catch {
      // Without an answer it keeps what it knew. With nothing, it could not look (R8).
      at = Date.now();
      if (!seen) { seen = { failed: true }; k.again(); }
    } finally { asking = false; }
  }

  const groups = () => seen?.groups ?? [];
  // With none, there is nothing about it anywhere. When it could not look, it is said.
  const link = () => (groups().length || seen?.failed ? make("a", { class: "button", href: `#services/${screen}` }, w.open) : null);

  const day = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const since = (text) => {
    const then = new Date(text), ago = Math.round((day(new Date()) - day(then)) / 86400000);
    return ago <= 0 ? w.since_today : ago === 1 ? w.since_yesterday : w.since(then.toLocaleDateString(lang, { day: "numeric", month: "long", ...(then.getFullYear() === new Date().getFullYear() ? {} : { year: "numeric" }) }));
  };
  const state = (all) => {
    const run = all.filter((c) => c.state === "running");
    if (all.some((c) => c.state === "failing")) return w.failing;
    if (!run.length) return w.stopped;
    if (run.length < all.length) return w.some(run.length, all.length);
    return `${w.running} ${since(run.map((c) => c.since).filter(Boolean).sort()[0])}`;
  };
  const sum = (all) => (all.some((x) => x != null) ? all.reduce((n, x) => n + (x ?? 0), 0) : null);
  // Two of the same image have it once on the disk.
  const disk = (all) => {
    const by = new Map();
    for (const c of all) if (c.disk != null) by.set(c.image, Math.max(c.disk, by.get(c.image) ?? 0));
    return sum([...by.values()]);
  };
  const doors = (c) => [...new Set(c.ports.map((p) => p.split(" → ")[0]))].map((p) => (p.startsWith("127.0.0.1:") ? w.only_here(p.slice(10)) : p));
  const what = (c, several) => {
    const ports = doors(c);
    return make("p", {}, several ? make("span", {}, `${c.name}, ${state([c]).toLocaleLowerCase(lang)}: `) : null, make("b", {}, c.image), ports.length ? `, ${w.doors(ports)}.` : `. ${w.no_doors}`);
  };

  function row(g) {
    const all = g.containers, memory = sum(all.map((c) => c.memory)), takes = disk(all), key = `${g.project}:${g.name}`;
    const box = make("details", { "data-own": true, open: opened.has(key) },
      make("summary", {}, make("b", {}, g.name), make("span", {}, [state(all), memory == null ? null : w.memory(k.size(memory))].filter(Boolean).join(" · ")), takes == null ? null : make("em", {}, k.size(takes))),
      make("div", { class: "reason" }, make("p", {}, w.theirs), ...all.map((c) => what(c, all.length > 1 || c.name !== g.name))));
    box.addEventListener("toggle", () => (box.open ? opened.add(key) : opened.delete(key)));
    return make("li", {}, box);
  }

  function scene() {
    const back = make("a", { class: "button", href: "#services" }, t.back), heading = (a) => make("h1", { class: "s" }, a), first = (...all) => make("p", { class: "first" }, ...all);
    const top = (...all) => ({ top: [make("div", { class: "half aside" }, ...all)], foot: [] });
    if (!seen) return top(heading(w.looking), make("progress"));
    if (seen.failed) return top(heading(w.failed), first(w.failed_why), make("div", { class: "buttons" }, button(w.again, () => ask(true), "main"), back));
    if (!groups().length) return top(heading(w.none), make("div", { class: "buttons" }, back));
    return top(heading(w.title), first(w.also, make("b", {}, w.no_care), w.only_look), make("ul", { class: "theirs" }, ...groups().map(row)), make("div", { class: "buttons" }, back));
  }

  // Grey islands, lower in the water and dim when nothing of it runs.
  function islands() {
    const all = groups().slice(0, 5), n = all.length;
    return all.map((g, i) => {
      const off = !g.containers.some((c) => c.state === "running"), part = n === 1 ? 0.5 : i / (n - 1);
      return { id: `other ${i}`, name: g.name, sign: "own", foreign: true, still: true, off, x: n === 1 ? 0.76 : 0.6 + 0.32 * part, near: n === 1 ? 0.5 : 0.2 + 0.6 * part, span: Math.min(0.3, 0.64 / n + 0.02), high: [0.85, 0.55, 0.68, 0.5, 0.6][i], uses: [] };
    });
  }

  return { ask, link, scene, islands };
}
