// The photos, inside the panel (docs/specs/photos-inside.md). With thousands of them only the ones near
// the screen are in the page: the height of each month is known from how many it has.
import { lang, t } from "/words.js";

const el = (tag, cls = "", ...children) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...children);
  return e;
};
const GAP = 6, HEAD = 56;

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
  box.append(tools, note, said, field);
  // Each month: its name, how many, which number is its first, where it begins, and its photos when they are known.
  let months = [], total = 0, columns = 1, side = 1, at = 0, drawn = "", here = false, asking = false, clock = 0;
  // Which one is open, or has the focus: its number changes when others come or go.
  let seen = null;
  const tiles = new Map(), heads = new Map();

  // Those that are chosen, each with its month, or nothing while one is not choosing.
  let picked = null, last = null;
  // How many go in one order.
  const MOST = 1000;

  const month_of = (n) => months.findLast((m) => m.first <= n);
  const one = (n) => { const m = month_of(n); return m?.all?.[n - m.first]; };
  const top_of = (n) => { const m = month_of(n); return m.top + HEAD + Math.floor((n - m.first) / columns) * (side + GAP); };

  function measure() {
    const wide = field.clientWidth;
    if (!wide) return false;
    columns = Math.max(3, Math.floor((wide + GAP) / (170 + GAP)));
    side = (wide - GAP * (columns - 1)) / columns;
    let top = 0;
    for (const m of months) { m.top = top; top += HEAD + Math.ceil(m.count / columns) * (side + GAP) + 18; }
    field.style.height = `${top}px`;
    return true;
  }

  // A month is asked for when it is about to be seen. One that fails is tried again on moving.
  const load = (m) => (m.asked ??= ask(`${from}/month/${m.name}`).then((all) => {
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
    if (i >= 0) { at = m.first + i; if (large.open) label(); return; }
    if (m && (!m.all || m.old)) return;
    seen = null;
    at = Math.min(at, Math.max(total - 1, 0));
    if (large.open && total) see();
  }
  const remember = () => { const what = one(at); seen = what ? { month: month_of(at).name, id: what[0] } : null; };

  const press = (label, action, cls = "") => {
    const b = el("button", cls, label);
    b.type = "button";
    b.addEventListener("click", async () => { if (b.disabled) return; b.disabled = true; try { await action(); } catch (e) { failed(e); } finally { b.disabled = false; bar(); } });
    return b;
  };
  // What happened goes where one is looking.
  const say = (...what) => { note.replaceChildren(); told.replaceChildren(); (large.open ? told : note).replaceChildren(...what); };
  const failed = (e) => (e.message === "enter" ? enter() : say(el("p", "", e.message === "photos" ? t.gallery_wait : t[`e_${e.message}`] ?? t.e_failed)));
  const num = (n) => n.toLocaleString(lang);

  // Choosing several.
  const many = el("p");
  many.setAttribute("role", "status");
  const pick = press(t.pick, () => { picked = new Map(); last = null; say(); bar(); paint(); stop.focus({ preventScroll: true }); });
  const stop = press(t.cancel, () => unpick());
  const chosen = () => [...picked.keys()];
  const doing = bin
    ? [press(t.bin_back, () => change(chosen()), "main")]
    : [press(t.original, () => bring(chosen())), press(t.delete, () => change(chosen()))];
  const some = el("div", "some", many, el("div", "buttons", ...doing, stop));
  tools.append(pick, some);
  function bar() {
    pick.hidden = !!picked || !total;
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
  async function toggle(n, range) {
    const id = one(n)?.[0];
    if (!id) return;
    const start = range && last ? tiles.get(last)?.dataset.n ?? null : null, on = !picked.has(id);
    last = id;
    let [a, b] = start === null ? [n, n] : [Math.min(n, Number(start)), Math.max(n, Number(start))];
    for (; a <= b; a++) {
      if (!one(a)) await load(month_of(a)).catch(() => {});
      const x = one(a);
      if (!picked || !x) break;
      if (start === null && !on) picked.delete(x[0]);
      else if (picked.size < MOST || picked.has(x[0])) picked.set(x[0], month_of(a).name);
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
  // To the trash, or out of it. It asks once before deleting, and says for how long it can be got back.
  async function change(ids, undo = false) {
    const back = bin || undo, n = ids.length;
    if (!back) {
      const { days } = await ask("/api/photos/bin/months");
      if (!confirm(t.bin_sure(num(n), n, num(days)))) return;
    }
    await ask(`/api/photos/${back ? "restore" : "delete"}`, { ids });
    if (picked) unpick();
    const open = large.open && seen;
    while (asking) await new Promise((ok) => setTimeout(ok, 50));
    await look();
    const m = open && months.find((x) => x.name === open.month);
    if (m) await load(m).catch(() => {});
    if (large.open && !total) { history.back(); await new Promise((ok) => large.addEventListener("close", ok, { once: true })); }
    say(el("p", "", (back ? t.bin_out : t.bin_in)(num(n), n)), back ? "" : press(t.undo, () => change(ids, true)));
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
    b.dataset.n = n;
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
      if (!m.all) continue;
      const row = (y) => Math.floor((y - m.top - HEAD) / (side + GAP));
      const first = Math.max(0, row(from)) * columns, last = Math.min(m.all.length, (row(to) + 1) * columns);
      for (let i = first; i < last; i++) {
        const what = m.all[i], n = m.first + i;
        keep.add(what[0]);
        let b = tiles.get(what[0]);
        if (!b) { b = tile(n, what); tiles.set(what[0], b); put(b); }
        b.dataset.n = n;
        b.tabIndex = n === at ? 0 : -1;
        if (picked) b.setAttribute("aria-pressed", picked.has(what[0])); else b.removeAttribute("aria-pressed");
        Object.assign(b.style, { top: `${top_of(n)}px`, left: `${(i % columns) * (side + GAP)}px`, width: `${side}px`, height: `${side}px` });
      }
    }
    for (const [id, b] of tiles) if (!keep.has(id) && b !== document.activeElement) { b.remove(); tiles.delete(id); }
    for (const [name, h] of heads) if (!titles.has(name)) { h.remove(); heads.delete(name); }
    // With the keyboard one always gets to the first that is seen.
    if (![...tiles.values()].some((b) => b.tabIndex === 0)) [...tiles.values()].sort((a, b) => a.dataset.n - b.dataset.n).find((b) => b.getBoundingClientRect().top >= 0)?.setAttribute("tabindex", "0");
  }
  let soon = 0;
  const later = () => { if (here) soon ||= requestAnimationFrame(() => { soon = 0; paint(); }); };
  addEventListener("scroll", later, { passive: true });
  addEventListener("resize", later);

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
  field.addEventListener("keydown", (e) => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns, Home: -total, End: total }[e.key];
    if (!step || e.ctrlKey || e.altKey || e.metaKey || !e.target.dataset.n) return;
    e.preventDefault();
    to(Number(e.target.dataset.n) + step);
  });
  // Moving one with the mouse would give its small picture as a file.
  field.addEventListener("dragstart", (e) => e.preventDefault());
  field.addEventListener("click", (e) => {
    const b = e.target.closest(".photo");
    if (!b) return;
    at = Number(b.dataset.n);
    if (picked) return void toggle(at, e.shiftKey);
    remember();
    // An address of its own, so that Back closes it. Which one it is does not go in the address.
    location.hash = bin ? "photos/bin-one" : "photos/one";
  });

  box.addEventListener("keydown", (e) => { if (e.key === "Escape" && picked && !large.open) unpick(); });

  // One, whole.
  const large = el("dialog", "large"), stage = el("div", "stage"), date = el("p"), count = el("span", "soft");
  const act = (label, sign, action) => { const b = el("button", "", sign); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.addEventListener("click", action); return b; };
  const close = act(t.close, "✕", () => history.back()), before = act(t.photo_before, "‹", () => go(-1)), after = act(t.photo_after, "›", () => go(1));
  before.classList.add("before"); after.classList.add("after");
  date.setAttribute("role", "status");
  large.setAttribute("aria-label", t.photo);
  // The original, as it was uploaded.
  const get = el("a", "button", "↓");
  get.setAttribute("aria-label", t.original);
  get.title = t.original;
  get.setAttribute("download", "");
  const away = press(bin ? t.bin_back : t.delete, () => (one(at) ? change([one(at)[0]]) : null), "word"), told = el("div", "told");
  told.setAttribute("role", "status");
  large.append(el("div", "top", el("div", "", date, count), el("div", "acts", away, get, close)), stage, before, after, told);
  let turn = 0;
  function label() {
    // A button that goes away leaves the focus on the other one, or the keys would not be heard.
    const first = at <= 0, last = at >= total - 1, on = document.activeElement;
    const lost = (first && on === before) || (last && on === after);
    before.hidden = first; after.hidden = last;
    if (lost) (first && last ? close : first ? after : before).focus();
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
    if (!again) { stage.replaceChildren(); date.textContent = ""; }
    seen = null;
    if (!one(at)) try { await load(month_of(at)); } catch (e) { return fail(e); }
    if (mine !== turn) return;
    remember();
    get.hidden = away.hidden = !one(at);
    if (one(at)) get.href = `/api/photos/original/${one(at)[0]}`;
    const what = one(at), url = (how) => `/api/photos/${how}/${what[0]}`;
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
  large.addEventListener("cancel", (e) => { e.preventDefault(); history.back(); });
  large.addEventListener("keydown", (e) => {
    // The arrows move the video when one is on it.
    if (e.target.tagName === "VIDEO" || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "ArrowLeft") go(-1); else if (e.key === "ArrowRight") go(1);
  });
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
    try {
      const all = await ask(`${from}/months`).then((got) => { if (bin) days(got.days); return bin ? got.months : got; }), now = JSON.stringify(all);
      said.replaceChildren();
      // With the same count there may be others: they are read again when they are near.
      for (const m of months) { m.old = true; m.asked = null; }
      if (now !== drawn) {
        const old = new Map(months.map((m) => [m.name, m]));
        for (const m of new Set(picked?.values())) if (!all.some(([name]) => name === m)) prune(m, new Set());
        months = all.map(([name, count]) => (old.get(name)?.count === count ? old.get(name) : { name, count }));
        drawn = now;
        number();
        place();
        at = Math.min(at, Math.max(total - 1, 0));
        if (large.open && total) label();
      }
      field.hidden = !total;
      if (!total) said.replaceChildren(el("p", "", bin ? t.bin_empty : t.photos_empty));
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
      pick.hidden = true;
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
    box, again() { if (here) look(); },
    // Called when the address changes.
    at(on, open) {
      here = on;
      if (on) { paint(); look(); }
      else { if (picked) unpick(); note.replaceChildren(); }
      if (open && !total) return void history.replaceState(null, "", `#${home}`);
      if (open && !large.open) { large.showModal(); see(); }
      else if (!open && large.open) { turn++; stage.replaceChildren(); told.replaceChildren(); large.close(); to(at); }
    },
  };
}
