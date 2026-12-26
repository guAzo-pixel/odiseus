// The files, inside the panel (docs/specs/files-inside.md). Three ways to see them: the folders of the beginning in large
// letters, what is in one with larger names for what takes more, or a list as in any file manager. A folder can have
// thousands: only those near the screen are in the page. Which one it is stays in the history and never in the address.
import { kind_of, picture } from "/kinds.js";
import { el, presser, whole as viewer } from "/shell.js";
import { lang, t } from "/words.js";

const TOP = "top", TOGETHER = 100;
const letters = new Intl.Collator(lang, { numeric: true });
const num = (n) => n.toLocaleString(lang);
const plain = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
// The search does not know what a folder takes.
function weight(n) {
  if (n == null) return "";
  let i = 0;
  while (n >= 999.5 && i < 4) { n /= 1000; i++; }
  return `${n.toLocaleString(lang, { maximumFractionDigits: n < 10 && i ? 1 : 0 })} ${["B", "KB", "MB", "GB", "TB"][i]}`;
}
function day(text) {
  const d = new Date(text);
  return !text || isNaN(d) ? "" : d.toLocaleDateString(lang, { day: "numeric", month: "short", ...(d.getFullYear() === new Date().getFullYear() ? {} : { year: "numeric" }) });
}
// There a PDF is seen whole inside the page. A phone shows only its first sheet.
const sheets = () => navigator.pdfViewerEnabled && matchMedia("(hover: hover) and (min-width: 56.25em)").matches;
// Of one: id, name, if it is a folder, bytes, when it changed, how it opens, and if it was looked for, its folder and where that is.
const why_not = (e) => (e.message === "files" ? t.files_wait : t.files_e[e.message] ?? t[`e_${e.message}`] ?? t.e_failed);
const kind = (x) => kind_of(x[1], x[2], x[5]);
// The name and its end apart. The end is smaller, and always seen: "bill.pdf.exe" is not a PDF.
const parted = (x) => (x[2] ? null : /^(.+?)(\.[^.\s]{1,12})$/.exec(x[1]))?.slice(1) ?? [x[1], ""];
const named = (x, name = parted(x)[0]) => { const end = parted(x)[1]; return el("span", "both", el("span", "called", name), end ? el("i", "ends", end) : ""); };

// How one likes to see them is kept in this browser.
const key = "odiseus-files", orders = [1, 3, 4, 2];
const way_of = { list: false, by: 1, down: false };
try { const v = JSON.parse(localStorage.getItem(key)); if (v && orders.includes(v.by)) Object.assign(way_of, { list: v.list === true, by: v.by, down: v.down === true }); } catch { /* the first one */ }
const keep_way = () => { try { localStorage.setItem(key, JSON.stringify(way_of)); } catch { /* private window */ } };

// How wide a name is, for a letter of one.
const pen = document.createElement("canvas").getContext("2d");
let widths = new Map();
const wide = (name) => {
  if (!widths.has(name)) { pen.font = '500 100px "Host Grotesk", system-ui, sans-serif'; widths.set(name, pen.measureText(name).width / 100 - 0.035 * name.length); }
  return widths.get(name);
};
// The place of each one in a space that is `W` wide. The more it takes, the larger its name. They go in their order, and the
// small ones are put one under another beside the large ones, so the sizes are mixed and all is still where one looks for it.
function mixed(all, W, more) {
  const phone = W < 600, lo = (phone ? 18 : 20) * more, tallest = phone ? 78 : 122, apart = phone ? 60 : 120, least = phone ? 20 : 34;
  const logs = all.map((x) => Math.log10(Math.max(1, x[3]))), top = Math.max(...logs, 1), low = Math.min(top - 2.5, Math.min(...logs)), part = logs.map((l) => Math.max(0, (l - low) / (top - low)) ** 3);
  // Many as large as the largest are not all enormous.
  const hi = Math.max(lo * 1.5, (phone ? 60 : 98) * Math.min(1, Math.sqrt(6 / part.filter((p) => p > 0.6).length)));
  const places = [], rows = [];
  let row = null;
  all.forEach((x, n) => {
    const [name, end] = parted(x), long = wide(name), tail = wide(end);
    let f = lo + (hi - lo) * part[n];
    const side = (f) => Math.max(16, Math.round(f * 0.74 / 8) * 8), whole = (f) => side(f) + f * 0.27 + long * f + tail * Math.max(f * 0.42, 12.8 * more);
    if (whole(f) > W) f = Math.max(lo, f * W / whole(f));
    // A finger needs its room.
    const w = Math.min(W, Math.ceil(whole(f)) + 3), h = Math.max(phone ? 34 : 28, Math.round(f * 1.14 + 4)), p = places[n] = { f, w, h, s: side(f), lit: Math.min(1, f / (phone ? 44 : 80)) };
    const c = row?.cells.at(-1);
    if (c && c.all.length < 3 && c.h + h <= tallest && Math.max(c.f, f) < hi * 0.62 && row.w - c.w + Math.max(c.w, w) + least * (row.cells.length - 1) <= W) { row.w += Math.max(0, w - c.w); c.w = Math.max(c.w, w); c.h += h; c.f = Math.max(c.f, f); c.all.push(p); return; }
    if (!row || row.w + least * row.cells.length + w > W) rows.push(row = { w: 0, cells: [] });
    row.w += w;
    row.cells.push({ w, h, f, all: [p] });
  });
  let y = 0;
  for (const r of rows) {
    const h = Math.max(...r.cells.map((c) => c.h)), gap = r.cells.length > 1 ? Math.min(apart, (W - r.w) / (r.cells.length - 1)) : 0;
    let x = 0;
    for (const c of r.cells) {
      let at = y + (h - c.h) / 2;
      for (const p of c.all) { p.x = x; p.y = at; at += p.h; }
      x += c.w + gap;
    }
    y += h + (phone ? 8 : 6);
  }
  return [places, y];
}

