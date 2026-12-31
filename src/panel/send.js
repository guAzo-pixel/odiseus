// Uploading photos (docs/specs/photos-inside.md) and files (docs/specs/files-inside.md). One goes after another. It goes on while
// one looks at other sections, and stops if the page is closed.
import { el, presser } from "/shell.js";
import { kind_of } from "/kinds.js";
import { lang, t } from "/words.js";

// The SHA-1 of a file, piece by piece: the browser's own needs it whole in memory, and a video can be
// larger than that. It only tells if a file is already there; it protects nothing.
export function sha1() {
  const h = new Int32Array([0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0]), w = new Int32Array(80), rest = new Uint8Array(64);
  let kept = 0, long = 0;
  function block(b, at) {
    for (let i = 0; i < 16; i++, at += 4) w[i] = (b[at] << 24) | (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3];
    for (let i = 16; i < 80; i++) { const x = w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]; w[i] = (x << 1) | (x >>> 31); }
    let [a, b1, c, d, e] = h;
    for (let i = 0; i < 80; i++) {
      const f = i < 20 ? ((b1 & c) | (~b1 & d)) + 0x5a827999 : i < 40 ? (b1 ^ c ^ d) + 0x6ed9eba1 : i < 60 ? ((b1 & c) | (b1 & d) | (c & d)) + 0x8f1bbcdc : (b1 ^ c ^ d) + 0xca62c1d6;
      const x = (((a << 5) | (a >>> 27)) + f + e + w[i]) | 0;
      e = d; d = c; c = (b1 << 30) | (b1 >>> 2); b1 = a; a = x;
    }
    h[0] += a; h[1] += b1; h[2] += c; h[3] += d; h[4] += e;
  }
  function add(b) {
    long += b.length;
    let at = 0;
    if (kept) {
      at = Math.min(64 - kept, b.length);
      rest.set(b.subarray(0, at), kept);
      kept += at;
      if (kept < 64) return;
      block(rest, 0);
      kept = 0;
    }
    for (; at + 64 <= b.length; at += 64) block(b, at);
    rest.set(b.subarray(at));
    kept = b.length - at;
  }
  return {
    add,
    end() {
      const bits = long * 8, last = new Uint8Array((kept < 56 ? 56 : 120) - kept + 8), v = new DataView(last.buffer);
      last[0] = 0x80;
      v.setUint32(last.length - 8, Math.floor(bits / 2 ** 32));
      v.setUint32(last.length - 4, bits >>> 0);
      add(last);
      return [...h].map((x) => (x >>> 0).toString(16).padStart(8, "0")).join("");
    },
  };
}
async function sum(file, stopped) {
  const s = sha1();
  for (let at = 0; at < file.size; at += 1 << 20) {
    if (stopped()) return null;
    s.add(new Uint8Array(await file.slice(at, at + (1 << 20)).arrayBuffer()));
  }
  return s.end();
}

// What browsers leave without a kind, as Chrome does with those of an iPhone.
const ends = /\.(heic|heif|avif|jxl|dng|cr2|cr3|nef|arw|raf|orf|rw2|mov|mp4|m4v|mkv|avi|3gp|webm|mts|m2ts|jpe?g|png|gif|webp|tiff?)$/i;
const good = (f) => /^(image|video)\//.test(f.type) || ends.test(f.name);

const press = presser(console.error);

