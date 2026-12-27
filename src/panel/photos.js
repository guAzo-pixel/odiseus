// The photos, inside the panel (docs/specs/photos-inside.md). With thousands of them only the ones near
// the screen are in the page: the height of each month is known from how many it has.
import { drops, el, presser, set_of, sink, tool, whole } from "/shell.js";
import { lang, t } from "/words.js";

const GAP = 6, HEAD = 56;
// How wide each one is, more or less, and the fewest in a row. It is kept in this browser.
const sizes = { small: [112, 4], normal: [170, 3], large: [280, 2] }, key = "odiseus-photos";
let size = "normal";
try { const kept = localStorage.getItem(key); if (Object.hasOwn(sizes, kept)) size = kept; } catch { /* private window */ }

// Immich gives the hour of the place where it was taken as hours from UTC.
function when([, at, hours]) {
  const d = new Date(`${at.replace(/Z$/, "")}Z`);
  d.setTime(d.getTime() + (hours ?? 0) * 3600000);
  return d;
}
const dated = (one, how) => { const d = when(one); return isNaN(d) ? "" : d.toLocaleString(lang, { ...how, timeZone: "UTC" }); };
const seconds = (v) => (typeof v === "number" ? v / 1000 : typeof v === "string" ? v.split(":").reduce((all, n) => all * 60 + Number(n), 0) : 0);
const lasts = (v) => { const s = Math.round(seconds(v)); return s > 0 ? `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` : ""; };

// The app may be starting. Anything else is not solved by asking often.
const pause = (e) => (e.message === "photos" ? 4000 : 30000);