// `ask` is how the page calls the server, `trouble` what is shown when it cannot, and `enter` what to do without a session.
export function files({ ask, trouble, enter }) {
  const box = el("div", "folder"), way = el("nav", "way"), title = el("h1"), why = el("p", "why"), tools = el("div", "tools"), more_of = el("div", "extras"), sending = el("div");
  const names = el("div", "names"), figure = el("div", "figure"), said = el("div", "", el("progress")), sorts = el("div", "sorts"), field = el("div", "rows");
  const tray = el("div", "tray"), asks = el("form", "asks"), note = el("div", "note"), some = el("div", "doing"), thrown = el("a", "thrown-in"), water = el("div", "water");
  way.setAttribute("aria-label", t.files_way);
  title.tabIndex = -1;
  note.setAttribute("role", "status");
  field.setAttribute("role", "group");
  sorts.setAttribute("role", "group");
  sorts.setAttribute("aria-label", t.files_sort);
  figure.setAttribute("aria-hidden", "true");
  for (const e of [way, title, why, tools]) e.dataset.room = "";
  water.dataset.sea = "low";
  thrown.href = "#files/bin";
  asks.hidden = more_of.hidden = thrown.hidden = true;
  const head = el("div", "head-of", el("div", "", way, el("div", "said", title, why)), tools);
  // The folder that is seen, the way to it, all that is in it, and what is seen of that in its order, each one with its place.
  let folder = TOP, path = [], raw = null, all = [], places = [], here = false, went = 0, turn = 0, clock = 0, at = 0;
  // Those that are chosen, and if each touch adds one.
  let picked = new Set(), several = false, last = null;
  // The first one found is chosen without being touched: it does not count with those that are.
  let given = false;
  // What was undone while another page was seen is not told yet.
  let unseen = false;
  // What is looked for in all the folders, and if only the files that are in none are seen.
  let seeking = false, sought = "", waits = 0, loose = false;
  const rows = new Map();
  // The folders in large letters, while they are not too many.
  const heads_of = () => raw?.filter((x) => x[2]) ?? [];
  const mode = () => (seeking ? "found" : way_of.list ? "list" : folder === TOP && !loose && raw && heads_of().length && heads_of().length <= 40 ? "menu" : "big");

  // The second of a double click on a folder is not for what has come under it.
  const press = presser((e) => failed(e), () => {}, (e) => e.detail > 1 && Date.now() - went < 600);
  const say = (...what) => { note.replaceChildren(...what); bar(); };
  const failed = (e) => {
    if (e.message === "enter") return void enter();
    say(el("p", "", why_not(e)));
    if (e.message === "gone") look();
  };

  // ---- What can be done here, and how it is seen
  const make_one = press(t.files_make, () => question(t.files_make, t.files_make_name, "", t.files_make_go, async (name) => {
    const got = await ask("/api/files/make", { folder, name });
    say(el("p", "", t.files_made(got.name)));
    await look(false, got.id);
  }));
  const seek_one = press(t.find_do, () => go(folder, { loose, seek: true }));
  const as_list = press("", () => { way_of.list = !way_of.list; keep_way(); unpick(); show(); scrollTo(0, 0); });
  const pick = press(t.files_choose, () => { several = true; more_of.hidden = true; say(); hush(); if (mode() === "menu") { way_of.list = true; show(); } bar(); paint(); all_of_them.focus({ preventScroll: true }); });
  const opens = (b, ...what) => { b.setAttribute("aria-expanded", "false"); return () => {
    const on = more_of.hidden || more_of.dataset.of !== b.textContent;
    more_of.replaceChildren(...what.map((f) => f()).filter(Boolean));
    more_of.dataset.of = b.textContent;
    more_of.hidden = !on;
    for (const x of [order, more]) x.setAttribute("aria-expanded", on && x === b);
  }; };
  const shut = () => { more_of.hidden = true; for (const x of [order, more]) x.setAttribute("aria-expanded", "false"); };
  const row_of = (cls, title, ...buttons) => { const e = el("div", `buttons ${cls}`, el("b", "", title), ...buttons); e.setAttribute("role", "group"); e.setAttribute("aria-label", title); return e; };
  const by_what = (cls) => () => mode() === "big" && row_of(cls, t.files_sort, ...[1, 3, 4].map((by) => {
    const b = press(t.files_orders[by], () => { Object.assign(way_of, { by, down: by !== 1 }); keep_way(); shut(); show(); });
    b.setAttribute("aria-pressed", way_of.by === by && way_of.down === (by !== 1));
    return b;
  }));
  // The folder where one is, as one more of those that are chosen.
  const this_one = () => folder !== TOP && row_of("", t.files_this, press(t.original, () => take([itself()])), press(t.files_move, () => move_to([itself()])), press(t.files_rename, () => rename(itself())), press(t.files_delete, () => remove([itself()])));
  const itself = () => [folder, path.at(-1)[1], true, 0, "", null, path.at(-2)?.[0] ?? TOP];
  let whole = null, upload = null;
  const order = press(t.files_order, () => {}, "order"), more = press(t.files_more, () => {});
  order.addEventListener("click", opens(order, by_what("")));
  more.addEventListener("click", opens(more, by_what("thin"), () => row_of("", t.files_new, make_one, whole ?? "", pick), this_one, () => folder === TOP && el("p", "soft", t.files_yours)));
  const make_too = press(t.files_make, () => make_one.click());
  tools.append(seek_one, order, make_too, as_list, more);

  // ---- One question at a time, over the water: with a name to write, or only to say yes
  let working = false;
  function hush() { asks.hidden = true; asks.replaceChildren(); bar(); }
  function question(title, label, value, yes, action) {
    // The one before is still being done: its end would close this one.
    if (working) return say(el("p", "", `${t.working}…`));
    const go = el("button", "main", yes), bad = el("p", "bad"), name = label ? el("input") : null, from = document.activeElement;
    const leave = () => { if (working) return; hush(); if (from?.isConnected && from.offsetWidth) from.focus({ preventScroll: true }); };
    bad.setAttribute("role", "alert");
    asks.replaceChildren(el("p", "asked", title));
    if (name) { Object.assign(name, { type: "text", value, maxLength: 255, autocomplete: "off", required: true }); name.setAttribute("aria-label", label); asks.append(name); }
    asks.append(el("div", "buttons", go, press(t.cancel, leave)), bad);
    asks.onkeydown = (e) => { if (e.key === "Escape") { e.stopPropagation(); leave(); } };
    asks.onsubmit = async (e) => {
      e.preventDefault();
      if (working) return;
      working = true;
      go.setAttribute("aria-disabled", "true");
      bad.textContent = "";
      try { await action(name?.value.trim()); hush(); } catch (e) {
        working = false;
        // What is wrong with a name is said beside it.
        if (name && go.isConnected && ["name", "taken"].includes(e.message)) bad.textContent = why_not(e); else { leave(); failed(e); }
      } finally { working = false; go.removeAttribute("aria-disabled"); }
    };
    shut();
    asks.hidden = false;
    say();
    (name || go).focus({ preventScroll: true });
    // The end of a name says what it is: it is left out of what is written over.
    if (name) name.setSelectionRange(0, value.lastIndexOf(".") > 0 ? value.lastIndexOf(".") : value.length);
  }
  const those_of = (ids) => ids.map((id) => all.find((x) => x[0] === id)).filter(Boolean);
  const called = (list) => (list.length === 1 ? list[0][1] : num(list.length));
  // Out of a folder that is not there any more, to the one where it was.
  const out_of = (list) => list.some((x) => x[0] === folder);
  // Where it goes there may be another one with its name: both are kept, and its new name is said.
  const other_name = (all, x, got) => { if (got?.name && got.name !== x[1]) all.push(got.name); };
  // The name before is asked for only if it changed: one that came from outside may have a name that is not taken here.
  const go_back = (x, now) => { const back = { id: x[0], to: x[6] }; return now === x[1] ? ask("/api/files/put", back) : ask("/api/files/put", { ...back, name: x[1] }).catch((e) => { if (e.message !== "name") throw e; return ask("/api/files/put", back); }); };
  const both = (all) => (all.length ? t.send_other(all.slice(0, 3), all.length) : "");
  // Undoes `done`, and what could not go back can be tried again. One that cannot does not stop the others.
  const undoing = (done, undo) => el("div", "buttons", press(t.files_undo, async () => {
    const now = [], first = done[0][0];
    let bad = null;
    for (const x of done.splice(0)) {
      if (["net", "enter"].includes(bad?.message)) { done.push(x); continue; }
      try { other_name(now, x, await undo(x)); } catch (e) { bad = e; if (e.message !== "gone") done.push(x); }
    }
    if (bad?.message === "enter") throw bad;
    // The button that was touched goes away, and the focus is not lost with it.
    const on = note.contains(document.activeElement);
    say(bad ? el("p", "bad", why_not(bad)) : "", el("p", "", both(now) || (bad ? "" : t.files_undone)), done.length ? undoing(done, undo) : "");
    // It may end when something else is seen: it is told on coming back.
    unseen = !here;
    if (unseen) return;
    await look();
    // Not if something else was opened or chosen while the folder was read.
    if (!on || !here || document.activeElement !== document.body) return;
    const n = bad || mode() === "menu" ? -1 : all.findIndex((x) => x[0] === first);
    if (n >= 0) to(n); else (note.querySelector("button") ?? (mode() === "menu" ? name_of(first) : null) ?? title).focus({ preventScroll: true });
  }));
  // One after another. What was done is told, also when the rest could not be, and can be undone.
  async function each(list, action, told, undo, leave = false) {
    const done = [], others = [], up = leave && out_of(list) && list[0][6];
    let wrong = null;
    for (const x of list) try { other_name(others, x, await action(x)); done.push(x); } catch (e) { wrong = e; break; }
    // Only what is deleted comes from a question. The end of a move does not close one that was opened meanwhile.
    unpick(!leave);
    if (done.length) {
      if (up) await go(up);
      say(el("p", "", [told(done), both(others)].filter(Boolean).join(" ")), undoing(done, undo));
      // What was touched is not there any more.
      note.querySelector("button").focus({ preventScroll: true });
      if (wrong) note.prepend(el("p", "bad", why_not(wrong)));
      if (!up) await look();
    }
    if (wrong?.message === "enter") return void enter();
    if (wrong && !done.length) throw wrong;
  }
  const move = (list, to, where) => {
    // Nothing is moved to where it is.
    list = list.filter((x) => x[0] !== to && (x[6] ?? folder) !== to).map((x) => [...x.slice(0, 6), x[6] ?? folder]);
    if (!list.length) return say(el("p", "", t.files_same_place));
    const names = new Map();
    return each(list, async (x) => { const got = await ask("/api/files/put", { id: x[0], to }); names.set(x[0], got?.name ?? x[1]); return got; }, (done) => t.files_moved(called(done), where, done.length), (x) => go_back(x, names.get(x[0])));
  };
  const move_to = (list) => { shut(); choose_place(list, (to, where) => Promise.resolve(move(list, to, where)).catch(failed)); };
  const rename = (x) => question(t.files_rename_ask(x[1]), t.files_rename_name, x[1], t.files_save, async (name) => {
    if (name === x[1]) return unpick();
    const got = await ask("/api/files/put", { id: x[0], name });
    unpick();
    say(el("p", "", t.files_renamed(got.name)), undoing([x], () => ask("/api/files/put", { id: x[0], name: x[1] })));
    await look(false, x[0]);
  });
  // The answer of the first time may have been lost: what is not in the bin any more may be back in its folder.
  const get_back = (x, from) => ask("/api/files/restore", { id: x[0] }).catch(async (e) => {
    const back = e.message === "gone" && (await ask(`/api/files/folder/${from}`).catch(() => null))?.all.find((y) => y[0] === x[0]);
    if (!back) throw e;
    return { name: back[1] };
  });
  const remove = (list, from = folder) => question(t.files_sure(called(list), list.length), "", "", t.files_sure_yes, () =>
    each(list, (x) => ask("/api/files/delete", { id: x[0] }), (done) => t.files_deleted(called(done), done.length), (x) => get_back(x, x[6] ?? from), true));
  // A browser does not say why a download fails, so it is asked before.
  async function one(id) {
    const url = `/api/files/get/${id}`, r = await fetch(url, { method: "HEAD" }).catch(() => null);
    if (!r?.ok) throw new Error(!r || r.status === 502 ? "net" : { 401: "enter", 404: "gone", 429: "many", 503: "files" }[r.status] ?? "failed");
    get(url);
    say(el("p", "", t.bring_on));
  }
  async function take(list) {
    shut();
    if (list.length === 1 && !list[0][2]) return one(list[0][0]);
    const self = out_of(list);
    // More than that, only the whole folder, which is asked for without saying what it has.
    const entire = self || (list.length > TOGETHER && list.length === raw.length);
    if (list.length > TOGETHER && !entire) return say(el("p", "", t.files_most(TOGETHER)));
    get(`/api/files/zip/${(await ask("/api/files/zip", { folder: self ? folder : (list[0][6] ?? folder), ids: entire ? [] : list.map((x) => x[0]) })).id}`);
    if (several) unpick(true);
    say(el("p", "", t.bring_on));
  }
  function get(url) {
    const a = el("a");
    a.href = url;
    a.download = "";
    a.hidden = true;
    document.body.append(a);
    a.click();
    a.remove();
  }
  // The folders, one inside another, to say where.
  const place = el("dialog", "place");
  function choose_place(list, then) {
    const ids = new Set(list.map((x) => x[0])), h = el("h2", "", t.files_where(list.length === 1 ? list[0][1] : num(list.length), list.length)), path_of = el("nav", "way"), inside = el("div", "folders"), bad = el("p", "bad");
    let to = TOP, name = t.at.files;
    path_of.setAttribute("aria-label", t.files_way);
    const go = press("", () => { place.close(); return then(to, name); }, "main");
    async function open(id) {
      to = id;
      inside.replaceChildren(el("progress"));
      bad.textContent = "";
      go.disabled = true;
      try {
        const got = await ask(`/api/files/folder/${id}`);
        if (to !== id) return;
        const steps = [[TOP, t.at.files], ...got.path], dirs = got.all.filter((x) => x[2]).sort((a, b) => letters.compare(a[1], b[1]));
        name = steps.at(-1)[1];
        path_of.replaceChildren(...steps.flatMap(([i, n], at) => { const b = at === steps.length - 1 ? el("span", "", n) : press(n, () => open(i)); if (at === steps.length - 1) b.setAttribute("aria-current", "page"); return at ? [el("span", "soft", "›"), b] : [b]; }));
        inside.replaceChildren(...dirs.map((x) => { const b = press("", () => open(x[0])); b.append(picture("folder"), el("span", "", x[1])); b.disabled = ids.has(x[0]); return b; }));
        if (!dirs.length) inside.append(el("p", "soft", t.files_no_inside));
        go.textContent = t.files_here(name);
        go.disabled = false;
        (inside.querySelector("button:enabled") ?? go).focus({ preventScroll: true });
      } catch (e) {
        if (e.message === "enter") { place.close(); return enter(); }
        inside.replaceChildren();
        bad.textContent = why_not(e);
      }
    }
    place.replaceChildren(h, path_of, inside, bad, el("div", "buttons", go, press(t.cancel, () => place.close())));
    place.setAttribute("aria-label", h.textContent);
    place.showModal();
    open(TOP);
  }

  // ---- What can be done with those that are chosen, always in the same place
  const chosen = () => those_of([...picked]);
  const which = el("p", "which"), open_it = press(t.files_open, () => open(chosen()[0]), "main"), bring = press(t.original, () => take(chosen())), away = press(t.files_move, () => move_to(chosen())), call_it = press(t.files_rename, () => rename(chosen()[0])), drop = press(t.files_delete, () => remove(chosen()));
  const to_folder = press(t.files_its_folder, () => { const [x] = chosen(); at_last = x[0]; go(x[6]); }), all_of_them = press(t.files_all, () => { given = false; picked = new Set(all.map((x) => x[0])); bar(); paint(); }), stop = press(t.cancel, () => unpick());
  const others = press(t.files_more, () => { some.classList.add("whole"); (away.hidden ? call_it : away).focus({ preventScroll: true }); }, "thin");
  let at_last = null;
  which.setAttribute("role", "status");
  away.classList.add("late"); call_it.classList.add("late"); to_folder.classList.add("late");
  some.append(which, el("div", "buttons", open_it, bring, to_folder, away, call_it, drop, all_of_them, stop, others));
  tray.append(note, asks, some);
  function bar() {
    const n = picked.size, [x] = n === 1 ? chosen() : [], on = asks.hidden && (several || n > 0);
    some.hidden = !on;
    note.hidden = !note.childNodes.length || !asks.hidden;
    tray.hidden = some.hidden && asks.hidden && note.hidden;
    box.classList.toggle("asked-now", !tray.hidden);
    if (!on) return some.classList.remove("whole");
    const text = x && !several ? [el("b", "", x[1]), el("span", "", [t.files_kinds[kind(x)], weight(x[3]), day(x[4])].filter(Boolean).join(", "))] : [el("b", "", n ? t.files_picked(num(n), n) : t.files_pick_now)];
    if (which.textContent !== text.map((e) => e.textContent).join("")) which.replaceChildren(...text);
    open_it.hidden = several || !x || (!x[2] && !x[5]);
    bring.classList.toggle("main", open_it.hidden);
    call_it.hidden = n !== 1;
    to_folder.hidden = !seeking || several || !x;
    all_of_them.hidden = stop.hidden = !several;
    // What was found may be in several folders, and a zip is of one.
    bring.disabled = !n || (seeking && n > 1);
    away.disabled = drop.disabled = !n;
    others.hidden = several;
    if (several) some.classList.add("whole");
  }
  function unpick(keep = false) {
    const on = some.contains(document.activeElement);
    picked = new Set(); given = several = false; last = null;
    if (keep) bar(); else hush();
    paint(); draw_found();
    if (on) (rows.get(all[at]?.[0]) ?? title).focus({ preventScroll: true });
  }
  function open(x) {
    if (x[2]) return go(x[0]);
    say();
    if (!x[5]) return one(x[0]).catch(failed);
    history.pushState({ folder, loose, seek: seeking, one: x[0] }, "", "#files/one");
    follow();
  }

  // ---- The folders of the beginning, and at one side what is inside the one that is pointed at
  const inside = new Map();
  // Which ones were asked for since the folder was read: a window that changes its size does not ask again.
  let asked = new Set();
  let pointed = null;
  // What there is most of, at most five.
  const sorts_of = (list) => { const sum = {}; for (const x of list) sum[kind(x)] = (sum[kind(x)] ?? 0) + Math.sqrt(x[3] + 1e4); return Object.keys(sum).sort((a, b) => sum[b] - sum[a]).slice(0, 5); };
  function menu() {
    const list = heads_of().sort((a, b) => letters.compare(a[1], b[1])), free = raw.filter((x) => !x[2]);
    if (free.length) { list.push(["loose", t.files_loose, false]); inside.set("loose", [free.length, sorts_of(free)]); }
    names.replaceChildren(...list.map(([id, name, is_folder]) => {
      const b = press("", () => (is_folder ? go(id) : go(TOP, { loose: true })), is_folder ? "is-folder" : "");
      b.dataset.id = id;
      b.dataset.room = "";
      b.append(el("span", "", name), el("sup"));
      for (const what of ["pointerenter", "focus"]) b.addEventListener(what, () => point(id));
      return b;
    }));
    // As large as they fit, and smaller only the ones that are too long.
    const W = names.clientWidth, f = Math.min(W < 600 ? 58 : 100, Math.max(W < 600 ? 40 : 54, W < 600 ? 99 : (innerHeight - 310) / list.length / 1.05));
    for (const [n, x] of list.entries()) names.children[n].style.fontSize = `${Math.max(W < 600 ? 26 : 36, Math.min(f, (W - 70) / wide(x[1])))}px`;
    for (const x of list) number(x[0]);
    point(list.some((x) => x[0] === pointed) ? pointed : list[0][0]);
    const left = list.map((x) => x[0]).filter((id) => id !== "loose" && !asked.has(id));
    for (const id of left) asked.add(id);
    if (left.length) read_inside(left);
  }
  const name_of = (id) => [...names.children].find((b) => b.dataset.id === id);
  function number(id) {
    const got = inside.get(id), b = name_of(id);
    if (!got || !b) return;
    b.lastChild.textContent = num(got[0]);
    b.setAttribute("aria-label", `${b.firstElementChild.textContent}, ${t.files_things(num(got[0]), got[0])}`);
  }
  function point(id) {
    pointed = id;
    for (const b of names.children) b.classList.toggle("on", b.dataset.id === id);
    const kinds = inside.get(id)?.[1] ?? [], now = `${id} ${kinds}`;
    if (figure.dataset.of === now) return;
    figure.dataset.of = now;
    figure.replaceChildren(...kinds.map((k) => { const e = el("i"); e.dataset.thing = k; return e; }));
  }
  // What each one has is read little by little, and the panel does not wait for it.
  async function read_inside(ids) {
    const mine = turn, next = async () => {
      for (let id; mine === turn && here && (id = ids.shift());) {
        const got = await ask(`/api/files/folder/${id}`).catch(() => null);
        if (!got || mine !== turn) continue;
        inside.set(id, [got.all.length, sorts_of(got.all)]);
        number(id);
        if (pointed === id) point(id);
      }
    };
    await Promise.all([next(), next(), next()]);
  }
  async function in_water() {
    const got = await ask("/api/files/bin").catch(() => null), n = got?.all.length;
    if (got && n) thrown.replaceChildren(picture(kind_of(got.all[0][1], got.all[0][2])), el("span", "", el("b", "", t.files_thrown(num(n), n)), el("small", "", t.files_thrown_why)));
    thrown.dataset.some = n ? "yes" : "";
    thrown.hidden = !n || folder !== TOP || loose || seeking;
  }

  // ---- The order. In a list, folders go first
  const heads = orders.map((what) => {
    const b = press({ 1: t.by_name, 2: t.by_kind, 3: t.by_size, 4: t.by_date }[what], () => { if (way_of.by === what) way_of.down = !way_of.down; else Object.assign(way_of, { by: what, down: what > 2 }); keep_way(); show(); });
    b.dataset.by = what;
    return b;
  });
  sorts.append(heads[0], heads[3], heads[1], heads[2]);
  function sort() {
    const { by, down, list } = way_of, turned = down ? -1 : 1, focused = all[at]?.[0];
    all = (raw ?? []).filter((x) => !loose || !x[2]);
    if (!seeking) all.sort((a, b) => (list ? b[2] - a[2] : 0) || turned * (by === 1 ? letters.compare(a[1], b[1]) : by === 2 ? letters.compare(t.files_kinds[kind(a)], t.files_kinds[kind(b)]) : by === 3 ? a[3] - b[3] : Date.parse(a[4]) - Date.parse(b[4]) || 0) || letters.compare(a[1], b[1]));
    at = Math.max(0, all.findIndex((x) => x[0] === focused));
    for (const b of heads) {
      const on = Number(b.dataset.by) === by, label = b.textContent.replace(/ [↑↓]$/, "");
      b.textContent = on ? `${label} ${down ? "↓" : "↑"}` : label;
      b.setAttribute("aria-pressed", on);
      if (on) b.setAttribute("aria-label", `${label}, ${down ? t.files_down : t.files_up}`); else b.removeAttribute("aria-label");
    }
  }

  // ---- Everything in its place, for how it is seen now
  let high = 0;
  function show() {
    const now = mode(), root = folder === TOP && !loose;
    box.dataset.mode = now;
    sort();
    drawWay();
    const some = now !== "menu" && all.length > 0;
    sorts.hidden = now !== "list" || !some;
    names.hidden = now !== "menu";
    figure.hidden = !["menu", "found"].includes(now);
    figure.dataset.of = "";
    field.hidden = !some;
    water.toggleAttribute("data-stars", ["menu", "found"].includes(now));
    why.textContent = now === "big" && some ? `${t.files_orders[way_of.by]}. ${t.files_sizes}` : "";
    why.hidden = !why.textContent;
    tools.hidden = seeking || !raw;
    seek_one.hidden = !raw;
    order.hidden = now !== "big" || !some;
    make_too.hidden = now !== "menu";
    as_list.textContent = way_of.list ? t.files_as_names : t.files_as_list;
    if (upload) { upload.textContent = root ? t.send_files.send : t.files_here_up; upload.hidden = busy(); if (whole) whole.hidden = busy(); }
    words.parentElement.hidden = !seeking;
    thrown.hidden = !root || seeking || !thrown.dataset.some;
    rows.clear(); field.replaceChildren();
    if (now === "menu") menu(); else { figure.replaceChildren(); place_all(); }
    bar();
    paint();
    draw_found();
  }
  function place_all() {
    const W = field.clientWidth, more = document.documentElement.dataset.size === "large" ? 1.18 : 1, now = mode();
    if (!W || !all.length) { places = []; return; }
    if (now === "big") [places, high] = mixed(all, W, more);
    else {
      const h = Math.round((now === "found" ? (W < 600 ? 82 : 76) : W < 600 ? 62 : 50) * more);
      places = all.map((_, n) => ({ x: 0, y: n * h, w: W, h }));
      high = all.length * h;
    }
    field.style.height = `${high}px`;
  }

  function row(x, p) {
    const [id, name, is_folder, size, changed] = x, what = kind(x), now = mode(), b = el("button", `row-of ${{ big: "big", list: "lined", found: "found" }[now]}`), where = x[7] || t.at.files;
    b.type = "button";
    b.dataset.id = id;
    const said = [t.files_kinds[what], weight(size), day(changed)];
    if (now === "big") b.append(picture(what), named(x));
    else if (now === "list") b.append(picture(what), el("span", "called", name), ...said.map((s, i) => el("span", ["sort", "size", "when"][i], s)));
    else {
      // What was written is seen in the name.
      const [s] = parted(x), one = [...s].map((c) => plain(c) || c), i = one.join("").indexOf(plain(sought)), n = one.length;
      let a = 0, z = 0;
      if (i >= 0) { for (let k = 0; a < n && k < i; a++) k += one[a].length; z = a; for (let k = 0; z < n && k < plain(sought).length; z++) k += one[z].length; }
      const cut = [...s];
      b.append(picture(what), named(x, el("span", "", cut.slice(0, a).join(""), el("mark", "", cut.slice(a, z).join("")), cut.slice(z).join(""))), el("small", "", t.files_in(t.files_kinds[what], where)));
    }
    if (is_folder) b.classList.add("is-folder");
    b.setAttribute("aria-label", [name, ...said, x.length > 6 ? where : "", is_folder || x[5] ? "" : t.files_down_only].filter(Boolean).join(", "));
    b.title = name;
    b.draggable = true;
    if (p.f) { b.style.fontSize = `${p.f}px`; b.style.setProperty("--lit", `${Math.round(p.lit * 100)}%`); b.style.setProperty("--s", `${p.s}px`); }
    return b;
  }
  function paint() {
    if (!here || field.hidden || !places.length) return;
    const up = field.getBoundingClientRect().top, a = -up - innerHeight, z = -up + innerHeight * 2, near = [];
    places.forEach((p, n) => { if (p.y + p.h > a && p.y < z) near.push(n); });
    // The one of the keyboard stays, though it is far.
    if (all[at] && !near.includes(at)) { if (field.contains(document.activeElement)) at < (near[0] ?? 0) ? near.unshift(at) : near.push(at); else at = near[0] ?? 0; }
    const keep = new Set(near.map((n) => all[n][0]));
    // First those that go: placing the others must not move the one that has the focus.
    for (const [id, b] of rows) if (!keep.has(id)) { b.remove(); rows.delete(id); }
    let after = null;
    for (const n of near) {
      const x = all[n], p = places[n];
      let b = rows.get(x[0]);
      if (!b) { b = row(x, p); rows.set(x[0], b); }
      // In the page they go in their order too, for who hears it. One that is well placed is not touched, or it would lose the focus.
      const next = after ? after.nextSibling : field.firstChild;
      if (next !== b) field.insertBefore(b, next);
      after = b;
      b.dataset.n = n;
      b.tabIndex = n === at ? 0 : -1;
      Object.assign(b.style, { left: `${p.x}px`, top: `${p.y}px`, width: `${p.w}px`, height: `${p.h}px` });
      b.setAttribute("aria-pressed", picked.has(x[0]));
    }
  }
  let soon = 0, was_wide = 0, rises = 0;
  // Made again, as with another style, this one does nothing more.
  const over = () => {
    if (box.isConnected) return false;
    here = false;
    clearTimeout(clock);
    for (const [what, how] of [["scroll", later], ["resize", again], ["popstate", follow]]) removeEventListener(what, how);
    return true;
  };
  const later = () => { if (!over() && here) soon ||= requestAnimationFrame(() => { soon = 0; paint(); }); };
  const again = () => { if (over() || !here || !raw || box.clientWidth === was_wide) return; was_wide = box.clientWidth; show(); };
  addEventListener("scroll", later, { passive: true });
  addEventListener("resize", again);
  // The names are measured with their own letters.
  document.fonts?.load('500 20px "Host Grotesk"').then(() => { widths = new Map(); if (here && raw) show(); });
  function to(n) {
    if (!all.length || !places.length) return;
    at = Math.min(Math.max(n, 0), all.length - 1);
    const y = field.getBoundingClientRect().top + places[at].y, h = places[at].h;
    if (y < 130 || y + h > innerHeight - 220) scrollBy(0, y - innerHeight / 2);
    // It may be far from those that are drawn.
    let b = rows.get(all[at][0]);
    if (!b) { paint(); b = rows.get(all[at][0]); }
    b?.focus({ preventScroll: true });
    paint();
  }
  field.addEventListener("focusin", (e) => { const n = Number(e.target.dataset.n); if (n >= 0) { at = n; for (const b of rows.values()) b.tabIndex = b === e.target ? 0 : -1; } });
  // Up and down go to the nearest one there.
  function beside(n, way) {
    const p = places[n], x = p.x + Math.min(p.w, 200) / 2;
    let best = n, least = Infinity;
    places.forEach((q, i) => {
      const d = way * (q.y - p.y);
      if (d < 8 || d > 2000) return;
      const far = d * 3 + Math.max(0, q.x - x, x - q.x - q.w);
      if (far < least) { least = far; best = i; }
    });
    return best;
  }
  field.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const n = Number(e.target.dataset.n ?? at), big = mode() === "big";
    if (e.key === "Enter" && all[n] && !several) { e.preventDefault(); return void open(all[n]); }
    if (e.key === "Delete" && all[n]) { e.preventDefault(); if (!picked.has(all[n][0])) { picked = new Set([all[n][0]]); given = several = false; bar(); paint(); draw_found(); } return remove(chosen()); }
    const page = Math.max(1, Math.floor(innerHeight / (places[0]?.h ?? 50)) - 5);
    const next = { ArrowUp: () => (big ? beside(n, -1) : n - 1), ArrowDown: () => (big ? beside(n, 1) : n + 1), ArrowLeft: () => n - 1, ArrowRight: () => n + 1, PageUp: () => n - page, PageDown: () => n + page, Home: () => 0, End: () => all.length }[e.key];
    if (!next) return;
    e.preventDefault();
    to(next());
  });

  // ---- To look for something is the whole screen
  const words = el("input"), caret = el("i"), typed = el("label", "typed", words, caret);
  Object.assign(words, { type: "text", autocomplete: "off", spellcheck: false, maxLength: 120, enterKeyHint: "search" });
  words.setAttribute("aria-label", t.files_search);
  function seek(text) {
    if (text === sought) return;
    sought = text;
    look(true);
  }
  // The letters are as large as what is written lets them be.
  function size_of() {
    const W = typed.clientWidth, most = W < 600 ? 96 : Math.min(176, innerHeight * 0.2);
    if (!W) return;
    const f = Math.min(most, Math.max(34, (W - 24) / (wide(words.value) + 0.2)));
    typed.style.fontSize = `${f}px`;
    const end = words.selectionStart === words.value.length && words.selectionEnd === words.selectionStart, x = wide(words.value) * f - 0.02 * f * words.value.length;
    typed.classList.toggle("end", end && x < W - 12);
    caret.style.left = `${Math.max(0, x) + f * 0.05}px`;
  }
  words.addEventListener("input", () => { size_of(); clearTimeout(waits); waits = setTimeout(() => seek(words.value.trim()), 350); });
  for (const what of ["keyup", "click", "focus", "select"]) words.addEventListener(what, size_of);
  words.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); clearTimeout(waits); if (words.value.trim() !== sought) seek(words.value.trim()); else if (all.length) open(chosen()[0] ?? all[0]); }
    if (e.key === "ArrowDown" && all.length) { e.preventDefault(); to(0); }
    if (e.key === "Escape") { e.stopPropagation(); history.back(); }
  });
  // The first one is chosen already.
  function draw_found() {
    if (mode() !== "found") return;
    if (!picked.size && !several && all.length && asks.hidden) { picked.add(all[0][0]); given = true; bar(); paint(); }
    const [x] = chosen(), now = x ? kind(x) : "";
    if (figure.dataset.of === `? ${now}` ) return;
    figure.dataset.of = `? ${now}`;
    const e = el("i");
    e.dataset.thing = now;
    figure.replaceChildren(...(now ? [e] : []));
  }

  // ---- The addresses: one entry of the history for each folder, and one for what is open
  const go = (id, more) => { went = Date.now(); history.pushState({ folder: id, ...more }, "", "#files"); return follow(); };
  function drawWay() {
    const parts = seeking ? [[folder, path.at(-1)?.[1] ?? t.at.files], ["", t.files_everywhere]] : [[TOP, t.at.files], ...path, ...(loose ? [["", t.files_loose]] : [])], back = parts.slice(0, -1);
    way.replaceChildren(...back.flatMap(([id, name], i) => {
      const b = press(i ? name : `‹ ${name}`, () => (seeking ? history.back() : go(id)));
      if (!seeking) b.dataset.to = id;
      return i ? [el("span", "soft", "/"), b] : [b];
    }));
    // From the first one, to the place that it shares with the photos.
    if (!back.length) { const up = el("a", "", `‹ ${t.at.mine}`); up.href = "#mine"; way.append(up); }
    for (const x of way.querySelectorAll(":scope > .soft")) x.setAttribute("aria-hidden", "true");
    title.textContent = parts.at(-1)[1];
    field.setAttribute("aria-label", parts.at(-1)[1]);
  }
  // Reads the folder that is seen. `from` is the one where one was, to go back to it.
  async function look(moved = false, from = null, came = false) {
    const mine = ++turn, id = folder;
    clearTimeout(clock);
    if (moved) {
      shut(); raw = null; all = []; places = []; picked = new Set(); given = several = false; at = 0; hush(); say();
      show();
      said.replaceChildren(seeking && !sought ? "" : el("progress"));
      if (seeking && !sought) return;
    }
    try {
      const got = seeking ? { path, ...await ask("/api/files/search", { text: sought }) } : await ask(`/api/files/folder/${id}`);
      if (mine !== turn) return;
      const focused = field.contains(document.activeElement) && document.activeElement.dataset.id;
      path = got.path;
      raw = got.all;
      asked = new Set();
      // A place that has nothing more in it is not one.
      const ids = new Set(raw.map((x) => x[0]));
      for (const x of picked) if (!ids.has(x)) picked.delete(x);
      if (from && folder === TOP) pointed = from;
      show();
      said.replaceChildren(...(all.length || mode() === "menu" ? (got.more ? [el("p", "soft", t.files_too_many)] : []) : [el("p", "none", seeking ? t.files_none_found : id === TOP && !loose ? t.files_none_yet : t.files_empty)]));
      if (folder === TOP && !loose && !seeking) in_water();
      const back = all.findIndex((x) => x[0] === (from ?? focused));
      if (mode() === "menu") { if (from && here) (name_of(from) ?? title).focus(); }
      else if (back >= 0) { if (at_last === from && from) { picked = new Set([from]); at_last = null; bar(); } to(back); }
      else if (moved && here && came && !seeking) title.focus({ preventScroll: true });
      if (large.open) { if (waiting) see(shown); else label(); }
    } catch (e) {
      if (mine !== turn) return;
      if (e.message === "enter") return void (here && enter());
      if (e.message === "gone") {
        raw = null; all = []; show();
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
  let done = Promise.resolve();
  function follow() {
    if (over() || !here) return done;
    const { folder: id = TOP, one, seek: looks = false, loose: free = false } = history.state ?? {}, was = folder, same = id === was && looks === seeking && free === loose;
    if (!same || !raw && !seeking) {
      const up = path.some(([x]) => x === id) || id === TOP;
      // The way below the one where it goes: the one that was entered.
      const list = [[TOP], ...path].map(([x]) => x), next = at_last ?? (loose && id === TOP ? "loose" : up ? list[list.indexOf(id) + 1] : null);
      // The way is known before reading it, or almost.
      const into = raw?.find((x) => x[0] === id);
      if (id !== was) path = up ? path.slice(0, list.indexOf(id)) : into && !seeking ? [...path, [id, into[1]]] : [[id, "…"]];
      folder = id;
      loose = free;
      clearTimeout(waits);
      if (looks && !seeking) { sought = words.value = ""; }
      const opened = looks && !seeking;
      seeking = looks;
      scrollTo(0, 0);
      done = look(true, next ?? null, !same);
      if (opened) { words.focus({ preventScroll: true }); size_of(); }
    }
    // What was looked for is not kept, so what was opened from there is not known after opening the page again.
    if (one && looks && !sought) history.replaceState({ folder, loose, seek: true }, "", "#files");
    else if (one) { if (!large.open) { large.showModal(); see(one); } else if (shown !== one) see(one); }
    else if (large.open) large.close();
    return done;
  }
  addEventListener("popstate", follow);

  // One touch chooses, and another one opens. With Ctrl or Shift, several.
  field.addEventListener("click", (e) => {
    const b = e.target.closest(".row-of"), n = b ? all.findIndex((x) => x[0] === b.dataset.id) : -1;
    if (n < 0) { if (!several && !seeking) unpick(); return; }
    // The second of a double click lands on what the first one brought.
    if (e.detail > 1 && Date.now() - went < 600) return;
    const x = all[n], [id] = x;
    at = n;
    if (given && (e.shiftKey || e.ctrlKey || e.metaKey)) picked = new Set();
    given = false;
    const start = e.shiftKey && last ? all.findIndex((y) => y[0] === last) : -1;
    if (start >= 0) for (const y of all.slice(Math.min(start, n), Math.max(start, n) + 1)) picked.add(y[0]);
    else if (several || e.ctrlKey || e.metaKey) { if (!picked.delete(id)) picked.add(id); }
    else if (picked.size === 1 && picked.has(id)) return void open(x);
    else picked = new Set([id]);
    if (picked.size > 1) several = true;
    if (!e.shiftKey) last = id;
    note.replaceChildren();
    hush();
    paint();
    draw_found();
    // What can be done with it comes over the last ones. Not before a second click has had its time.
    clearTimeout(rises);
    rises = setTimeout(() => {
      const under = tray.hidden || !b.isConnected ? 0 : b.getBoundingClientRect().bottom + 12 - tray.getBoundingClientRect().top;
      if (under > 0) scrollBy({ top: under, behavior: document.documentElement.dataset.rests === "yes" ? "auto" : "smooth" });
    }, 350);
  });
  // With the mouse, one or those that are chosen are taken to a folder, or to one of the way above.
  let carried = null;
  const onto = (e) => { const b = carried && e.target.closest?.(".is-folder, .way [data-to]"), id = b?.dataset.to ?? b?.dataset.id; return id && !carried.some((x) => x[0] === id) ? [b, id] : []; };
  const over_it = (b) => { for (const x of box.querySelectorAll(".into")) if (x !== b) x.classList.remove("into"); b?.classList.add("into"); };
  field.addEventListener("dragstart", (e) => {
    const b = e.target.closest?.(".row-of"), x = all.find((x) => x[0] === b?.dataset.id);
    if (!x) return e.preventDefault();
    carried = picked.has(x[0]) ? chosen() : [x];
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("application/x-odiseus", "");
  });
  box.addEventListener("dragover", (e) => { const [b] = onto(e); over_it(b); if (b) { e.preventDefault(); e.dataTransfer.dropEffect = "move"; } });
  box.addEventListener("dragend", () => { carried = null; over_it(); });
  box.addEventListener("drop", (e) => {
    const [b, id] = onto(e), list = carried;
    carried = null;
    over_it();
    if (!b) return;
    e.preventDefault();
    Promise.resolve(move(list, id, b.dataset.to ? b.textContent.replace("‹ ", "") : all.find((x) => x[0] === id)[1])).catch(failed);
  });
  box.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || large.open || place.open) return;
    if (several || (picked.size && !seeking)) unpick(); else if (seeking) history.back();
  });

  // One, whole.
  const { large, stage, title: caption, count, get: keep, ends } = viewer((n) => step(n), t.files_before, t.files_after);
  let shown = null, showing = 0, waiting = false;
  const those = () => all.filter((x) => x[5]);
  function label() {
    const list = those(), i = list.findIndex((x) => x[0] === shown);
    ends(i <= 0, i < 0 || i === list.length - 1);
    count.textContent = i < 0 ? "" : `${num(i + 1)} / ${num(list.length)}`;
  }
  async function see(id) {
    const mine = ++showing;
    shown = id;
    keep.href = `/api/files/get/${id}`;
    stage.replaceChildren(el("progress"));
    caption.textContent = "";
    // After opening the page again, its folder is still being read: `look` comes back here.
    waiting = !raw;
    if (waiting) return;
    const what = all.find((x) => x[0] === id), url = `/api/files/see/${id}`;
    if (what) at = all.indexOf(what);
    label();
    if (!what?.[5]) return stage.replaceChildren(el("p", "", t.files_gone));
    caption.textContent = what[1];
    large.setAttribute("aria-label", what[1]);
    large.dataset.as = what[5];
    const first = () => fetch(url, { headers: { Range: "bytes=0-0" } }).catch(() => null);
    // The page is not told if what fails is the server or the file.
    const broken = async () => {
      const r = await first();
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
      const r = await first();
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
    history.replaceState({ folder, loose, seek: seeking, one: next[0] }, "", "#files/one");
    see(next[0]);
  }
  large.addEventListener("close", () => { showing++; shown = null; waiting = false; stage.replaceChildren(); if (here && raw) to(at); });
  box.append(head, typed, more_of, sending, figure, names, said, sorts, field, place, tray, thrown, water, large);
  let busy = () => false;
  show();

  return {
    box,
    // If this place is the one that is seen.
    at(on) {
      if (on === here) return;
      here = on;
      if (on) { const had = !!raw, told = unseen ? [...note.childNodes] : []; unseen = false; follow(); say(...told); if (had) look(); } else { clearTimeout(clock); if (large.open) large.close(); }
    },
    again() { if (here && !picked.size && !several && asks.hidden && (!seeking || sought)) look(); },
    // Where what is uploaded goes. What is looked for is not a folder.
    folder: () => folder,
    seen: () => here && !seeking && !large.open && !place.open,
    // What uploads, with its two buttons among the others.
    uploads(send) {
      [upload, whole] = send.buttons;
      busy = send.busy;
      tools.append(upload);
      sending.append(send);
      show();
    },
  };
}

