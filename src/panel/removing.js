// Removing a function, what stays of it, and deleting that for ever (spec: remove).
import { lang, t } from "/words.js";
import { all_of, packages } from "/scenes.js";

// The order in which their islands stand.
const order = ["multimedia", "photos", "files", "music", "audiobooks", "recipes"];

export function removing(k) {
  const { make, button } = k, w = t.rm;
  const link = (to, label, kind = "") => make("a", { class: `button ${kind}`, href: `#${to}` }, label);
  const buttons = (...all) => make("div", { class: "buttons" }, ...all.filter(Boolean));
  const heading = (text) => make("h1", { class: "s" }, text);
  const two = ([one, other]) => make("h1", {}, one, make("br"), other);
  const first = (...all) => make("p", { class: "first" }, ...all);
  const facts = (...all) => [make("div", { class: "facts" }, ...all.map(([name, text]) => make("div", {}, make("h2", {}, name), make("p", {}, text))))];
  const name = (p) => t.packages[p].short;
  const installed = (s) => order.filter((p) => !s.offers.includes(p));
  const back = () => link("services", t.back);

  // What was asked of the server to draw this screen, asked once each time one comes to it.
  let shown = null, asked = false, waiting = false;
  // What is ticked to be deleted, and whether the word is being asked for.
  const ticks = new Set();
  let confirming = false, armed = null;
  // Kept between answers, so that what is being written stays.
  const word = make("input", { type: "text", autocomplete: "off", autocapitalize: "characters", spellcheck: "false", maxlength: w.word.length });
  const written = () => { const v = word.value.toUpperCase(); let n = 0; while (n < v.length && v[n] === w.word[n]) n++; return n; };
  word.addEventListener("input", () => { if (armed) armed.disabled = word.value.toUpperCase() !== w.word; k.drawing(); });

  const owns = (sub) => /^(quit|gone|wipe|data)(-|$)/.test(sub);
  function clear() {
    confirming = false;
    ticks.clear();
    word.value = "";
  }
  // Another screen starts with nothing asked, ticked or written.
  function at(sub) {
    if (sub === shown) return;
    shown = sub;
    asked = false;
    clear();
  }
  // The list of what is left goes away when anything else is done, and then it is asked for again.
  function list(s) {
    if (s.leftovers) asked = false;
    else ask(s, { do: "datalist" });
  }
  function ask(s, order) {
    if (asked || waiting || s.busy) return;
    asked = waiting = true;
    k.want(order)().catch((e) => console.error(e)).finally(() => { waiting = false; k.again(); });
  }
  // While what was asked for does not come: that it is looked at, or that it could not be.
  const looking = (s) => (waiting || s.busy || !asked
    ? [make("p", { class: "load" }, t.doing.other), make("progress")]
    : [make("p", { class: "bad", role: "alert" }, w.not_looked), buttons(button(t.net_again, () => { asked = false; k.again(); }, "main"), back())]);

  const working = (s, kind) => (s.busy && s.work?.order.do === kind ? [make("p", { class: "load" }, t.doing[kind]), make("progress")] : null);
  const failed = (s, kind, p) => (!s.busy && s.work?.order.do === kind && s.work.order.package === p && s.work.state !== "done" && s.work.recent
    ? [make("p", { class: "bad", role: "alert" }, w.failed[kind]), make("details", {}, make("summary", {}, t.details), make("pre", {}, s.work.said))] : []);

  const left = (s, p) => s.leftovers?.removed.find((x) => x.package === p);
  const day = (at) => {
    const d = new Date(at * 1000);
    return d.toDateString() === new Date().toDateString() ? w.today : w.on(d.toLocaleDateString(lang, { day: "numeric", month: "long" }));
  };
  const since = (at) => {
    const d = new Date(at * 1000);
    return d.toDateString() === new Date().toDateString() ? w.since_today : w.since(d.toLocaleDateString(lang, { day: "numeric", month: "long" }));
  };

  // Told by the file of the removal, not by the last thing that was done.
  const half = (s, p) => s.removing === p && !installed(s).includes(p);
  function unfinished(s, p) {
    const run = working(s, "remove");
    if (run) return { top: [two(w.quit[p]), ...run], foot: [] };
    const said = s.work?.order.do === "remove" && s.work.order.package === p ? s.work.said : "";
    return { top: [heading(w.half), first(w.half_why), said ? make("details", {}, make("summary", {}, t.details), make("pre", {}, said)) : null,
      s.busy ? make("p", { class: "fine" }, t.e_busy) : null,
      buttons(s.busy ? null : button(w.finish_remove, k.want_sure({ do: "remove", package: p }), "main"), back())], foot: [] };
  }
  const kept = (s, p) => (s.removed ?? []).some((x) => x.package === p);

  // Which one to remove.
  function which(s) {
    const all = installed(s);
    return { top: [heading(all.length ? w.which : w.none), all.length ? first(w.which_why) : null, buttons(...all.map((p) => link(`services/quit-${p}`, name(p))), back())], foot: [] };
  }

  function quit(s, p) {
    const run = working(s, "remove");
    if (run) return { top: [two(w.quit[p]), ...run], foot: [] };
    if (!installed(s).includes(p)) {
      if (half(s, p)) return unfinished(s, p);
      return { top: kept(s, p) ? [two(w.gone[p]), buttons(link(`services/gone-${p}`, w.see, "main"), back())] : [heading(w.none), buttons(back())], foot: [] };
    }
    ask(s, { do: "removeplan", package: p });
    const plan = !waiting && s.removal?.package === p ? s.removal : null;
    if (!plan) return { top: [two(w.quit[p]), ...looking(s)], foot: [] };
    const stays = plan.stays.map(name);
    return {
      top: [two(w.quit[p]), first(w.quit_why[p], " ", make("b", {}, w.kept[p])), ...failed(s, "remove", p),
        plan.problem ? make("p", { class: "bad" }, t.prevented) : null, plan.problem ? make("ul", { class: "said" }, make("li", {}, plan.problem)) : null,
        buttons(!plan.problem && !s.busy && button(w.take(name(p)), k.want_sure({ do: "remove", package: p }), "main"), link("services", w.leave)),
        s.busy ? make("p", { class: "fine" }, t.e_busy) : null],
      foot: facts([w.goes_title, w.goes[p]],
        [w.stays_title, [stays.length ? `${all_of(stays)}.` : w.stays_server, plan.shared.length ? w.shared(all_of(plan.shared.map(k.role))) : ""].join(" ").trim()],
        [w.data_title, w.data(k.size(plan.bytes))]),
    };
  }

  function gone(s, p) {
    if (installed(s).includes(p)) return { top: [heading(w.is_back(name(p))), buttons(back())], foot: [] };
    if (half(s, p)) return unfinished(s, p);
    if (s.removed && !kept(s, p)) return { top: [two(w.gone[p]), first(w.nothing_kept), buttons(link("add", t.at.add, "main"), back())], foot: [] };
    list(s);
    const one = left(s, p), size = one ? k.size(one.bytes) : null, rest = installed(s).map(name);
    return {
      top: [two(w.gone[p]), first(w.gone_why, size ? " " : "", size ? make("b", {}, w.still(size)) : ""),
        buttons(button(w.add_back, k.plan(p), "main"), link(`services/wipe-${p}`, w.wipe_go))],
      foot: facts([w.again_title, w.again[p]], [w.meanwhile_title, size ? w.meanwhile(size) : w.meanwhile_some], [w.rest_title, rest.length ? w.rest(all_of(rest)) : w.stays_server]),
    };
  }

  function data(s) {
    const all = s.removed ?? [];
    if (!all.length) return { top: [heading(s.removed ? w.nothing_removed : w.not_looked), buttons(back())], foot: [] };
    list(s);
    const total = all.reduce((n, r) => n + (left(s, r.package)?.bytes ?? 0), 0), rest = installed(s).map(name);
    return {
      top: [heading(w.data_heading), first(w.data_why),
        make("ul", { class: "titles" }, ...all.map((r) => {
          const one = left(s, r.package);
          return make("li", {}, make("b", {}, name(r.package)), make("span", {}, one ? `${k.size(one.bytes)}, ${since(r.since)}` : since(r.since)), link(`services/wipe-${r.package}`, w.options));
        })),
        ...(s.leftovers ? [] : looking(s))],
      foot: facts([w.have_again, w.have_again_why], [w.room, s.leftovers ? w.room_all(k.size(total)) : w.meanwhile_some], [w.works, rest.length ? `${all_of(rest)}.` : w.stays_server]),
    };
  }

  const label = (x) => x.name ?? w.kinds[x.kind];
  // Films and series has several things, so they are chosen (R13). Photos and files go as one.
  const chooses = (p) => p === "multimedia";
  // What is said to be deleted.
  const what = (p, chosen) => {
    // Recipes are inside what it keeps of its own, so they are named.
    if (chosen.every((x) => x.kind === "settings") && p !== "recipes") return w.will_settings;
    if (!chooses(p)) return w.will[1][p];
    const films = chosen.some((x) => x.kind === "movie" || x.kind === "series"), settings = chosen.some((x) => x.kind === "settings");
    return films ? (settings ? w.will_all : w.will[1].multimedia) : settings ? w.will_rest : w.will_downloads;
  };

  // The backup that takes them too: offered, under way, made or gone wrong.
  function copy(s, p) {
    const b = s.backup, one = (s.removed ?? []).find((x) => x.package === p);
    if (!b?.key) return { parts: [make("p", { class: "fine" }, w.copy_nowhere, " ", make("a", { href: "#backups" }, t.go_backups))] };
    if (one.copied) return { parts: [make("p", { class: "fine", role: "status" }, w.copy_done(day(one.copied)))] };
    const running = !!b.photos?.running || (s.busy && s.work?.order.do === "copydata");
    if (running) return { running, parts: [make("p", { class: "load" }, w.copy_doing), make("progress"), make("p", { class: "fine" }, t.close_ok)] };
    if (one.copy && b.photos?.soon) return { running: true, parts: [make("p", { class: "load" }, w.copy_soon)] };
    const job = s.work?.order.do === "copydata" && s.work.order.package === p && s.work.state !== "done" && s.work.recent ? s.work.said : "";
    // Asked for and neither made nor under way: it may still be pending, and then it says why.
    const why = job || (one.failed || one.copy ? b.problem || b.photos?.problem || (one.failed ? w.copy_failed : "") : "");
    const again = s.busy ? null : buttons(button(w.copy_first, k.want_sure({ do: "copy", package: p }), "main"));
    return { offered: !s.busy, parts: [why ? make("p", { class: "bad", role: "alert" }, w.copy_failed) : null,
      why ? make("details", {}, make("summary", {}, t.details), make("pre", {}, why)) : null, again].filter(Boolean) };
  }

  // Until when what is deleted is still in the backups (R15). Films and series are in none, their settings are.
  function until(s, p, ids) {
    if (!s.backup?.key || (chooses(p) && !ids.includes("settings"))) return "";
    if (s.removed.find((x) => x.package === p)?.copied) return ` ${w.copy_stays}`;
    return ` ${p === "recipes" ? w.until_recipes(s.backup.kept) : w.until(s.backup.kept)}`;
  }

  function wipe(s, p) {
    const run = working(s, "deletedata");
    if (run) return { top: [heading(w.deleting), ...run], foot: [] };
    if (half(s, p)) return unfinished(s, p);
    if (!s.removed) return { top: [heading(w.not_looked), buttons(back())], foot: [] };
    const done = s.work?.order.do === "deletedata" && s.work.order.package === p && s.work.state === "done" && s.work.recent;
    if (!kept(s, p)) {
      return { top: [heading(done ? w.deleted : w.nothing_left), done ? first(w.deleted_why) : null, buttons(link("services", t.back, "main"), s.removed?.length ? link("services/data", w.see_data) : null)], foot: [] };
    }
    list(s);
    const one = left(s, p);
    if (!one) return { top: [heading(w.forever.join(" ")), ...looking(s)], foot: [] };
    const items = one.items, several = chooses(p), cut = one.deleting ?? [];
    const chosen = several ? items.filter((x) => ticks.has(x.id) || cut.includes(x.id)) : items;
    // Of what was being deleted, what is gone already is named again to end it.
    const ended = cut.filter((id) => !items.some((x) => x.id === id));
    const size = k.size(Math.min(one.bytes, chosen.reduce((n, x) => n + x.bytes, 0)));
    const rest = installed(s).map(name);
    const foot = facts([w.lost_title, w.lost[p]], [w.untouched_title, rest.length ? `${all_of(rest)}.` : w.stays_server], [w.copies_title, `${w.copies[p]}${until(s, p, [...chosen.map((x) => x.id), ...cut])}`]);
    if (!items.length && !cut.length) return { top: [heading(w.nothing_left), buttons(link("services/data", w.see_data, "main"))], foot: [] };
    const said = [cut.length ? make("p", { class: "bad", role: "alert" }, w.cut) : null, done ? make("p", { class: "fine", role: "status" }, w.deleted) : null, ...failed(s, "deletedata", p)];
    if (confirming && !chosen.length && !cut.length) confirming = false;
    if (several && !confirming && items.length) {
      const tick = (x) => make("li", {}, make("label", {},
        make("input", { type: "checkbox", checked: ticks.has(x.id) || cut.includes(x.id), disabled: cut.includes(x.id), onchange: (e) => { if (e.target.checked) ticks.add(x.id); else ticks.delete(x.id); k.again(); } }),
        make("b", {}, label(x), cut.includes(x.id) ? make("small", {}, w.was_going) : null), make("span", {}, k.size(x.bytes))));
      const next = button(chosen.length ? w.delete_size(size) : cut.length ? w.finish : w.delete, () => { confirming = true; word.value = ""; k.again(); }, "main");
      next.disabled = !chosen.length && !cut.length;
      return { top: [heading(w.which_delete), first(w.none_ticked), ...said, make("ul", { class: "ticks" }, ...items.map(tick)), buttons(next, link("services/data", w.delete_none)), make("p", { class: "fine" }, w.before(w.word))].filter(Boolean), foot };
    }
    // The order is made with the touch, and from then on nothing stays ticked or written.
    // Photos and files can be copied first (R11). Films and series do not go in backups.
    // Recipes have no files of their own: the backup of every night is theirs.
    const first_copy = several || p === "recipes" ? null : copy(s, p);
    armed = button(!chosen.length ? w.finish : several ? w.delete_now(size) : w.delete_of[p], k.want_sure(() => {
      const order = { do: "delete", package: p, items: [...chosen.map((x) => x.id), ...ended], word: w.word };
      clear();
      armed.disabled = true;
      return order;
    }), first_copy?.offered ? "" : "main");
    armed.disabled = word.value.toUpperCase() !== w.word;
    return {
      top: [two(w.forever), chosen.length ? first(w.will[0], make("b", {}, size), what(p, chosen)) : first(w.finish_why), ...said, ...(first_copy?.parts ?? []),
        make("label", { class: "word" }, w.type[0], make("b", {}, w.word), w.type[1], word),
        s.busy ? make("p", { class: "fine" }, t.e_busy) : null,
        buttons(s.busy || first_copy?.running ? null : armed, several && items.length ? button(t.cancel, () => { confirming = false; k.again(); }) : link("services/data", t.cancel))].filter(Boolean),
      foot,
    };
  }

  function scene(f) {
    const [kind, p] = f.sub.split("-");
    const page = kind === "data" ? data(f.s) : !p ? which(f.s) : kind === "quit" ? quit(f.s, p) : kind === "gone" ? gone(f.s, p) : wipe(f.s, p);
    return { top: [make("div", { class: "half" }, ...page.top.filter(Boolean))], foot: page.foot };
  }

  // What the drawing shows on these screens: what was removed is under water, and what is
  // being deleted comes undone.
  function islands(f) {
    if (!owns(f.sub)) return null;
    const s = f.s, [kind, p] = f.sub.split("-"), removed = (s.removed ?? []).map((r) => r.package);
    const isle = (of, x, near, span, more = {}) => ({ id: packages[of], name: name(of), sunk: !installed(s).includes(of), still: true, x, near, span, uses: [], ...more });
    if (!p) {
      const all = kind === "data" ? removed : installed(s);
      const places = [[], [[0.74, 0.5, 0.3]], [[0.63, 0.3, 0.24], [0.87, 0.72, 0.2]], [[0.565, 0.17, 0.19], [0.735, 0.5, 0.23], [0.905, 0.84, 0.17]]];
      // More than three share the same stretch of water, each one smaller.
      const many = all.length > 3;
      const at = (i) => places[all.length]?.[i] ?? [0.5 + 0.41 * i / (all.length - 1), 0.08 + 0.84 * i / (all.length - 1), 0.4 / (all.length - 1)];
      return all.map((of, i) => isle(of, ...at(i), many ? { high: 0.6, thin: 0.9 / all.length } : {}));
    }
    let gone = 0;
    if (kind === "wipe") {
      const items = left(s, p)?.items ?? [], total = items.reduce((n, x) => n + x.bytes, 0);
      if (chooses(p) && !confirming) gone = total ? items.reduce((n, x) => n + (ticks.has(x.id) ? x.bytes : 0), 0) / total * 0.94 : 0;
      else gone = written() / w.word.length * 0.94;
    }
    // The one that is spoken of stands in the middle.
    const others = order.filter((o) => o !== p && (installed(s).includes(o) || removed.includes(o)));
    const sides = [[0.565, 0.17, 0.19], [0.905, 0.84, 0.17]];
    // With more than two, half of them at each side of it.
    const half = Math.ceil(others.length / 2);
    const at = (i) => {
      if (others.length <= 2) return sides[i];
      const before = i < half, many = before ? half : others.length - half, n = before ? i : i - half;
      const x = (before ? 0.5 : 0.855) + (before ? 0.11 : 0.075) * (many > 1 ? n / (many - 1) : 0.5);
      return [x, (before ? 0.08 : 0.76) + 0.16 * (many > 1 ? n / (many - 1) : 0.5), 0.15 / many];
    };
    // It goes first: a small screen draws only so many.
    return [isle(p, 0.735, 0.5, 0.23, { lit: kind === "quit", gone }), ...others.map((o, i) => isle(o, ...at(i), others.length > 2 ? { high: 0.6, thin: 0.16 } : {}))];
  }

  return { owns, at, scene, islands };
}
