// The files, inside the panel (docs/specs/files-inside.md). A folder can have thousands: only the rows near
// the screen are in the page. Which folder it is stays in the history and never in the address.
import { icon } from "/shell.js";
import { lang, t } from "/words.js";

const el = (tag, cls = "", ...children) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...children);
  return e;
};
const HIGH = 56, TOP = "top", TOGETHER = 100;
const drawing = { picture: "photos", video: "video", sound: "sound" };
const letters = new Intl.Collator(lang, { numeric: true });
const num = (n) => n.toLocaleString(lang);
function weight(n) {
  let i = 0;
  while (n >= 999.5 && i < 4) { n /= 1000; i++; }
  return `${n.toLocaleString(lang, { maximumFractionDigits: n < 10 && i ? 1 : 0 })} ${["B", "KB", "MB", "GB", "TB"][i]}`;
}
function day(text) {
  const d = new Date(text);
  return !text || isNaN(d) ? "" : d.toLocaleDateString(lang, { day: "numeric", month: "short", year: "numeric" });
}
// There a PDF is seen whole inside the page. A phone shows only its first sheet.
const sheets = () => navigator.pdfViewerEnabled && matchMedia("(hover: hover) and (min-width: 56.25em)").matches;

// `ask` is how the page calls the server, `trouble` what is shown when it cannot, and `enter` what to do without a session.
export function files({ ask, trouble, enter }) {
  const box = el("div", "folder"), way = el("nav", "way"), tools = el("div", "tools"), note = el("div", "note");
  const said = el("div", "", el("progress")), sorts = el("div", "sorts"), field = el("div", "rows");
  way.setAttribute("aria-label", t.files_way);
  note.setAttribute("role", "status");
  field.setAttribute("role", "group");
  sorts.setAttribute("role", "group");
  sorts.setAttribute("aria-label", t.files_sort);
  box.append(way, tools, note, said, sorts, field);
  // The folder that is seen, the way to it, and what is in it in the order that was chosen:
  // id, name, if it is a folder, bytes, when it changed, and how it opens.
  let folder = TOP, path = [], all = null, by = 1, down = false, here = false, went = 0, turn = 0, clock = 0, at = 0;
  let picked = null, last = null;
  const rows = new Map();

  const press = (label, action, cls = "") => {
    const b = el("button", cls, label);
    b.type = "button";
    b.addEventListener("click", async (e) => {
      // The second of a double click on a folder is not for what has come under it.
      if (e.detail > 1 && Date.now() - went < 600) return;
      // Not `disabled`, which would take the focus away.
      if (b.getAttribute("aria-disabled") === "true") return;
      b.setAttribute("aria-disabled", "true");
      try { await action(); } catch (e) { failed(e); } finally { b.removeAttribute("aria-disabled"); bar(); }
    });
    return b;
  };
  const say = (...what) => note.replaceChildren(...what);
  const failed = (e) => {
    if (e.message === "enter") return void enter();
    say(el("p", "", e.message === "files" ? t.files_wait : e.message === "gone" ? t.files_gone : t[`e_${e.message}`] ?? t.e_failed));
    if (e.message === "gone") look();
  };

  // Choosing several.
  const many = el("p");
  many.setAttribute("role", "status");
  const pick = press(t.files_pick, () => { picked = new Set(); last = null; say(); bar(); paint(); stop.focus({ preventScroll: true }); });
  const stop = press(t.cancel, () => unpick());
  const whole = press(t.files_all, () => { picked = new Set(all.map((x) => x[0])); bar(); paint(); });
  // A browser does not say why a download fails, so it is asked before.
  async function one(id) {
    const url = `/api/files/get/${id}`, r = await fetch(url, { method: "HEAD" }).catch(() => null);
    if (!r?.ok) throw new Error(!r || r.status === 502 ? "net" : { 401: "enter", 404: "gone", 429: "many", 503: "files" }[r.status] ?? "failed");
    get(url);
    say(el("p", "", t.bring_on));
  }
  const bring = press(t.original, async () => {
    const ids = [...picked], only = ids.length === 1 && all.find((x) => x[0] === ids[0]);
    // More than that, only the whole folder, which is asked for without saying what it has.
    const entire = ids.length > TOGETHER && ids.length === all.length;
    if (ids.length > TOGETHER && !entire) return say(el("p", "", t.files_most(TOGETHER)));
    if (only && !only[2]) { await one(only[0]); return unpick(); }
    get(`/api/files/zip/${(await ask("/api/files/zip", { folder, ids: entire ? [] : ids })).id}`);
    unpick();
    say(el("p", "", t.bring_on));
  });
  const some = el("div", "some", many, el("div", "buttons", bring, whole, stop));
  tools.append(pick, some);
  function bar() {
    pick.hidden = !!picked || !all?.length;
    some.hidden = !picked;
    tools.classList.toggle("on", !!picked);
    if (!picked) return;
    const text = picked.size ? t.files_picked(num(picked.size), picked.size) : t.files_pick_now;
    if (many.textContent !== text) many.textContent = text;
    bring.disabled = !picked.size;
  }
  function unpick() { const on = tools.contains(document.activeElement); picked = null; bar(); paint(); if (on) pick.focus({ preventScroll: true }); }
  function get(url) {
    const a = el("a");
    a.href = url;
    a.download = "";
    a.hidden = true;
    document.body.append(a);
    a.click();
    a.remove();
  }

  // The order. Folders always go first.
  const heads = [[1, t.by_name], [3, t.by_size], [4, t.by_date]].map(([what, label]) => {
    const b = press(label, () => { if (by === what) down = !down; else { by = what; down = what !== 1; } sort(); paint(); });
    b.dataset.by = what;
    return b;
  });
  sorts.append(...heads);
  function sort(focused = all?.[at]?.[0]) {
    const turned = down ? -1 : 1;
    all?.sort((a, b) => b[2] - a[2] || turned * (by === 1 ? letters.compare(a[1], b[1]) : by === 3 ? a[3] - b[3] : Date.parse(a[4]) - Date.parse(b[4]) || 0) || letters.compare(a[1], b[1]));
    at = Math.max(0, all?.findIndex((x) => x[0] === focused) ?? 0);
    for (const b of heads) {
      const on = Number(b.dataset.by) === by, label = b.textContent.replace(/ [↑↓]$/, "");
      b.textContent = on ? `${label} ${down ? "↓" : "↑"}` : label;
      b.setAttribute("aria-pressed", on);
      if (on) b.setAttribute("aria-label", `${label}, ${down ? t.files_down : t.files_up}`); else b.removeAttribute("aria-label");
    }
  }

  function row(what) {
    const [id, name, is_folder, size, changed, opens] = what, b = el("button", "row-of");
    b.type = "button";
    b.dataset.id = id;
    b.append(icon(is_folder ? "files" : drawing[opens] ?? "file"), el("span", "called", name), el("span", "size", weight(size)), el("span", "when", day(changed)));
    if (is_folder) b.classList.add("is-folder");
    const kind = is_folder ? t.files_folder : opens ? "" : t.files_down_only;
    b.setAttribute("aria-label", [name, kind, weight(size), day(changed)].filter(Boolean).join(", "));
    b.title = name;
    return b;
  }
  function paint() {
    if (!here || !all) return;
    field.style.height = `${all.length * HIGH}px`;
    const up = field.getBoundingClientRect().top, from = Math.max(0, Math.floor((-up - innerHeight) / HIGH)), to = Math.min(all.length, Math.ceil((-up + innerHeight * 2) / HIGH)), keep = new Set();
    let after = null;
    // The one of the keyboard stays, though it is far.
    const near = Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);
    if (all[at] && field.contains(document.activeElement) && (at < from || at >= to)) at < from ? near.unshift(at) : near.push(at);
    if (at < from || at >= to) { if (!field.contains(document.activeElement)) at = Math.min(Math.max(at, Math.ceil(Math.max(0, -up) / HIGH)), Math.max(0, all.length - 1)); }
    // First those that go: placing the others must not move the one that has the focus.
    for (const n of near) keep.add(all[n][0]);
    for (const [id, b] of rows) if (!keep.has(id)) { b.remove(); rows.delete(id); }
    for (const n of near) {
      const what = all[n];
      let b = rows.get(what[0]);
      if (!b) { b = row(what); rows.set(what[0], b); }
      // In the page they go in their order too, for who hears it. One that is well placed is not touched, or it would lose the focus.
      const next = after ? after.nextSibling : field.firstChild;
      if (next !== b) field.insertBefore(b, next);
      after = b;
      b.dataset.n = n;
      b.tabIndex = n === at ? 0 : -1;
      b.style.top = `${n * HIGH}px`;
      if (picked) b.setAttribute("aria-pressed", picked.has(what[0])); else b.removeAttribute("aria-pressed");
    }
  }
  let soon = 0;
  // Made again, as with another style, this one does nothing more.
  const over = () => {
    if (!here || box.isConnected) return false;
    here = false;
    clearTimeout(clock);
    for (const [what, how] of [["scroll", later], ["resize", later], ["popstate", follow]]) removeEventListener(what, how);
    return true;
  };
  const later = () => { if (!over() && here) soon ||= requestAnimationFrame(() => { soon = 0; paint(); }); };
  addEventListener("scroll", later, { passive: true });
  addEventListener("resize", later);
  function to(n) {
    if (!all?.length) return;
    at = Math.min(Math.max(n, 0), all.length - 1);
    const y = field.getBoundingClientRect().top + at * HIGH;
    if (y < 130 || y + HIGH > innerHeight - 80) scrollBy(0, y - innerHeight / 2);
    // Its row may be far from those that are drawn.
    let b = rows.get(all[at][0]);
    if (!b) { paint(); b = rows.get(all[at][0]); }
    b?.focus({ preventScroll: true });
    paint();
  }
  field.addEventListener("focusin", (e) => { const n = Number(e.target.dataset.n); if (n >= 0) { at = n; for (const b of rows.values()) b.tabIndex = b === e.target ? 0 : -1; } });
  field.addEventListener("keydown", (e) => {
    const page = Math.max(1, Math.floor(innerHeight / HIGH) - 3);
    const step = { ArrowUp: -1, ArrowDown: 1, PageUp: -page, PageDown: page, Home: -all?.length, End: all?.length }[e.key];
    if (!step || e.ctrlKey || e.altKey || e.metaKey) return;
    e.preventDefault();
    to(Number(e.target.dataset.n ?? at) + step);
  });

  // The addresses: one entry of the history for each folder, and one for what is open.
  const go = (id) => { went = Date.now(); history.pushState({ folder: id }, "", "#files"); follow(); };
  function drawWay() {
    const parts = [[TOP, t.at.files], ...path];
    way.replaceChildren(...parts.flatMap(([id, name], i) => {
      const now = i === parts.length - 1;
      const b = now ? el("span", "", name) : press(name, () => go(id));
      if (now) { b.setAttribute("aria-current", "page"); b.tabIndex = -1; }
      return i ? [el("span", "soft", "›"), b] : [b];
    }));
    way.hidden = parts.length === 1;
    for (const x of way.querySelectorAll(":scope > .soft")) x.setAttribute("aria-hidden", "true");
    field.setAttribute("aria-label", parts.at(-1)[1]);
  }
  // Reads the folder that is seen. `from` is the one where one was, to go back to its row.
  async function look(moved = false, from = null, came = false) {
    const mine = ++turn, id = folder;
    clearTimeout(clock);
    if (moved) { all = null; rows.clear(); field.replaceChildren(); field.style.height = 0; picked = null; say(); said.replaceChildren(el("progress")); sorts.hidden = true; bar(); }
    try {
      const got = await ask(`/api/files/folder/${id}`);
      if (mine !== turn) return;
      const was = all?.[at]?.[0];
      ({ path, all } = got);
      if (picked) { const ids = new Set(all.map((x) => x[0])); for (const x of picked) if (!ids.has(x)) picked.delete(x); }
      // What is known of each row may have changed.
      const focused = field.contains(document.activeElement) && document.activeElement.dataset.id;
      rows.clear(); field.replaceChildren();
      sort(was);
      sorts.hidden = field.hidden = !all.length;
      said.replaceChildren(all.length ? "" : el("p", "", id === TOP ? t.files_none_yet : t.files_empty));
      drawWay();
      bar();
      paint();
      const back = all.findIndex((x) => x[0] === (from ?? focused));
      if (back >= 0) to(back); else if (moved) { at = 0; paint(); if (here && came) (way.hidden ? pick : way.querySelector("[aria-current]")).focus({ preventScroll: true }); }
      if (large.open) { if (waiting) see(shown); else label(); }
    } catch (e) {
      if (mine !== turn) return;
      if (e.message === "enter") return void (here && enter());
      if (e.message === "gone") {
        all = null; rows.clear(); field.replaceChildren(); field.style.height = 0; sorts.hidden = true; bar();
        if (large.open && waiting) stage.replaceChildren(el("p", "", t.files_gone));
        return said.replaceChildren(el("p", "", t.files_no_folder), el("div", "buttons", press(t.files_first, () => go(TOP))));
      }
      // What was read before stays: it is not said that a folder is empty if it could not be seen.
      for (const place of large.open && waiting ? [said, stage] : [said]) {
        const why = trouble(e, () => look());
        if (why.textContent !== place.textContent) place.replaceChildren(why);
      }
      clock = setTimeout(() => { if (!over() && here && !document.hidden) look(); }, e.message === "files" ? 4000 : 30000);
    }
  }
  // Where the history says. Opening one does not change the folder.
  function follow() {
    if (over() || !here) return;
    const { folder: id = TOP, one } = history.state ?? {}, was = folder;
    if (id !== was || !all) {
      const up = path.some(([x]) => x === id) || id === TOP;
      // The way below the one where it goes: the row that was entered.
      const list = [[TOP], ...path].map(([x]) => x), next = up && all ? list[list.indexOf(id) + 1] : null;
      // The way is known before reading it, or almost.
      const into = all?.find((x) => x[0] === id);
      path = up ? path.slice(0, list.indexOf(id)) : into ? [...path, [id, into[1]]] : [[id, "…"]];
      folder = id;
      drawWay();
      look(true, next ?? null, id !== was);
    }
    if (one) { if (!large.open) { large.showModal(); see(one); } else if (shown !== one) see(one); }
    else if (large.open) large.close();
  }
  addEventListener("popstate", follow);

  field.addEventListener("click", (e) => {
    const b = e.target.closest(".row-of"), n = all?.findIndex((x) => x[0] === b?.dataset.id) ?? -1;
    if (n < 0) return;
    const [id, , is_folder, , , opens] = all[n];
    at = n;
    if (picked) {
      const start = e.shiftKey && last ? all.findIndex((x) => x[0] === last) : -1;
      if (start >= 0) for (const x of all.slice(Math.min(start, n), Math.max(start, n) + 1)) picked.add(x[0]);
      else if (!picked.delete(id)) picked.add(id);
      last = id;
      bar();
      return paint();
    }
    // The second of a double click lands on what the first one brought.
    if (e.detail > 1) return;
    if (is_folder) return go(id);
    say();
    if (!opens) return void one(id).catch(failed);
    history.pushState({ folder, one: id }, "", "#files/one");
    follow();
  });
  // Moving one with the mouse would give its text.
  field.addEventListener("dragstart", (e) => e.preventDefault());
  box.addEventListener("keydown", (e) => { if (e.key === "Escape" && picked && !large.open) unpick(); });

  // One, whole.
  const large = el("dialog", "large"), stage = el("div", "stage"), title = el("p"), count = el("span", "soft");
  const act = (label, sign, action) => { const b = el("button", "", sign); b.type = "button"; b.setAttribute("aria-label", label); b.title = label; b.addEventListener("click", action); return b; };
  const close = act(t.close, "✕", () => history.back()), before = act(t.files_before, "‹", () => step(-1)), after = act(t.files_after, "›", () => step(1));
  before.classList.add("before"); after.classList.add("after");
  title.setAttribute("role", "status");
  const keep = el("a", "button", "↓");
  keep.setAttribute("aria-label", t.original);
  keep.title = t.original;
  keep.setAttribute("download", "");
  large.append(el("div", "cap-of", el("div", "", title, count), el("div", "acts", keep, close)), stage, before, after);
  let shown = null, showing = 0, waiting = false;
  const those = () => all?.filter((x) => x[5]) ?? [];
  function label() {
    const list = those(), i = list.findIndex((x) => x[0] === shown), on = document.activeElement;
    const first = i <= 0, end = i < 0 || i === list.length - 1, lost = (first && on === before) || (end && on === after);
    before.hidden = first; after.hidden = end;
    if (lost) close.focus();
    count.textContent = i < 0 ? "" : `${num(i + 1)} / ${num(list.length)}`;
  }
  async function see(id) {
    const mine = ++showing;
    shown = id;
    keep.href = `/api/files/get/${id}`;
    stage.replaceChildren(el("progress"));
    title.textContent = "";
    // After opening the page again, its folder is still being read: `look` comes back here.
    waiting = !all;
    if (waiting) return;
    const what = all?.find((x) => x[0] === id), url = `/api/files/see/${id}`;
    if (what) at = all.indexOf(what);
    label();
    if (!what?.[5]) return stage.replaceChildren(el("p", "", t.files_gone));
    title.textContent = what[1];
    large.setAttribute("aria-label", what[1]);
    large.dataset.as = what[5];
    // The page is not told if what fails is the server or the file.
    const broken = async () => {
      const r = await fetch(url, { headers: { Range: "bytes=0-0" } }).catch(() => null);
      if (mine !== showing) return;
      if (r?.status === 401) return enter();
      if (r?.status === 429) return stage.replaceChildren(el("p", "", t.e_many));
      if (r && r.status !== 503) return stage.replaceChildren(el("p", "", r.status === 404 ? t.files_gone : t.files_not));
      stage.replaceChildren(trouble(new Error(r ? "files" : "net"), () => see(id)));
    };
    let show;
    if (what[5] === "picture") { show = el("img"); show.alt = what[1]; }
    else if (what[5] === "pdf") {
      if (!sheets()) {
        const a = el("a", "button", t.files_sheet);
        Object.assign(a, { href: url, target: "_blank", rel: "noopener" });
        return stage.replaceChildren(el("div", "", el("p", "", what[1]), a));
      }
      // A frame does not say that it failed.
      const r = await fetch(url, { headers: { Range: "bytes=0-0" } }).catch(() => null);
      if (mine !== showing) return;
      if (!r?.ok) return broken();
      show = el("iframe");
      show.title = what[1];
    } else {
      show = el(what[5] === "sound" ? "audio" : "video");
      Object.assign(show, { controls: true, autoplay: true, playsInline: true });
    }
    show.addEventListener("error", () => { if (mine === showing) broken(); });
    show.src = url;
    stage.replaceChildren(show);
  }
  function step(by) {
    const list = those(), i = list.findIndex((x) => x[0] === shown), next = i < 0 ? null : list[i + by];
    if (!next) return;
    at = all.indexOf(next);
    // In its place: Back closes it, however many were seen.
    history.replaceState({ folder, one: next[0] }, "", "#files/one");
    see(next[0]);
  }
  large.addEventListener("cancel", (e) => { e.preventDefault(); history.back(); });
  large.addEventListener("close", () => { showing++; shown = null; waiting = false; stage.replaceChildren(); if (here && all) to(at); });
  large.addEventListener("keydown", (e) => {
    // The arrows move what is playing when one is on it.
    if (["VIDEO", "AUDIO"].includes(e.target.tagName) || e.ctrlKey || e.altKey || e.metaKey) return;
    if (e.key === "ArrowLeft") step(-1); else if (e.key === "ArrowRight") step(1);
  });
  box.append(large);
  sorts.hidden = true;
  bar();

  return {
    box,
    // If this place is the one that is seen.
    at(on) {
      if (on === here) return;
      here = on;
      if (on) { follow(); if (all) look(); } else { clearTimeout(clock); if (large.open) large.close(); }
    },
    again() { if (here) look(); },
  };
}
