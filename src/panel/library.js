// Putting music and audiobooks in (docs/specs/small-catalog.md, R9 and R12). Each has its own page.
import { sending } from "/send.js";
import { t } from "/words.js";

// The page of each app.
export const libraries = { songs: "navidrome", books: "audiobookshelf" };

export function library(k, enter) {
  const { make, button } = k, pages = new Map();
  const has = (sub) => k.apps.has(libraries[sub]);
  function page(sub) {
    if (pages.has(sub)) return pages.get(sub);
    const app = libraries[sub], p = { songs: null };
    p.ask = async () => {
      let said;
      try { said = await k.call(`/api/library/${app}`); } catch { return; }
      if (said.songs === p.songs) return;
      p.songs = said.songs;
      k.again();
    };
    p.send = sending({ ask: k.call, enter, library: app, changed: p.ask, here: () => location.hash === `#services/${sub}` });
    pages.set(sub, p);
    return p;
  }
  function scene(sub) {
    const p = page(sub), w = t.lib[sub], app = libraries[sub];
    const [title, why] = p.songs ? [w.full, w.count(p.songs)] : [w.bring, t.lib.empty];
    const facts = [t.lib.phone(w), t.lib.others, w.also].map(([name, say]) => make("div", {}, make("h2", {}, name), make("p", {}, say)));
    return {
      top: [
        make("div", { class: "crumb" }, make("span", {}, w.name)),
        make("div", { class: "half aside" }, make("h1", { class: "s" }, title), make("p", { class: "first" }, why), p.send,
          make("div", { class: "buttons" }, p.songs ? make("a", { class: "button", href: k.apps.get(app), target: "_blank", rel: "noreferrer" }, w.open) : null, make("a", { class: "button", href: "#services" }, t.back))),
      ],
      foot: [make("div", { class: "facts" }, ...facts)],
    };
  }
  // The one island of the page, which grows with what is in it (R12).
  const islands = (sub, name) => [{ id: libraries[sub], name, x: 0.74, high: 0.3 + Math.min((pages.get(sub)?.songs ?? 0) / 300, 0.6), uses: [] }];
  return { has, scene, islands, ask: (sub) => page(sub).ask() };
}
