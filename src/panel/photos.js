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

// `ask` is how the page calls the server, `trouble` what is shown when it cannot, and `enter` what to do without a session.
export function photos({ ask, trouble, enter }) {
  const box = el("div", "photos"), said = el("div", "", el("progress")), field = el("div", "field");
  field.setAttribute("role", "group");
  field.setAttribute("aria-label", t.at.photos);
  box.append(said, field);
  // Each month: its name, how many, which number is its first, where it begins, and its photos when they are known.
  let months = [], total = 0, columns = 1, side = 1, at = 0, drawn = "", here = false, asking = false, clock = 0;
  const tiles = new Map(), heads = new Map();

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
  const load = (m) => (m.asked ??= ask(`/api/photos/month/${m.name}`).then((all) => {
    m.all = all;
    // Somebody added or removed one meanwhile: the list of the months is not good any more.
    if (all.length !== m.count) { m.count = all.length; number(); measure(); }
    paint();
  }, (e) => { m.asked = null; throw e; }));
  function number() { total = 0; for (const m of months) { m.first = total; total += m.count; } }

  function tile(n, what) {
    const b = el("button", "photo");
    b.type = "button";
    b.dataset.n = n;
    const img = el("img");
    img.alt = "";
    img.decoding = "async";
    // One that is still being prepared has no small picture yet.
    img.addEventListener("error", () => img.remove());
    img.src = `/api/photos/small/${what[0]}`;
    b.append(img);
    if (what[3]) b.append(el("span", "lasts", `▶ ${lasts(what[4])}`));
    b.setAttribute("aria-label", `${what[3] ? t.video : t.photo}, ${dated(what, { dateStyle: "long", timeStyle: "short" })}`);
    return b;
  }
  function paint() {
    if (!here || !months.length || !measure()) return;
    const up = field.getBoundingClientRect().top, from = -up - innerHeight, to = -up + innerHeight * 2, keep = new Set(), titles = new Set();
    for (const m of months) {
      const high = HEAD + Math.ceil(m.count / columns) * (side + GAP);
      if (m.top > to || m.top + high < from) continue;
      titles.add(m.name);
      let h = heads.get(m.name);
      if (!h) { h = el("h2", "", new Date(`${m.name}-01T12:00:00Z`).toLocaleDateString(lang, { month: "long", year: "numeric", timeZone: "UTC" })); heads.set(m.name, h); field.append(h); }
      h.style.top = `${m.top}px`;
      if (!m.all) { load(m).catch(() => {}); continue; }
      const row = (y) => Math.floor((y - m.top - HEAD) / (side + GAP));
      const first = Math.max(0, row(from)) * columns, last = Math.min(m.all.length, (row(to) + 1) * columns);
      for (let i = first; i < last; i++) {
        const what = m.all[i], n = m.first + i;
        keep.add(what[0]);
        let b = tiles.get(what[0]);
        if (!b) { b = tile(n, what); tiles.set(what[0], b); field.append(b); }
        b.dataset.n = n;
        b.tabIndex = n === at ? 0 : -1;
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
    at = Math.min(Math.max(n, 0), total - 1);
    await load(month_of(at)).catch(() => {});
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
  field.addEventListener("click", (e) => {
    const b = e.target.closest(".photo");
    if (!b) return;
    at = Number(b.dataset.n);
    // An address of its own, so that Back closes it. Which one it is does not go in the address.
    location.hash = "photos/one";
  });

  // One, whole.
  const large = el("dialog", "large"), stage = el("div", "stage"), date = el("p"), count = el("span", "soft");
  const act = (label, sign, action) => { const b = el("button", "", sign); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.addEventListener("click", action); return b; };
  const close = act(t.close, "✕", () => history.back()), before = act(t.photo_before, "‹", () => go(-1)), after = act(t.photo_after, "›", () => go(1));
  before.classList.add("before"); after.classList.add("after");
  date.setAttribute("role", "status");
  large.setAttribute("aria-label", t.photo);
  large.append(el("div", "top", el("div", "", date, count), close), stage, before, after);
  let turn = 0;
  async function see() {
    const mine = ++turn;
    before.hidden = at <= 0; after.hidden = at >= total - 1;
    count.textContent = `${(at + 1).toLocaleString(lang)} / ${total.toLocaleString(lang)}`;
    const nothing = (text) => stage.replaceChildren(el("p", "", text));
    // What was there stops, or a video would go on.
    stage.replaceChildren();
    date.textContent = "";
    if (!one(at)) try { await load(month_of(at)); } catch (e) { if (mine === turn) nothing(trouble(e)); return; }
    if (mine !== turn) return;
    const what = one(at), url = (how) => `/api/photos/${how}/${what[0]}`;
    if (!what) return nothing(t.photo_not);
    date.textContent = dated(what, { dateStyle: "full", timeStyle: "short" });
    if (what[3]) {
      const video = el("video");
      Object.assign(video, { controls: true, autoplay: true, playsInline: true, poster: url("large"), src: url("video") });
      video.addEventListener("error", () => { if (mine === turn) nothing(t.video_not); });
      stage.replaceChildren(video);
    } else {
      // The small one, that is here already, until the large one comes.
      const small = el("img", "small"), img = el("img");
      small.src = url("small"); small.alt = "";
      img.alt = `${t.photo}, ${date.textContent}`;
      img.addEventListener("load", () => small.remove());
      img.addEventListener("error", () => { if (mine === turn) nothing(t.photo_not); });
      img.src = url("large");
      stage.replaceChildren(small, img);
    }
    for (const n of [at + 1, at - 1]) { const next = one(n); if (next && !next[3]) new Image().src = `/api/photos/large/${next[0]}`; }
  }
  const go = (step) => { if (at + step < 0 || at + step >= total) return; at += step; see(); };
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
      const all = await ask("/api/photos/months"), now = JSON.stringify(all);
      said.replaceChildren();
      if (now !== drawn) {
        // The months that stay the same keep what is known of them.
        const old = new Map(months.map((m) => [m.name, m]));
        months = all.map(([name, count]) => (old.get(name)?.count === count ? old.get(name) : { name, count }));
        drawn = now;
        number();
        at = Math.min(at, Math.max(total - 1, 0));
      }
      field.hidden = !total;
      if (!total) said.replaceChildren(el("p", "", t.photos_empty));
      paint();
    } catch (e) {
      // It never says that there are none if it could not look.
      if (e.message === "enter") return void enter();
      field.hidden = true;
      // The same again does not take the focus away from its button.
      const why = trouble(e, look);
      if (why.textContent !== said.textContent) said.replaceChildren(why);
      clearTimeout(clock);
      clock = setTimeout(() => { if (here && !document.hidden) look(); }, 4000);
    } finally { asking = false; }
  }
  return {
    // Something changed in the app.
    box, again() { if (here) look(); },
    // Called when the address changes.
    at(on, open) {
      here = on;
      if (on) { paint(); look(); }
      if (open && !total) return void history.replaceState(null, "", "#photos");
      if (open && !large.open) { large.showModal(); see(); }
      else if (!open && large.open) { turn++; stage.replaceChildren(); large.close(); to(at); }
    },
  };
}