// What the photos and the files do each in its way: what is taken, how the server is asked for one and what is said.
const kinds = {
  photos: {
    app: "photos", good, address: () => "/api/photos/add", stamp: (file) => [["X-Taken", new Date(file.lastModified).toISOString()]],
    // `yes`, `no` or `bin`. Without a size, only to know if the app answers.
    have: async (ask, one, sum, size) => (await ask("/api/photos/have", { sums: [sum], size }))[0],
  },
  files: {
    app: "files", good: () => true, address: (one) => `/api/files/add/${one.to}`, stamp: (file, sum) => [["X-Changed", Math.floor(file.lastModified / 1000)], ["X-Sum", sum]],
    have: async (ask, one, sum, size) => ((await ask("/api/files/have", { folder: one.to, name: one.file.name, size, sum })).name == null ? "no" : "yes"),
  },
};
// Music and audiobooks go with their folders, and the server says what is there already.
for (const app of ["navidrome", "audiobookshelf"]) kinds[app] = {
  app, good: () => true, address: () => `/api/library/${app}/add`, stamp: () => [], unsummed: true,
  name: (one) => [...(one.dirs ?? []), one.file.name].join("/"),
  // Only to know if the server answers.
  have: async (ask) => { await ask(`/api/library/${app}/here`); return "no"; },
};
// The folders of what is sent are made on the way, each one once.
async function place(one, ask, made) {
  let to = one.into;
  for (const [i, name] of one.dirs.entries()) {
    const key = [one.into, ...one.dirs.slice(0, i + 1)].join("/");
    if (!made.has(key)) made.set(key, (await ask("/api/files/make", { folder: to, name, join: true })).id);
    to = made.get(key);
  }
  one.to = to;
}
// What is on its way lives here and not in the page, which is made again now and then.
const lines = {};
const line_of = (kind) => (lines[kind] ??= { kind: kinds[kind], work: null, draw: () => {}, spot: () => {}, came: () => {}, go_in: () => {}, hands: null });

function send(one, w, l, sum) {
  const { file } = one;
  return new Promise((ok, no) => {
    const r = new XMLHttpRequest();
    w.now = r;
    r.open("POST", l.kind.address(one));
    r.setRequestHeader("X-Name", encodeURIComponent(l.kind.name?.(one) ?? file.name));
    for (const [name, value] of l.kind.stamp(file, sum)) r.setRequestHeader(name, value);
    r.setRequestHeader("Content-Type", "application/octet-stream");
    r.responseType = "json";
    r.upload.addEventListener("progress", (e) => { w.sent = e.loaded; l.draw(); });
    r.addEventListener("load", () => (r.status === 200 ? ok(r.response) : no(new Error(r.response?.error ?? (r.status === 502 || r.status === 400 ? "net" : "failed")))));
    for (const why of ["error", "abort", "timeout"]) r.addEventListener(why, () => no(new Error("net")));
    r.send(file);
  });
}

// What nobody solves by going on with the next one.
const all_stop = ["net", "photos", "photos_key", "files", "files_key", "enter", "busy"];

// `lost` are those that could not even be read.
async function run(files, ask, l, lost = []) {
  const { app, have } = l.kind, made = new Map();
  const w = (l.work = { files, at: 0, sent: 0, fresh: 0, same: 0, bin: 0, ids: [], months: null, other: [], bad: lost.map((name) => [{ file: { name } }, "read"]), why: "", over: false, stop: false, now: null });
  let told = Date.now();
  l.draw();
  for (; w.at < files.length && !w.stop; w.at++) {
    const one = files[w.at], { file } = one;
    w.sent = 0;
    l.draw();
    let s = null, sent = false;
    for (let tries = 0; ; tries++) {
      try {
        if (!l.kind.good(file) || (app === "photos" && !file.size)) throw new Error("kind");
        s ??= l.kind.unsummed ? "" : await sum(file, () => w.stop).catch(() => { throw new Error(app === "files" ? "read" : "kind"); });
        if (w.stop) break;
        if (one.dirs && app === "files") await place(one, ask, made);
        const there = await have(ask, one, s, file.size);
        if (w.stop) break;
        if (there === "bin") w.bin++;
        else if (there === "yes") w.same++;
        else {
          sent = true;
          const got = await send(one, w, l, s);
          if ((app === "files" || l.kind.name) && got?.name && got.name !== file.name) w.other.push(got.name);
          if (app === "files" || got?.new) w.fresh++; else w.same++;
          if (got?.new && got.id) w.ids.push(got.id);
        }
        break;
      } catch (e) {
        if (w.stop) break;
        // A cut of a moment is not told.
        if ((["net", "busy"].includes(e.message) && tries < 3) || (e.message === app && sent && !tries)) { w.sent = 0; await new Promise((ok) => setTimeout(ok, 2000 * (tries + 1))); if (w.stop) break; continue; }
        // Is it all, or only this file? The app hangs up on some that it does not want.
        if (sent && ["net", app].includes(e.message)) {
          const lives = await have(ask, one, s, app === "photos" ? 0 : file.size).catch(() => null);
          if (w.stop) break;
          if (lives) { if (lives === "yes") w.same++; else w.bad.push([one, "failed"]); break; }
        }
        if (all_stop.includes(e.message)) { w.why = e.message; w.stop = true; } else w.bad.push([one, e.message]);
        break;
      }
    }
    if (w.stop) break;
    if (Date.now() - told > 5000) { told = Date.now(); l.came(); }
  }
  w.over = true;
  w.now = null;
  l.came();
  l.draw();
  if (w.why === "enter") l.go_in();
  else if (w.ids.length && w.ids.length <= MOST) places(w, ask, l);
}