// What was deleted in the last days is in the water. The newest floats, and it goes down and comes apart little by little.
export function trash({ ask, trouble, enter }) {
  const box = el("div", "sunk"), days = el("p", "soft"), note = el("div", "note"), list = el("ul", "things"), rest = el("div", "buttons"), boat = el("i"), top = el("div", "over-water"), way = el("nav", "way"), up = el("a", "", `‹ ${t.at.files}`), title = el("h1", "", t.files_bin);
  const other = el("p", "else", `${t.bin_else} `), copies = el("a", "", t.files_in_backups);
  let here = false, turn = 0, all = [], shown = 0, long = 30;
  up.href = "#files";
  copies.href = "#mine/recover";
  other.append(copies);
  way.append(up);
  boat.dataset.boat = "";
  top.append(boat, el("div", "", way, title), days);
  for (const e of [way, title, days, note]) e.dataset.room = "";
  note.setAttribute("role", "status");
  const water = el("div", "deep", list, rest, other);
  water.dataset.sea = "deep";
  water.dataset.stars = "";
  box.append(top, note, water);
  const press = presser((e) => (e.message === "enter" ? enter() : note.replaceChildren(el("p", "bad", why_not(e)))));
  function more() {
    list.append(...all.slice(shown, shown + 60).map(([id, name, is_folder, size, at, where]) => {
      const left = at ? Math.max(0, Math.ceil(long - (Date.now() / 1000 - at) / 86400)) : null, gone = left === null ? 0 : 1 - left / long, what = kind_of(name, is_folder), line = el("li"), thing = el("i"), back = press(t.bin_back, async () => {
        const got = await ask("/api/files/restore", { id }), next = line.nextElementSibling ?? line.previousElementSibling, see = el("a", "", t.files_see);
        see.href = "#files";
        see.addEventListener("click", (e) => { e.preventDefault(); history.pushState({ folder: got.folder }, "", "#files"); dispatchEvent(new HashChangeEvent("hashchange")); });
        note.replaceChildren(el("p", "", `${t.files_back(got.name)} `, see));
        line.remove();
        if (!list.children.length) { if (shown < all.length) more(); else empty(); }
        ((next?.isConnected ? next : list).querySelector("button") ?? see).focus({ preventScroll: true });
      });
      back.setAttribute("aria-label", `${t.bin_back}: ${name}`);
      thing.dataset.thing = what;
      thing.dataset.broken = (0.03 + gone * 0.55).toFixed(2);
      thing.append(picture(what));
      line.append(thing, el("div", "", el("b", "", name), left === null ? "" : el("span", "", t.files_left(left)), el("span", "", [where || t.at.files, size == null ? "" : weight(size)].filter(Boolean).join(", "))), back);
      return line;
    }));
    shown += 60;
    rest.replaceChildren(...(shown < all.length ? [press(t.back_rest, more)] : []));
  }
  const empty = () => { rest.replaceChildren(); title.textContent = t.files_bin_none; list.replaceChildren(); };
  async function look() {
    const mine = ++turn;
    if (!list.children.length) list.replaceChildren(el("li", "", el("progress")));
    try {
      const got = await ask("/api/files/bin");
      if (mine !== turn) return;
      ({ all } = got);
      long = got.days || 30;
      shown = 0;
      days.textContent = (document.documentElement.dataset.style === "classic" ? t.bin_why : t.files_bin_why)(long);
      title.textContent = t.files_bin;
      list.replaceChildren();
      if (all.length) more(); else empty();
    } catch (e) {
      if (mine !== turn) return;
      if (e.message === "enter") return void (here && enter());
      list.replaceChildren(el("li", "", trouble(e, look)));
    }
  }
  return { box, at(on) { if (on === here) return; here = on; if (on) { note.replaceChildren(); look(); } }, again() { if (here) look(); } };
}