// `ask` is how the page calls the server, `trouble` what is shown when it cannot, and `enter` what to do without a session.
// With `bin` they are those in the trash, and `days` is told how long they stay there.
export function photos({ ask, trouble, enter, bin = false, days = () => {} }) {
  const from = bin ? "/api/photos/bin" : "/api/photos", home = bin ? "photos/bin" : "photos";
  const box = el("div", "photos"), said = el("div", "", el("progress")), field = el("div", "field");
  field.setAttribute("role", "group");
  field.setAttribute("aria-label", bin ? t.bin_title : t.at.photos);
  const tools = el("div", "tools"), note = el("div", "note");
  note.setAttribute("role", "status");
  const low = el("div", "water");
  low.dataset.sea = "";
  box.append(tools, note, said, field, low);
  // Each month: its name, how many, which number is its first, where it begins, and its photos when they are known.
  let months = [], total = 0, columns = 1, side = 1, at = 0, drawn = "", here = false, asking = false, clock = 0;
  // Which one is open, or has the focus: its number changes when others come or go.
  let seen = null;
  const tiles = new Map(), heads = new Map();

  // Those that are chosen, each with its month, or nothing while one is not choosing.
  let picked = null, last = null;
  // If only the videos or the favorites are seen, and how the server is asked for them.
  let only = "", none = true, newly = new Set();
  const query = (how) => (how ? `?only=${how}` : "");
  // How many go in one order.
  const MOST = 1000;

  const month_of = (n) => months.findLast((m) => m.first <= n);
  const one = (n) => { const m = month_of(n); return m?.all?.[n - m.first]; };
  const top_of = (n) => { const m = month_of(n); return m.top + HEAD + Math.floor((n - m.first) / columns) * (side + GAP); };

  function measure() {
    const wide = field.clientWidth;
    if (!wide) return false;
    const [about, least] = sizes[size];
    columns = Math.max(least, Math.floor((wide + GAP) / (about + GAP)));
    side = (wide - GAP * (columns - 1)) / columns;
    let top = 0;
    for (const m of months) { m.top = top; top += HEAD + Math.ceil(m.count / columns) * (side + GAP) + 18; }
    field.style.height = `${top}px`;
    return true;
  }

  // A month is asked for when it is about to be seen. One that fails is tried again on moving.
  const load = (m) => (m.asked ??= ask(`${from}/month/${m.name}${query(m.how)}`).then((all) => {
    m.all = all;
    m.old = false;
    prune(m.name, new Set(all.map((x) => x[0])));
    // Somebody added or removed one meanwhile: the list of the months is not good any more.
    if (all.length !== m.count) { m.count = all.length; number(); measure(); }
    place();
    paint();
  }, (e) => { m.asked = null; throw e; }));
  function number() { total = 0; for (const m of months) { m.first = total; total += m.count; } }

  // Gives the open one its number of now. If it is gone, the one that took its place is seen.
  function place() {
    if (!seen) return;
    const m = months.find((x) => x.name === seen.month), i = m?.all?.findIndex((x) => x[0] === seen.id) ?? -1;
    if (i >= 0) { at = m.first + i; seen.i = i; if (large.open) label(); return; }
    if (m && (!m.all || m.old)) return;
    // In its own month, if something is left there.
    if (m) at = m.first + Math.min(seen.i, m.count - 1);
    seen = null;
    at = Math.min(at, Math.max(total - 1, 0));
    if (large.open && total) see();
  }
  const remember = () => { const what = one(at); seen = what ? { month: month_of(at).name, id: what[0], i: at - month_of(at).first } : null; };

  const press = presser((e) => failed(e), () => bar());
  // What happened goes where one is looking.
  const say = (...what) => { note.replaceChildren(); told.replaceChildren(); (large.open ? told : note).replaceChildren(...what); if (what.length && document.activeElement === document.body) (large.open ? close : pick).focus({ preventScroll: true }); };
  const failed = (e) => (e.message === "enter" ? enter() : say(el("p", "", e.message === "photos" ? t.gallery_wait : t[`e_${e.message}`] ?? t.e_failed)));
  const num = (n) => n.toLocaleString(lang);

  // Choosing several.
  const many = el("p");
  many.setAttribute("role", "status");
  const pick = press(t.pick, () => { if (picked) return unpick(); picked = new Map(); last = null; say(); bar(); paint(); stop.focus({ preventScroll: true }); });
  const stop = press(t.cancel, () => unpick());
  const chosen = () => [...picked.keys()];
  const doing = bin
    ? [press(t.bin_back, () => change(chosen), "main")]
    : [press(t.original, () => bring(chosen())), press(t.photos_fav, () => mark(chosen())), press(t.delete, () => change(chosen))];
  const some = el("div", "some", many, el("div", "buttons", ...doing, stop));
  // The bar of the page. In the trash there is only one thing to do.
  const kit = el("div", "kit");
  function to_month(m) {
    at = m.first;
    scrollTo(0, scrollY + field.getBoundingClientRect().top + m.top - 90);
    paint();
  }
  const seen_month = () => { const y = 100 - field.getBoundingClientRect().top; return months.findLast((m) => m.top <= y) ?? months[0]; };
  const named = (m, how) => new Date(`${m.name}-15T12:00:00Z`).toLocaleDateString(lang, { timeZone: "UTC", ...how });
  const dates = drops(tool(el("button"), "date", matchMedia("(min-width: 56.3125em)").matches ? t.photos_date : t.tools.date, t.photos_date), () => [...new Set(months.map((m) => m.name.slice(0, 4)))].map((year) => months.filter((m) => m.name.startsWith(year))).map((all) =>
    set_of(all[0].name.slice(0, 4), ...all.map((m) => { const b = press("", () => to_month(m)); b.append(el("span", "", named(m, { month: "long" })), el("small", "", num(m.count))); return b; }))));
  const wide = drops(tool(el("button"), "big", t.tools.size), () => [set_of("", ...Object.keys(sizes).map((x) => {
    const b = press(t.photos_sizes[x], () => { const m = seen_month(); size = x; try { localStorage.setItem(key, x); } catch { /* private window */ } measure(); to_month(m); });
    b.setAttribute("aria-pressed", size === x);
    return b;
  }))]);
  const filters = ["videos", "favorites"].map((x) => { const b = tool(press("", () => filter(x)), x, t.tools[x]); b.setAttribute("aria-pressed", "false"); return b; });
  async function filter(x) {
    only = only === x ? "" : x;
    filters.forEach((b, i) => b.setAttribute("aria-pressed", only === ["videos", "favorites"][i]));
    if (picked) unpick();
    say();
    // Nothing of what was seen before stays, also if the server does not answer. The videos are looked
    // for month by month, and that can take a while.
    const begin = () => {
      [months, total, drawn, at, seen] = [[], 0, "", 0, null];
      for (const all of [tiles, heads]) { for (const e of all.values()) { clearTimeout(e.later); e.remove(); } all.clear(); }
      field.hidden = true;
      said.replaceChildren(el("progress"));
      bar();
    };
    begin();
    scrollTo(0, 0);
    if (asking) { while (asking) await new Promise((ok) => setTimeout(ok, 50)); begin(); }
    await look();
  }
  if (bin) tools.append(pick);
  else { const gone = el("a", "button"); gone.href = "#photos/bin"; kit.append(dates, ...filters, wide, tool(pick, "pick", t.tools.pick, t.pick), tool(gone, "bin", t.tools.bin, t.photos_more)); }
  tools.append(some);
  function bar() {
    pick.hidden = !total || (bin && !!picked);
    dates.hidden = wide.hidden = !total;
    for (const b of filters) b.hidden = none;
    if (!bin) pick.setAttribute("aria-pressed", !!picked);
    some.hidden = !picked;
    tools.classList.toggle("on", !!picked);
    if (!picked) return;
    const text = picked.size ? t.picked(num(picked.size), picked.size) : t.pick_now;
    if (many.textContent !== text) many.textContent = text;
    for (const b of doing) b.disabled = !picked.size;
  }
  function unpick() { const on = tools.contains(document.activeElement); picked = null; bar(); paint(); if (on) pick.focus({ preventScroll: true }); }
  // One that is not here any more is not chosen.
  function prune(month, ids) { if (!picked) return; for (const [id, m] of picked) if (m === month && !ids.has(id)) picked.delete(id); bar(); }
  // What is chosen, deleted or opened is told by its id and never by its number, which changes when
  // others come or go. Its number of now, once its month is known, or -1 if it is gone.
  async function where(id, month) {
    for (;;) {
      const m = months.find((x) => x.name === month);
      if (!m) return -1;
      if (m.all && !m.old) { const i = m.all.findIndex((x) => x[0] === id); return i < 0 ? -1 : m.first + i; }
      await load(m);
    }
  }
  async function toggle(id, month, range) {
    let ids = [[id, month]];
    const start = range && last?.id !== id ? last : null;
    last = { id, month };
    for (;;) {
      const b = await where(id, month), a = start ? await where(start.id, start.month) : b;
      if (!picked) return;
      // It went away meanwhile: it is not chosen, and neither is the one that took its place.
      if (b < 0) return void paint();
      if (a < 0) break;
      const from = Math.min(a, b), to = Math.max(a, b), all = months.filter((m) => m.first <= to && m.first + m.count > from);
      const not = all.find((m) => !m.all || m.old);
      if (not) { await load(not); continue; }
      // The numbers can have changed while the last one was read. From here on nothing waits.
      if (one(b)?.[0] !== id || (start && one(a)?.[0] !== start.id)) continue;
      ids = all.flatMap((m) => m.all.filter((_, i) => m.first + i >= from && m.first + i <= to).map((x) => [x[0], m.name]));
      break;
    }
    const off = !start && picked.has(id);
    for (const [x, m] of ids) {
      if (off) picked.delete(x);
      else if (picked.size < MOST || picked.has(x)) picked.set(x, m);
      else { say(el("p", "", t.pick_most(num(MOST)))); break; }
    }
    bar();
    paint();
  }

  // The originals: one as it is, several in one file.
  async function bring(ids) {
    const a = el("a");
    a.href = ids.length === 1 ? `/api/photos/original/${ids[0]}` : `/api/photos/zip/${(await ask("/api/photos/zip", { ids })).id}`;
    a.download = "";
    a.hidden = true;
    document.body.append(a);
    a.click();
    a.remove();
    unpick();
    say(el("p", "", t.bring_on));
  }
  async function fresh() { while (asking) await new Promise((ok) => setTimeout(ok, 50)); await look(); }
  // To the trash, or out of it. It asks once before deleting, and says for how long it can be got back.
  async function change(which, undo = false) {
    const back = bin || undo;
    let ids = which(), n = ids.length;
    if (!n) return;
    if (!back) {
      const looking = large.open, first = ids[0], { days } = await ask("/api/photos/bin/months");
      // One can have gone on to another photo, or chosen others, while that came.
      if (looking !== large.open || (!looking && !picked)) return;
      ids = which();
      n = ids.length;
      if (!n || (looking && ids[0] !== first)) return;
      if (!confirm(t.bin_sure(num(n), n, num(days)))) return;
    }
    const open = large.open && seen, touched = new Set([...(picked?.values() ?? []), open?.month]);
    try { await ask(`/api/photos/${back ? "restore" : "delete"}`, { ids }); } catch (e) {
      // Some may not be there any more, or it may be half done: what there is now is seen, and chosen.
      await fresh();
      for (const m of months.filter((x) => touched.has(x.name))) await load(m).catch(() => {});
      throw e;
    }
    const drawn_of = () => (large.open ? [] : ids.map((id) => tiles.get(id)).filter(Boolean));
    if (!back) await sink(drawn_of());
    if (picked) unpick();
    await fresh();
    const m = open && months.find((x) => x.name === open.month);
    if (m) await load(m).catch(() => {});
    if (large.open && !total) { history.back(); await new Promise((ok) => large.addEventListener("close", ok, { once: true })); }
    if (undo) sink(drawn_of(), true);
    say(el("p", "", (back ? t.bin_out : t.bin_in)(num(n), n)), back ? "" : press(t.undo, () => change(() => ids, true)));
  }

  const known = (id) => { for (const m of months) { const x = m.all?.find((y) => y[0] === id); if (x) return x; } };
  // Favorites, or not any more if all of them were.
  async function mark(ids) {
    if (!ids.length) return;
    const on = !ids.every((id) => known(id)?.[5]), open = large.open && seen;
    try { await ask("/api/photos/favorite", { ids, on }); } catch (e) { await fresh(); throw e; }
    for (const id of ids) { const x = known(id); if (x) x[5] = on; }
    if (picked) unpick();
    if (only === "favorites" && !on) {
      await fresh();
      const m = open && months.find((x) => x.name === open.month);
      if (m) await load(m).catch(() => {});
      if (large.open && !total) { history.back(); await new Promise((ok) => large.addEventListener("close", ok, { once: true })); }
    }
    loved();
    paint();
    say(el("p", "", (on ? t.fav_in : t.fav_out)(num(ids.length), ids.length)));
  }

  // One that is still being prepared, or an app that is starting, has no small picture yet: later, then.
  function picture(b, id, wait = 3000) {
    const img = el("img");
    img.alt = "";
    img.decoding = "async";
    img.addEventListener("error", () => { img.remove(); b.later = setTimeout(() => { if (here && b.isConnected) picture(b, id, Math.min(wait * 2, 60000)); }, wait); });
    img.src = `/api/photos/small/${id}`;
    b.prepend(img);
  }
  function tile(n, what) {
    const b = el("button", "photo");
    b.type = "button";
    Object.assign(b.dataset, { n, id: what[0], month: month_of(n).name });
    picture(b, what[0]);
    if (what[3]) b.append(el("span", "lasts", `▶ ${lasts(what[4])}`));
    b.setAttribute("aria-label", `${what[3] ? t.video : t.photo}, ${dated(what, { dateStyle: "long", timeStyle: "short" })}`);
    return b;
  }
  // In the page they go in their order too, for who hears it: the months may come in another one.
  const put = (e) => { const last = [...field.children].findLast((x) => Number(x.dataset.n) < Number(e.dataset.n)); if (last) last.after(e); else field.prepend(e); };
  function paint() {
    if (!here || !months.length || !measure()) return;
    const up = field.getBoundingClientRect().top, from = -up - innerHeight, to = -up + innerHeight * 2, keep = new Set(), titles = new Set();
    for (const m of months) {
      const high = HEAD + Math.ceil(m.count / columns) * (side + GAP);
      if (m.top > to || m.top + high < from) continue;
      titles.add(m.name);
      let h = heads.get(m.name);
      if (!h) { h = el("h2", "", new Date(`${m.name}-01T12:00:00Z`).toLocaleDateString(lang, { month: "long", year: "numeric", timeZone: "UTC" })); heads.set(m.name, h); h.dataset.n = m.first - 0.5; put(h); }
      h.dataset.n = m.first - 0.5;
      h.style.top = `${m.top}px`;
      if (!m.all || m.old) load(m).catch(() => {});
      // While it is read again, those that were seen stay.
      if (!m.all) { for (const [id, b] of tiles) if (b.dataset.month === m.name) keep.add(id); continue; }
      const row = (y) => Math.floor((y - m.top - HEAD) / (side + GAP));
      const first = Math.max(0, row(from)) * columns, last = Math.min(m.all.length, (row(to) + 1) * columns);
      for (let i = first; i < last; i++) {
        const what = m.all[i], n = m.first + i;
        keep.add(what[0]);
        let b = tiles.get(what[0]);
        if (!b) { b = tile(n, what); tiles.set(what[0], b); put(b); }
        b.dataset.n = n;
        b.tabIndex = n === at ? 0 : -1;
        b.classList.toggle("loved", !!what[5]);
        b.classList.toggle("fresh", newly.has(what[0]));
        if (picked) b.setAttribute("aria-pressed", picked.has(what[0])); else b.removeAttribute("aria-pressed");
        Object.assign(b.style, { top: `${top_of(n)}px`, left: `${(i % columns) * (side + GAP)}px`, width: `${side}px`, height: `${side}px` });
      }
    }
    let lost = false;
    for (const [id, b] of tiles) {
      if (keep.has(id)) continue;
      const m = months.find((x) => x.name === b.dataset.month), i = m?.all?.findIndex((x) => x[0] === id) ?? -1, on = b === document.activeElement;
      // The one with the focus stays though it is far, if it is still among the photos.
      if (on && m && (i >= 0 || !m.all || m.old)) {
        if (i >= 0) { b.dataset.n = m.first + i; Object.assign(b.style, { top: `${top_of(m.first + i)}px`, left: `${(i % columns) * (side + GAP)}px` }); }
        continue;
      }
      lost ||= on;
      b.remove();
      tiles.delete(id);
    }
    if (lost) ([...tiles.values()].find((b) => Number(b.dataset.n) === at) ?? pick).focus({ preventScroll: true });
    for (const [name, h] of heads) if (!titles.has(name)) { h.remove(); heads.delete(name); }
    // With the keyboard one always gets to the first that is seen.
    if (![...tiles.values()].some((b) => b.tabIndex === 0)) [...tiles.values()].sort((a, b) => a.dataset.n - b.dataset.n).find((b) => b.getBoundingClientRect().top >= 0)?.setAttribute("tabindex", "0");
  }
  let soon = 0;
  const later = () => { if (here) soon ||= requestAnimationFrame(() => { soon = 0; paint(); }); };
  addEventListener("scroll", later, { passive: true });
  addEventListener("resize", later);

  // The ones that were just uploaded, all of them with a mark, and the first one in sight.
  async function show(ids, month) {
    try {
      if (only) await filter(only);
      while (asking) await new Promise((ok) => setTimeout(ok, 50));
      if (!months.some((m) => m.name === month)) await look();
      newly = new Set(ids);
      // One that was deleted meanwhile leaves its place to the next one.
      let n = -1;
      for (const id of ids) if ((n = await where(id, month)) >= 0) break;
      if (n >= 0) await to(n);
      paint();
    } catch (e) { failed(e); }
  }
  async function to(n) {
    if (!total) return;
    at = Math.min(Math.max(n, 0), total - 1);
    seen = null;
    await load(month_of(at)).catch(() => {});
    remember();
    const y = field.getBoundingClientRect().top + top_of(at);
    if (y < 90 || y + side > innerHeight - 80) scrollBy(0, y - innerHeight / 2 + side / 2);
    paint();
    [...tiles.values()].find((b) => Number(b.dataset.n) === at)?.focus({ preventScroll: true });
  }
  field.addEventListener("keydown", async (e) => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns, Home: -total, End: total }[e.key];
    if (!step || e.ctrlKey || e.altKey || e.metaKey || !e.target.dataset.n) return;
    e.preventDefault();
    const { id, month, n } = e.target.dataset, now = await where(id, month).catch(() => -1);
    to((now < 0 ? Number(n) : now) + step);
  });
  // Moving one with the mouse would give its small picture as a file.
  field.addEventListener("dragstart", (e) => e.preventDefault());
  field.addEventListener("click", async (e) => {
    const b = e.target.closest(".photo");
    if (!b) return;
    const { id, month } = b.dataset;
    if (picked) return void toggle(id, month, e.shiftKey).catch(failed);
    const n = await where(id, month).catch(() => Number(b.dataset.n));
    if (n < 0) return paint();
    at = n;
    remember();
    // An address of its own, so that Back closes it. Which one it is does not go in the address.
    location.hash = bin ? "photos/bin-one" : "photos/one";
  });

  box.addEventListener("keydown", (e) => { if (e.key === "Escape" && picked && !large.open) unpick(); });

  // One, whole.
  const { large, stage, title: date, count, get, close, acts, ends } = whole((n) => go(n), t.photo_before, t.photo_after);
  large.setAttribute("aria-label", t.photo);
  const away = press(bin ? t.bin_back : t.delete, () => change(() => (shown ? [shown] : [])), "word"), told = el("div", "told");
  const fav = press("", () => (shown ? mark([shown]) : null));
  const loved = () => { const on = !!known(shown)?.[5]; tool(fav, "favorites", "", on ? t.photos_unfav : t.photos_fav); fav.setAttribute("aria-pressed", on); };
  told.setAttribute("role", "status");
  acts.prepend(...(bin ? [] : [fav]), away);
  large.append(told);
  // The id of the one on the screen, and of no other.
  let turn = 0, shown = null;
  function label() {
    ends(at <= 0, at >= total - 1);
    count.textContent = `${(at + 1).toLocaleString(lang)} / ${total.toLocaleString(lang)}`;
  }
  async function see(again) {
    const mine = ++turn;
    label();
    const nothing = (text) => stage.replaceChildren(el("p", "", text));
    // It cannot be seen now: why, and it is tried again. The same said twice keeps the focus.
    const fail = (e) => {
      if (mine !== turn) return;
      if (e.message === "enter") return void enter();
      const why = trouble(e, () => see(true));
      if (why.textContent !== stage.textContent) stage.replaceChildren(why);
      setTimeout(() => { if (mine === turn && large.open) see(true); }, pause(e));
    };
    // The page is not told if what fails is the server: it asks again.
    const broken = async (url, text) => {
      const r = await fetch(url, { headers: { Range: "bytes=0-0" } }).catch(() => null);
      if (mine !== turn) return;
      const why = !r ? "net" : r.status === 401 ? "enter" : r.status === 503 ? "photos" : "";
      if (why) fail(new Error(why)); else nothing(text);
    };
    // What was there stops, or a video would go on.
    if (!again) { stage.replaceChildren(); date.textContent = ""; shown = null; }
    seen = null;
    if (!one(at)) try { await load(month_of(at)); } catch (e) { return fail(e); }
    if (mine !== turn) return;
    remember();
    const what = one(at);
    shown = what?.[0] ?? null;
    get.hidden = away.hidden = fav.hidden = !what;
    loved();
    if (what) get.href = `/api/photos/original/${what[0]}`;
    const url = (how) => `/api/photos/${how}/${what[0]}`;
    if (!what) return nothing(t.photo_not);
    date.textContent = dated(what, { dateStyle: "full", timeStyle: "short" });
    if (what[3]) {
      const video = el("video");
      Object.assign(video, { controls: true, autoplay: true, playsInline: true, poster: url("large"), src: url("video") });
      video.addEventListener("error", () => { if (mine === turn) broken(url("video"), t.video_not); });
      stage.replaceChildren(video);
    } else {
      // The small one, that is here already, until the large one comes.
      const small = el("img", "small"), img = el("img");
      small.src = url("small"); small.alt = "";
      img.alt = `${t.photo}, ${date.textContent}`;
      img.addEventListener("load", () => small.remove());
      img.addEventListener("error", () => { if (mine === turn) broken(url("large"), t.photo_not); });
      img.src = url("large");
      stage.replaceChildren(small, img);
    }
    for (const n of [at + 1, at - 1]) { const next = one(n); if (next && !next[3]) new Image().src = `/api/photos/large/${next[0]}`; }
  }
  async function go(step) {
    // While its month is being read again its number is not sure.
    const m = seen && months.find((x) => x.name === seen.month);
    if (m && (!m.all || m.old)) {
      const { id } = seen;
      await load(m).catch(() => {});
      // It was deleted elsewhere, and the next one is already in its place.
      if (step > 0 && !m.old && !m.all.some((x) => x[0] === id)) return;
    }
    if (!large.open || at + step < 0 || at + step >= total) return;
    at += step;
    told.replaceChildren();
    see();
  }
  let down = null;
  stage.addEventListener("pointerdown", (e) => { down = e.isPrimary && e.target.tagName !== "VIDEO" ? [e.clientX, e.clientY] : null; });
  stage.addEventListener("pointerup", (e) => {
    if (!down) return;
    const x = e.clientX - down[0], y = e.clientY - down[1];
    down = null;
    if (Math.abs(x) > 45 && Math.abs(x) > Math.abs(y) * 1.5) go(x < 0 ? 1 : -1);
  });
  stage.addEventListener("dragstart", (e) => e.preventDefault());
  box.append(large);

  async function look() {
    if (asking) return;
    asking = true;
    const asked_for = only;
    try {
      const all = await ask(`${from}/months${query(asked_for)}`).then((got) => { if (bin) days(got.days); return bin ? got.months : got; }), now = JSON.stringify(all);
      said.replaceChildren();
      // With the same count there may be others: they are read again when they are near.
      for (const m of months) { m.old = true; m.asked = null; }
      if (now !== drawn) {
        const old = new Map(months.map((m) => [m.name, m]));
        for (const m of new Set(picked?.values())) if (!all.some(([name]) => name === m)) prune(m, new Set());
        months = all.map(([name, count]) => (old.get(name)?.count === count && old.get(name).how === asked_for ? old.get(name) : { name, count, how: asked_for }));
        drawn = now;
        number();
        place();
        at = Math.min(at, Math.max(total - 1, 0));
        if (large.open && total) label();
      }
      field.hidden = !total;
      none = !total && !asked_for;
      if (!total) said.replaceChildren(el("p", "", bin ? t.bin_empty : asked_for ? t.photos_empty_of[asked_for] : t.photos_empty));
      bar();
      paint();
      for (const [id, b] of tiles) if (!b.querySelector("img")) { clearTimeout(b.later); picture(b, id); }
    } catch (e) {
      // It never says that there are none if it could not look.
      if (e.message === "enter") return void enter();
      days(0);
      field.hidden = true;
      picked = null;
      bar();
      for (const b of [pick, dates, wide, ...filters]) b.hidden = true;
      // The same again does not take the focus away from its button.
      const why = trouble(e, look);
      if (why.textContent !== said.textContent) said.replaceChildren(why);
      clearTimeout(clock);
      clock = setTimeout(() => { if (here && !document.hidden) look(); }, pause(e));
    } finally { asking = false; }
  }
  bar();
  return {
    // Something changed in the app.
    box, kit, show, again() { if (here) look(); },
    // Called when the address changes.
    at(on, open) {
      here = on;
      if (on) { paint(); look(); }
      else { newly = new Set(); if (picked) unpick(); note.replaceChildren(); }
      if (open && !total) return void history.replaceState(null, "", `#${home}`);
      if (open && !large.open) { large.showModal(); close.focus(); see(); }
      else if (!open && large.open) { turn++; stage.replaceChildren(); told.replaceChildren(); large.close(); to(at); }
    },
  };
}