// In which month each new photo is: it is the one when it was taken, and an old one is far below. Until
// the app has read it, that month can be another, so it is asked twice. With many of them it is not asked.
const MOST = 60;
async function places(w, ask, l) {
  for (const wait of [1500, 6000]) {
    await new Promise((ok) => setTimeout(ok, wait));
    if (l.work !== w) return;
    const months = new Map();
    for (let at = 0; at < w.ids.length; at += 6) {
      const some = w.ids.slice(at, at + 6), found = await Promise.all(some.map((id) => ask(`/api/photos/about/${id}`).then((x) => x.month, () => null)));
      if (l.work !== w) return;
      some.forEach((id, i) => { if (found[i]) months.set(found[i], [...(months.get(found[i]) ?? []), id]); });
    }
    if (!months.size || JSON.stringify([...months]) === JSON.stringify([...(w.months ?? [])])) continue;
    w.months = months;
    l.came();
    l.spot();
  }
}

addEventListener("beforeunload", (e) => { if (Object.values(lines).some((l) => l.work && !l.work.over)) e.preventDefault(); });

// `ask` is how the page calls the server, `changed` what to do when there are new ones, `enter` without a
// session, `here` says if they are what is seen, `into` in which folder the files go and `see` shows
// the new photos of a month.
export function sending({ ask, changed, enter, here, into, see, library }) {
  const what = library ?? (into ? "files" : "photos"), l = line_of(what), its = library ? t.lib.send : into ? t.send_files : null, say = its ? { ...t, ...its, send_why: { ...t.send_why, ...its.send_why } } : t;
  // Those that take folders.
  const tree = !!(into || library);
  const box = el("div", "send"), pick = el("input"), said = el("div"), end = el("div", "end");
  // Here from the beginning, or what is written in it would not be read aloud.
  end.setAttribute("role", "status");
  pick.type = "file";
  pick.multiple = true;
  // With these names an iPhone gives the original.
  if (!tree) pick.accept = "image/*,video/*,.heic,.heif,.mov";
  if (library) pick.accept = "audio/*,image/*,.flac,.m4a,.m4b,.opus,.m3u,.m3u8,.pls,.cue";
  pick.hidden = true;
  const free = () => !l.work || l.work.over;
  const start = (files, lost = []) => { if (files.length + lost.length && free()) run(files, ask, l, lost); };
  // Each file with the folder where it goes, and those that have to be made on the way.
  const as_one = (file, dirs = file.webkitRelativePath?.split("/").slice(0, -1) ?? []) => (into ? { file, dirs, into: into() } : tree ? { file, dirs } : { file });
  pick.addEventListener("change", () => { start([...pick.files].map((f) => as_one(f))); pick.value = ""; });
  const chosen = library && t.lib[library === "navidrome" ? "songs" : "books"];
  const choose = press(chosen ? chosen.choose : say.send, () => { pick.webkitdirectory = false; pick.click(); }, "main");
  // Whoever draws the page puts them where they go.
  choose.title = say.send_drop;
  box.buttons = [choose];
  box.busy = () => !!l.work;
  if (tree && "webkitdirectory" in pick) { const whole = press(t.send_folder, () => { pick.webkitdirectory = true; pick.click(); }); box.buttons.push(whole); }
  box.append(pick, said, end);
  // Where to let go of them, drawn (R9).
  if (library) {
    const zone = el("button", "drop-here", el("b", "", t.lib.drop[library]), el("span", "", chosen.or_choose));
    zone.type = "button";
    zone.addEventListener("click", () => choose.click());
    box.prepend(zone);
    box.buttons.push(zone);
    box.append(el("div", "buttons", ...box.buttons.filter((b) => b !== zone)));
  }

  const num = (n) => n.toLocaleString(lang), bar = el("progress"), line = el("p"), name = el("p", "soft name"), stay = el("p", "soft", t.send_stay);
  const stop = press(t.send_stop, () => { if (l.work) { l.work.stop = true; l.work.now?.abort(); l.draw(); } });
  const rising = el("i"), going = el("div", "going", rising, line, bar, name, stay, el("div", "buttons", stop));
  let shown = null;
  // Where the new photos are, below what was done.
  const spot = el("div", "spots");
  l.spot = () => {
    const on = spot.contains(document.activeElement);
    tell();
    if (on) spot.querySelector("button")?.focus({ preventScroll: true });
  };
  const tell = () => {
    const w = l.work, all = [...(w?.months ?? [])].sort(([a], [b]) => (a < b ? 1 : -1)), n = w?.ids.length ?? 0;
    if (!see || !n) return spot.replaceChildren();
    const named = (m) => new Date(`${m}-15T12:00:00Z`).toLocaleDateString(lang, { timeZone: "UTC", month: "long", year: "numeric" });
    const go = (label, [m, ids]) => press(label, () => see(ids, m));
    const know = all.reduce((k, [, ids]) => k + ids.length, 0) === n;
    if (know && all.length === 1) return spot.replaceChildren(el("p", "", t.send_in(named(all[0][0]), n)), el("div", "buttons", go(t.send_see(n), all[0])));
    spot.replaceChildren(el("p", "", know ? t.send_in_many(num(all.length)) : t.send_by_day), all.length ? el("div", "buttons", ...all.slice(0, 4).map((x) => go(named(x[0]), x)), all.length > 4 ? el("span", "soft", t.send_months_more(num(all.length - 4), all.length - 4)) : "") : "");
  };
  l.came = changed;
  l.go_in = enter;
  l.draw = () => {
    const w = l.work, lost = document.activeElement === document.body || box.contains(document.activeElement);
    // What just ended is closed first: one thing to press at a time.
    for (const b of box.buttons) b.hidden = !!w;
    if (!w) { end.replaceChildren(); return said.replaceChildren(); }
    if (!w.over) {
      const file = w.files[w.at]?.file;
      if (shown !== w) { end.replaceChildren(); said.replaceChildren(going); if (lost && here()) stop.focus({ preventScroll: true }); }
      shown = w;
      line.textContent = w.stop ? t.send_stopping : t.send_going(num(Math.min(w.at + 1, w.files.length)), num(w.files.length));
      bar.max = w.files.length;
      // The end of a large one is the app keeping it.
      bar.value = w.at + (file?.size ? Math.min(w.sent / file.size, 1) * 0.98 : 0);
      bar.setAttribute("aria-label", line.textContent);
      rising.dataset.rise = kind_of(file?.name ?? "");
      rising.dataset.on = (bar.value / bar.max).toFixed(3);
      name.textContent = file?.name ?? "";
      return;
    }
    if (shown === "over") return;
    shown = "over";
    const left = w.files.slice(w.at), some = [w.fresh && say.send_fresh(num(w.fresh), w.fresh), w.same && say.send_same(num(w.same), w.same), w.bin && t.send_bin(num(w.bin), w.bin)].filter(Boolean);
    const why = w.why && w.why !== "enter" ? (say.send_why[w.why] ?? t[`e_${w.why}`] ?? t.e_failed) : "";
    end.replaceChildren(el("h2", "", w.why ? t.send_cut : w.stop ? t.send_stopped : t.send_done));
    if (why) end.append(el("p", "", why));
    for (const x of some) end.append(el("p", "", x));
    if (w.other.length) end.append(el("p", "", t.send_other(w.other.slice(0, 3), w.other.length)));
    if (w.bin) { const a = el("a", "", t.bin_see); a.href = "#photos/bin"; end.lastChild.append(" ", a); }
    if (w.stop && left.length) end.append(el("p", "", t.send_left(num(left.length), left.length)));
    if (w.bad.length) {
      end.append(el("p", "", t.send_bad(num(w.bad.length), w.bad.length)), el("ul", "", ...w.bad.slice(0, 5).map(([{ file: f }, e]) => el("li", "", `${f.name}: ${e === "kind" ? say.send_kind : e === "read" ? t.send_unread : e === "full" ? t.send_full : e === "name" ? t.files_name : t.send_failed}`))));
      if (w.bad.length > 5) end.append(el("p", "soft", t.send_more(num(w.bad.length - 5))));
    }
    l.spot();
    end.append(spot);
    const again = [...w.bad.filter(([, e]) => !["kind", "read"].includes(e)).map(([f]) => f), ...(w.stop ? left : [])];
    end.append(el("div", "buttons", again.length ? press(t.send_again, () => { shown = null; start(again); }, "main") : "", press(t.send_ok, () => { l.work = null; shown = null; l.draw(); choose.focus({ preventScroll: true }); })));
    said.replaceChildren();
    if (lost && here()) end.querySelector("button").focus({ preventScroll: true });
  };
  l.draw();

  // A folder that is dropped is read here, piece by piece. The browser forgets what was dropped as soon as this waits.
  async function drop(data) {
    const all = tree ? [...data.items].map((i) => i.webkitGetAsEntry?.()).filter(Boolean) : [], found = [], lost = [];
    if (!all.some((e) => e.isDirectory)) return start([...data.files].map((f) => as_one(f, [])));
    // One that cannot be read is told at the end, and the others go on.
    const read = (entry, dirs) => inside(entry, dirs).catch(() => { lost.push([...dirs, entry.name].join("/")); });
    const inside = async (entry, dirs) => {
      if (entry.isFile) return void found.push(as_one(await new Promise((ok, no) => entry.file(ok, no)), dirs));
      const r = entry.createReader();
      for (let some; (some = await new Promise((ok, no) => r.readEntries(ok, no))).length;) for (const e of some) await read(e, [...dirs, entry.name]);
    };
    for (const e of all) await read(e, []);
    start(found, lost);
  }
  // A file that is dropped a little out of place does not take the page away.
  const files = (e) => [...(e.dataTransfer?.types ?? [])].includes("Files");
  // What was already in the page is not a file of anybody.
  let own = false;
  let over = 0;
  const off = () => { over = 0; document.documentElement.classList.remove("dropping"); };
  const on = {
    // One that was stopped has no end.
    dragstart: (e) => { own = !e.defaultPrevented; },
    dragend: () => { own = false; },
    pointerdown: () => { own = false; },
    dragenter: (e) => { if (files(e) && !own && here()) { over++; e.preventDefault(); document.documentElement.classList.add("dropping"); } },
    dragover: (e) => { if (files(e)) { e.preventDefault(); if (here()) e.taken = !own && free(); e.dataTransfer.dropEffect = e.taken ? "copy" : "none"; } },
    dragleave: () => { if (over && !--over) off(); },
    drop: (e) => { if (!files(e)) return; e.preventDefault(); off(); if (!own && here()) drop(e.dataTransfer); },
  };
  l.hands?.abort();
  l.hands = new AbortController();
  for (const [name, f] of Object.entries(on)) addEventListener(name, f, { signal: l.hands.signal });
  return box;
}
