// The panel. All text goes in as text, never as HTML.
import { lang, t } from "/words.js";
import { files as folders } from "/files.js";
import { photos as gallery } from "/photos.js";
import { sending } from "/send.js";
import { brand, menu, route, shut } from "/shell.js";
import { grounds, hulls, sea, tones } from "/sea.js";
import { allowed, change, chosen, code as lookCode, decode, follow, less, longest, look, parts as homeParts, read as readLook, sets, suits } from "/look.js";

document.documentElement.lang = lang;
const main = document.getElementById("main");
document.querySelector("header").append(brand());

// make("p", {class: "soft"}, "text", child…)
function make(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v === true) e.setAttribute(k, "");
    else if (v !== false && v != null) e.setAttribute(k, v);
  }
  e.append(...children.filter((c) => c != null));
  return e;
}
// One drawing for the whole panel. What is touched on it has a button in the page that does the same.
let touched = () => {};
// Without it, the page says the same.
let drawing;
try { drawing = sea((place, id) => touched(place, id)); } catch (e) { console.warn(e); drawing = { canvas: "", tell() {}, at() {}, wear() {} }; }
const named_as = () => look.server.trim() || "Odiseus";
follow(() => {
  drawing.wear(look);
  document.querySelector("#menu .brand")?.replaceChildren(brand(named_as()));
  if (document.body.className === "in" && route().at === "home") document.title = named_as();
});
const modern = () => look.style === "modern";
// The pages before entering, and the ones that need the whole screen, have no menu.
const show = (...parts) => {
  shut();
  document.body.className = "out";
  main.replaceChildren(...[modern() && drawing.canvas, ...parts].filter(Boolean));
  drawing.at("door");
};
// `data-own`: a part that opens itself, by what the page remembers of it.
// Draws a part again without taking the focus away from the button that somebody is on.
function redraw(box, parts) {
  const on = box.contains(document.activeElement) ? document.activeElement : null, like = on && `${on.tagName} ${on.textContent}`;
  const at = on ? [...box.querySelectorAll(on.tagName)].filter((e) => `${e.tagName} ${e.textContent}` === like).indexOf(on) : 0;
  const opened = [...box.querySelectorAll("details[open] > summary")].map((e) => e.textContent);
  box.replaceChildren(...parts.filter((p) => p != null));
  for (const e of box.querySelectorAll("details > summary")) if (opened.includes(e.textContent) && !e.parentElement.hasAttribute("data-own")) e.parentElement.open = true;
  if (on) [...box.querySelectorAll(on.tagName)].filter((e) => `${e.tagName} ${e.textContent}` === like)[at]?.focus({ preventScroll: true });
}
const goto = (to) => make("a", { class: "button", href: `#${to[0]}` }, to[1]);

class Refused extends Error {}

async function call(path, body) {
  let r;
  try {
    r = await fetch(path, body === undefined ? {} : {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
  } catch {
    throw new Refused("net");
  }
  const answer = await r.json().catch(() => ({}));
  if (!r.ok) throw new Refused(r.status === 502 ? "net" : answer.error ?? "failed");
  return answer;
}

// WebAuthn speaks in bytes; the server, in base64 for addresses.
const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const text = (b) => btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

async function passkey(how, options) {
  if (!navigator.credentials || !window.PublicKeyCredential) throw new Refused("no_passkey");
  options.challenge = bytes(options.challenge);
  if (options.user) options.user.id = bytes(options.user.id);
  for (const list of [options.allowCredentials, options.excludeCredentials]) {
    for (const c of list ?? []) c.id = bytes(c.id);
  }
  let c;
  try {
    c = await navigator.credentials[how]({ publicKey: options });
  } catch (e) {
    throw new Refused(e.name === "InvalidStateError" ? "known" : "cancel");
  }
  const r = c.response;
  const response = { clientDataJSON: text(r.clientDataJSON) };
  if (how === "create") {
    response.attestationObject = text(r.attestationObject);
    response.transports = r.getTransports?.();
  } else {
    response.authenticatorData = text(r.authenticatorData);
    response.signature = text(r.signature);
    response.userHandle = r.userHandle ? text(r.userHandle) : null;
  }
  return { id: c.id, rawId: text(c.rawId), type: c.type, response, extensions: c.getClientExtensionResults() };
}

async function enter() {
  const { id, question } = await call("/api/enter/start", {});
  await call("/api/enter/finish", { id, answer: await passkey("get", question.publicKey) });
}

// Asks for the passkey only if it is needed, without losing what is on the page.
const sure = (ask) => ask().catch(async (e) => {
  if (e.message !== "again") throw e;
  await enter();
  return ask();
});

async function addDevice(name, link) {
  const { id, question } = await call("/api/device/start", { name, link });
  return call("/api/device/finish", { id, answer: await passkey("create", question.publicKey) });
}

// A button that works once at a time and says what went wrong next to it.
function button(label, action, kind = "") {
  const b = make("button", { type: "button", class: kind }, label);
  b.addEventListener("click", () => run(b, action));
  return b;
}
// To the heading of what has just been drawn, so that a keyboard or a screen reader goes on from there.
function head(box) {
  const h = [...box.querySelectorAll("h1")].find((x) => x.offsetWidth);
  if (!h) return;
  h.tabIndex = -1;
  h.focus({ preventScroll: true });
}
async function run(b, action) {
  // Not `disabled`: that takes the focus away.
  if (b.getAttribute("aria-disabled") === "true") return;
  const mine = document.activeElement === b;
  b.parentElement.querySelector(".bad")?.remove();
  b.setAttribute("aria-disabled", "true");
  try {
    await action(b);
    if (mine && !b.isConnected && document.activeElement === document.body) head(main);
  } catch (e) {
    if (!(e instanceof Refused)) console.error(e);
    const why = e instanceof Refused ? e.message : "failed";
    if (why === "enter") return start();
    const says = make("p", { class: "bad", role: "alert" }, why === "again" ? t.again : t[`e_${why}`] ?? t.e_failed);
    b.after(says);
    if (why === "again") says.after(button(t.enter, async () => { await enter(); await start(); }));
  } finally {
    b.removeAttribute("aria-disabled");
  }
}

const guessName = () => (/Android|iPhone|iPad|Mobile/.test(navigator.userAgent) ? t.my_phone : t.my_computer);
const day = (s) => new Date(s * 1000).toLocaleDateString(lang, { dateStyle: "medium" });
const command = () => make("p", {}, make("code", {}, "sudo odiseus panel link"));

function addPage(link) {
  const name = make("input", { value: guessName(), maxlength: 40, autocomplete: "off" });
  show(make("section", {},
    make("h1", {}, t.add_first), make("p", {}, t.add_first_why),
    make("label", {}, t.name, name),
    button(t.add, async () => {
      const { codes } = await addDevice(name.value, link);
      return codes ? codesPage(codes) : start();
    }, "main")));
}

function codesPage(codes) {
  const copy = button(t.copy, async () => {
    await navigator.clipboard.writeText(codes.join("\n"));
    copy.textContent = t.copied;
  });
  show(make("section", {},
    make("h1", {}, t.codes_title), make("p", {}, t.codes_why),
    make("ul", { class: "codes" }, ...codes.map((c) => make("li", {}, c))),
    make("p", {}, copy), button(t.saved, () => (chosen() ? start() : stylePage()), "main")));
}

// The two ways to see the panel. It is changed as soon as one is touched.
function styles(done) {
  const pick = (style) => make("button", { type: "button", class: "style", "aria-pressed": String(look.style === style), onclick: () => { change({ style }); done(style); } },
    make("span", { class: `sample ${style}`, "aria-hidden": "true" }), make("b", {}, t.style[style]), make("span", { class: "soft" }, t.style_why[style]));
  return make("div", { class: "styles" }, pick("modern"), pick("classic"));
}
// Every other choice about the look. It is seen at once, and nothing of it is sent.
function lookPage(again) {
  const dab = (...colors) => { const e = make("i", { class: "dab" }); e.style.background = `linear-gradient(90deg, ${colors.map((c, i) => `${c} ${i * 100 / colors.length}% ${(i + 1) * 100 / colors.length}%`).join(", ")})`; return e; };
  const dabs = { ground: (v) => dab(grounds[v]), tone: (v) => dab(tones[v][0][1], tones[v][1][3]), hull: (v) => dab(...hulls[v]) };
  const one = (name) => make("fieldset", {}, make("legend", {}, t.look_of[name][0]), make("div", { class: "chips" }, ...allowed[name].map((v, i) =>
    make("label", {}, make("input", { type: "radio", name: `look-${name}`, value: v, checked: look[name] === v, onchange: () => { change({ [name]: v }); mark(); } }), dabs[name]?.(v), t.look_of[name][1][i]))));
  const group = (title, ...inside) => make("details", { class: "in" }, make("summary", {}, title), ...inside.filter(Boolean));
  const server = make("input", { maxlength: longest, autocomplete: "off", placeholder: t.look_server_as, oninput: (e) => change({ server: e.target.value }) });
  server.value = look.server;
  const shown = make("fieldset", {}, make("legend", {}, t.look_home), ...homeParts.map((p, i) => make("label", { class: "pick" }, make("input", { type: "checkbox", checked: !look.hide.includes(p), onchange: (e) => { change({ hide: e.target.checked ? look.hide.filter((h) => h !== p) : [...look.hide, p] }); mark(); } }), t.look_parts[i])), make("p", { class: "soft" }, t.look_home_why));
  const own = make("code", {}), other = make("input", { autocomplete: "off", spellcheck: "false", placeholder: "ODI-", maxlength: 60 }), said = make("p", { role: "status" });
  // The style and the name stay when everything else changes at once.
  const all = (what) => { change({ ...readLook("{}"), style: look.style, server: look.server, ...what }); again(); };
  const ready = Object.entries(sets).map(([name, set]) => { const b = button(t.look_sets[name], () => all(suits(set))); return [b, readLook(JSON.stringify(suits(set)))]; });
  const mark = () => {
    own.textContent = lookCode();
    for (const [b, set] of ready) b.setAttribute("aria-pressed", String(Object.keys(allowed).every((k) => k === "style" || look[k] === set[k]) && !look.hide.length));
  };
  mark();
  return [
    make("h3", {}, t.look_ready), make("div", { class: "buttons sets" }, ...ready.map(([b]) => b)),
    group(t.look_colors, one(modern() ? "ground" : "light"), one("tone")),
    group(t.look_ship, make("label", {}, t.look_server, server), one("sail"), one("hull"), modern() ? one("labels") : null),
    group(t.look_read, one("size"), one("contrast"), one("motion"), less.matches ? make("p", { class: "soft" }, t.look_less) : null, one("edges")),
    group(t.at.home, shown),
    group(t.look_copy, make("p", {}, t.look_copy_why), make("p", {}, own),
      make("label", {}, t.look_other, other), make("div", { class: "buttons" }, button(t.look_use, () => {
        const found = decode(other.value);
        if (found) { change(found); return again(); }
        said.textContent = t.look_not_code;
      })), said),
    make("div", { class: "buttons looks-end" }, button(t.look_reset, () => { change(readLook("{}")); again(); })),
  ];
}
function stylePage() {
  const again = (style) => { stylePage(); document.querySelector(`.sample.${style}`)?.parentElement.focus(); };
  show(make("section", {}, make("h1", {}, t.style_pick), make("p", {}, t.style_later), styles(again),
    make("div", { class: "buttons" }, button(t.style_go, () => { change({}); return start(); }, "main"))));
}

function picture({ width, dark }) {
  // Black on white with a margin in any theme, or cameras do not read it.
  const size = 6, edge = 4, side = (width + 2 * edge) * size;
  const canvas = make("canvas", { width: side, height: side, class: "qr", role: "img", "aria-label": "QR" });
  const ink = canvas.getContext("2d");
  ink.fillStyle = "#fff";
  ink.fillRect(0, 0, side, side);
  ink.fillStyle = "#000";
  [...dark].forEach((d, i) => {
    if (d === "1") ink.fillRect((i % width + edge) * size, (Math.floor(i / width) + edge) * size, size, size);
  });
  return canvas;
}

function otherPage(code) {
  show(make("section", {}, make("h1", {}, t.add_other), make("p", {}, t.other_why), picture(code),
    make("p", { class: "soft link" }, code.link)), make("p", {}, button(t.back, start)));
}

function enterPage() {
  show(make("section", {},
    make("h1", {}, t.hello), make("p", {}, t.enter_why),
    button(t.enter, async () => { await enter(); await start(); }, "main")),
  make("p", {}, button(t.lost, lostPage)));
}

function lostPage() {
  const code = make("input", { autocomplete: "off", autocapitalize: "characters", spellcheck: "false" });
  const go = button(t.use_code, async () => { await call("/api/enter/code", { code: code.value }); await start(); }, "main");
  code.addEventListener("keydown", (e) => { if (e.key === "Enter") go.click(); });
  show(make("section", {}, make("label", {}, t.code, code), make("p", { class: "soft" }, t.code_why), go),
    make("section", {}, make("p", {}, t.lost_all), command()),
    make("p", {}, button(t.back, enterPage)));
}

const capital = (s) => t.parts[s] ?? ({ qbittorrent: "qBittorrent", opencloud: "OpenCloud" }[s] ?? (s.charAt(0).toUpperCase() + s.slice(1)));
// What it is for goes first: nobody has to know the name of an app.
const called = (s) => (t.roles[s] ? `${t.roles[s]} (${capital(s)})` : capital(s));
const nameOf = (about) => (about === "host" ? t.server : about === "caddy" ? t.caddy : capital(about));

// How the server is. It draws itself again while something is being done.
function status(apps, bar, codes) {
  const part = (name) => make("section", { class: name });
  const box = part("status"), rest = part("rest"), strip = make("div", { class: "strip" }, box), cards = make("div", { class: "cards" }), news = part("news"), newer = part("news"), hands = part("news"), copies = part("news"), tunnel = part("news");
  const turns = make("tbody"), warned = make("div");
  let last = null;
  let drawn = "", clock, seen = false, tired = false, asked = false, over = false, making = false;
  // A look that nobody asked for does not take away what somebody is reading.
  let unasked = false, heard = 0;
  const want = (order) => async () => {
    for (let left = 60; ; left--) {
      try { await call("/api/do", order); break; } catch (e) {
        if (e.message === "net") refresh();
        // Only that look is in the way: the button waits for it.
        if (e.message !== "busy" || !unasked || !left) throw e;
        await new Promise((ok) => setTimeout(ok, 1000));
      }
    }
    seen = !["look", "plan"].includes(order.do); tired = false;
    await refresh();
  };

  const matter = (m) => {
    const [what, hint] = t.kinds[m.kind] ?? t.kinds.unknown;
    const a = m.action, buttons = [];
    let note = hint;
    if (a.do === "restart") buttons.push(button(t.restart, want({ do: "restart", app: a.app })));
    else if (a.do === "release") {
      note = t.release_why;
      buttons.push(button(t.release, want({ do: "release", id: a.id })));
    } else if (a.do === "decide") {
      note = t.keep_why;
      if (a.replace) buttons.push(button(t.replace, async () => {
        if (confirm(`${a.id}\n\n${t.replace_sure}`)) await want({ do: "replace", id: a.id, seen: a.seen })();
      }));
      buttons.push(button(t.keep, want({ do: "keep", id: a.id })));
    } else if (a.do === "update") {
      buttons.push(button(t.update_end, want({ do: "finish", app: a.app })), button(t.update_back, async () => {
        if (confirm(t.back_sure)) await want({ do: "rollback", app: a.app })();
      }));
    } else if (["save", "kept", "copies"].includes(m.kind)) buttons.push(goto(["backups", t.go_backups]));
    else if (m.kind === "outside") buttons.push(goto(["devices", t.go_devices]));
    else if (a.do === "words" && !hint) note = t.see;
    return make("li", { class: "matter" }, make("p", {}, make("b", {}, nameOf(m.about)), `: ${what}.`),
      a.id ? make("p", { class: "soft" }, make("code", {}, a.id)) : null,
      note ? make("p", { class: "soft" }, note) : null,
      buttons.length ? make("div", { class: "buttons" }, ...buttons) : null);
  };

  const size = (b) => (b < 2 ** 20 ? `${Math.ceil(b / 1024)} KB` : b < 2 ** 30 ? `${Math.ceil(b / 2 ** 20)} MB` : `${(b / 2 ** 30).toFixed(b < 2 ** 34 ? 1 : 0)} GB`);
  const moment = (s) => new Date(s * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });

  // While a person is choosing, or saving a key, what arrives does not redraw it.
  let choosing = false;
  const again = async () => { choosing = false; drawn = ""; await refresh(); if (here().startsWith("backups/")) location.hash = "backups"; };
  // A key is made when somebody asks for it with a button, never because of an address.
  let sure_key = false;
  const makeKey = () => { if (making) return; sure_key = true; opened = ""; if (here() === "backups/key") open(); else location.hash = "backups/key"; };
  async function newKey(b, still) {
    if (!sure_key) {
      choosing = true;
      copies.replaceChildren(make("h1", {}, t.key_new), make("p", {}, t.key_old), make("div", { class: "buttons" }, button(t.key_new, makeKey), button(t.cancel, again)));
      return head(copies);
    }
    sure_key = false;
    making = true;
    const { key } = await call("/api/backup/key", {}).finally(() => { making = false; });
    if (!still()) return;
    choosing = true;
    const end = make("input", { maxlength: 12, autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    const copy = button(t.key_copy, async () => { await navigator.clipboard.writeText(key); copy.textContent = t.key_copied; });
    copies.replaceChildren(make("h1", {}, t.key_title), make("p", {}, t.key_why),
      make("p", { class: "link" }, make("code", {}, key)),
      make("div", { class: "buttons" }, copy, button(t.key_file, async () => {
        const text = `${t.key_text(new Date().toLocaleDateString(lang, { dateStyle: "long" })).replace(/^/gm, "# ")}\n${key}\n`;
        const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
        make("a", { href: url, download: "odiseus-backup-key.txt" }).click();
        setTimeout(() => URL.revokeObjectURL(url), 60000);
      })),
      make("label", {}, t.key_end, end),
      button(t.key_done, async () => { await call("/api/backup/key/keep", { end: end.value }); if (b.key && b.every !== "never") return again(); choosing = false; await refresh(); location.hash = "backups/where"; }, "main"),
      make("div", { class: "buttons" }, button(t.cancel, again)));
    head(copies);
  }
  async function choose(b, still) {
    const p = await call("/api/backup/places", {});
    if (!still()) return;
    choosing = true;
    const before = (d) => b?.folder.startsWith(`${d}/`) ?? false;
    const where = make("select", {},
      ...p.disks.map((d) => make("option", { value: d.path, selected: before(d.path) }, `${d.path} (${size(d.free)} ${t.will_free})`)),
      make("option", { value: "", selected: b?.own_disk && b.every !== "never" }, `${t.own_disk} (${size(p.own)} ${t.will_free})`));
    const every = make("select", {}, ...Object.entries(t.every).map(([value, text]) => make("option", { value, selected: value === b?.every }, text)));
    if (!b || b.every === "never") every.value = "day";
    const own = make("p", { class: "bad" }, t.copies_own);
    const warn = () => { own.hidden = where.value !== "" || every.value === "never"; };
    where.onchange = every.onchange = warn;
    warn();
    copies.replaceChildren(make("h1", {}, t.copies_where), make("label", {}, t.copies_where, where), own,
      make("label", {}, t.copies_every, every), make("p", { class: "soft" }, t.copies_night),
      button(t.copies_save, async () => { await call("/api/backup/every", { every: every.value, disk: where.value || null }); await again(); }, "main"),
      make("div", { class: "buttons" }, button(t.cancel, again)));
    head(copies);
  }
  function photos(b, busy) {
    const p = b.photos, parts = [make("h3", {}, t.photos)];
    const bad = (text) => parts.push(make("p", { class: "bad" }, text));
    if (p.damaged) bad(t.photos_damaged);
    if (p.running) {
      const { done, total } = p.running;
      parts.push(make("p", {}, p.running.copied ? t.photos_ending : t.photos_running), total ? make("progress", { max: total, value: done }) : make("progress"));
      if (total) parts.push(make("p", {}, t.photos_done(size(done), size(total))));
      parts.push(make("p", { class: "soft" }, t.close_ok));
      if (!busy && !p.running.by_hand) parts.push(make("div", { class: "buttons" }, button(t.photos_stop, async () => { if (confirm(t.photos_sure)) { await call("/api/backup/photos/stop", {}); await refresh(); } })));
    } else if (p.last) parts.push(make("p", {}, t.photos_last(moment(p.last), size(p.size))));
    const failed = p.problem && !busy;
    if (!b.key || b.every === "never") bad(p.last ? t.photos_off : t.photos_none);
    if (failed) { bad(t.photos_problem); parts.push(make("details", {}, make("summary", {}, t.details), make("pre", {}, p.problem))); }
    if (b.key && b.every !== "never") {
      if (!failed && !p.last && !p.running) parts.push(make("p", {}, t.photos_first));
      if (b.own_disk) bad(t.photos_own);
    }
    return parts;
  }
  // What a section says while there is nothing in the server.
  const empty = () => [make("p", {}, t.first_add), make("div", { class: "buttons" }, goto(["add", t.at.add]))];
  function saved(s) {
    const b = s.backup;
    if (choosing) return;
    if (!b) return redraw(copies, [make("h1", {}, t.copies), ...empty()]);
    const parts = [make("h1", {}, t.copies)], buttons = [];
    // The first thing, while one is made: how it goes.
    if (saving(s)) { const [name, ...how] = doing(s); parts.push(make("h2", {}, name.textContent), ...how.filter(Boolean)); }
    else if (s.busy && s.work?.order.do === "save" && s.work.state === "done" && seen) parts.push(make("p", {}, t.save_done));
    if (!b.key) parts.push(make("p", { class: "bad" }, t.copies_none), make("p", {}, t.copies_why));
    else if (b.every === "never") parts.push(make("p", { class: "bad" }, t.copies_off));
    else {
      parts.push(make("p", {}, b.last ? `${t.copies_last} ${moment(b.last.at)} (${size(b.last.size)})` : t.copies_first));
      if (b.problem && !s.busy) parts.push(make("p", { class: "bad" }, b.last?.clean === false ? t.copies_odd : t.copies_problem), make("details", {}, make("summary", {}, t.details), make("pre", {}, b.problem)));
      else if (b.late) parts.push(make("p", { class: "bad" }, t.copies_late));
      parts.push(make("p", { class: "soft link" }, t.copies_at(t.every[b.every], b.folder, b.kept)));
      if (b.own_disk) parts.push(make("p", { class: "bad" }, t.copies_own));
      buttons.push(button(t.copies_now, want({ do: "save" })));
    }
    if (!b.key) buttons.push(button(t.copies_begin, makeKey, "main"));
    else {
      buttons.push(button(t.copies_change, () => { location.hash = "backups/where"; }), button(t.key_new, () => { if (confirm(t.key_old)) makeKey(); }));
      parts.push(make("p", { class: "soft" }, t.copies_back));
    }
    if (!s.busy) parts.push(make("div", { class: "buttons" }, ...buttons));
    if (b.photos) parts.push(...photos(b, s.busy));
    lost.hidden = !b.photos?.last;
    unlost.hidden = !lost.hidden;
    redraw(copies, parts);
  }
  // What is in the copies and not here. It has its own pace: what is typed is never redrawn.
  function rescue() {
    const zone = make("section", { class: "news" }), said = make("div", { "aria-live": "polite" }), list = make("ul");
    const words = make("input", { type: "search", autocomplete: "off", spellcheck: "false" }), old = make("input", { type: "checkbox" });
    let asked, later, wanted = null;
    const files = (l) => {
      const name = l.name?.split("/") ?? [], where = name.slice(0, -1).join("/");
      const more = [l.of, where, moment(l.at), size(l.size), l.old && t.back_version].filter(Boolean).join(", ");
      const take = (folder) => async () => {
        const path = folder ? l.folder : l.path;
        await sure(() => call("/api/back/hand", { copy: l.copy, path, folder }));
        wanted = path;
        await look();
        said.scrollIntoView({ block: "center" });
      };
      return make("li", { class: "found" }, make("p", {}, make("b", {}, name.at(-1) ?? t.back_photo), make("br"), make("span", { class: "soft" }, more)),
        make("div", { class: "buttons" }, button(t.back_take, take(false)), l.folder ? button(t.back_all(l.folder.split("/").at(-1)), take(true)) : null));
    };
    // The rest of a long list, a part at a time.
    function more(n, total) {
      if (n >= total) return;
      const end = make("li", { class: "soft" }, make("p", {}, t.back_more(n, total)), button(t.back_rest, async () => {
        const mine = turn;
        const { found } = await sure(() => call("/api/back/gone", { text: words.value, old: old.checked, skip: n }));
        if (mine !== turn) return;
        end.replaceWith(...found.items.map(files));
        if (found.items.length) more(n + found.items.length, found.total);
      }));
      list.append(end);
    }
    // An answer that comes late is of a search that nobody wants now.
    let turn = 0;
    async function look() {
      clearTimeout(asked);
      const mine = ++turn;
      let g;
      try {
        g = await call("/api/back/gone", { text: words.value, old: old.checked });
      } catch (e) {
        // The passkey can only be asked for with a touch.
        if (mine !== turn) return;
        if (e.message !== "again") throw e;
        first.hidden = tools.hidden = true;
        return said.replaceChildren(make("p", {}, t.again), make("div", { class: "buttons" }, button(t.back_see, async () => { await enter(); await look(); }, "main")));
      }
      if (mine !== turn) return;
      const h = g.handed, parts = [];
      if (g.running) {
        parts.push(make("p", {}, wanted ? t.back_taking : t.back_looking), make("progress"));
        asked = setTimeout(() => look().catch(() => {}), 1000);
      } else if (g.failed != null) parts.push(make("p", { class: "bad" }, t.back_failed), make("details", {}, make("summary", {}, t.details), make("pre", {}, g.failed)));
      else if (h) {
        const url = `/api/back/file/${h.id}`;
        parts.push(make("h3", {}, t.back_ready), make("p", { class: "link" }, `${h.name} (${size(h.size)})`));
        // Not every browser knows every kind of picture.
        if (/\.(jpe?g|png|gif|webp|avif|hei[cf])$/i.test(h.name)) parts.push(make("img", { src: url, alt: "", class: "seen", onerror: (e) => e.target.remove() }));
        parts.push(make("a", { class: "button main", href: url, download: h.name }, t.back_save), make("p", { class: "soft" }, t.back_then));
      }
      said.replaceChildren(...parts);
      // While something is taken out, the list stays as it was.
      if (g.running && wanted) return;
      const f = g.found, there = f.at != null;
      tools.hidden = !there;
      first.hidden = there || g.running;
      if (!there) return list.replaceChildren();
      made.textContent = `${t.back_at} ${moment(f.at)}`;
      list.replaceChildren(...f.items.map(files));
      if (!f.total) list.append(make("li", { class: "soft" }, words.value.trim() ? t.back_no_match : t.gone_none));
      else more(f.items.length, f.total);
    }
    const begin = async () => { wanted = null; await sure(() => call("/api/back/look", {})); await look(); };
    words.oninput = () => { clearTimeout(later); later = setTimeout(() => look().catch(() => {}), 300); };
    old.onchange = () => look().catch(() => {});
    const made = make("p", { class: "soft" });
    const first = make("div", { class: "buttons" }, button(t.back_look_gone, begin, "main"));
    const tools = make("div", { hidden: true }, make("label", {}, t.back_words, words), make("label", { class: "pick" }, old, t.back_old));
    const again = make("div", { class: "buttons" }, button(t.back_again, begin));
    tools.append(list, made, again);
    zone.append(make("details", { ontoggle: (e) => { if (e.target.open) look().catch(() => {}); else clearTimeout(asked); } }, make("summary", {}, make("h2", {}, t.gone_title)),
      make("p", {}, t.back_one_why), said, first, tools));
    return zone;
  }
  const lost = rescue(), unlost = make("section", { hidden: true }, make("h2", {}, t.gone_title), make("p", {}, t.gone_later), make("div", { class: "buttons" }, goto(["backups", t.go_backups])));
  // The access away from home: what is missing for it, one step at a time.
  let thinking = false, shown = null, adding = false, reading = false;
  // Who may come in from outside, and what each one opens.
  function who(s) {
    const o = s.outside, parts = [];
    if (!o.who) return [make("progress")];
    const tell = (body) => async () => { await call("/api/outside/who", body); drawn = ""; await refresh(); };
    if (o.who.damaged) return [make("p", { class: "bad" }, t.who_damaged), make("div", { class: "buttons" }, button(t.who_over, async () => { if (confirm(t.who_over_sure)) await tell({ what: "startover" })(); }))];
    const pick = (p) => {
      thinking = "who";
      const boxes = [...apps.keys()].map((a) => [a, make("input", { type: "checkbox", checked: p.apps.includes(a) })]);
      tunnel.replaceChildren(make("h1", {}, t.who_pick), make("p", { class: "link" }, p.login ?? t.who_nobody), make("p", { class: "soft" }, t.who_pick_why),
        make("div", {}, ...boxes.map(([a, b]) => make("label", { class: "pick" }, b, capital(a)))),
        make("div", { class: "buttons" }, button(t.who_save, async () => {
          await tell({ what: "person", person: p.id, apps: boxes.filter(([, b]) => b.checked).map(([a]) => a) })();
          thinking = false; drawn = ""; await refresh();
        }), button(t.cancel, async () => { thinking = false; away(last); })));
      head(tunnel);
    };
    for (const p of o.who.people) {
      const open = p.apps.filter((a) => apps.has(a)).map(capital).join(", ");
      parts.push(make("div", { class: "person" },
        make("p", {}, make("b", {}, p.mine ? t.who_you : p.login ?? t.who_nobody), make("br"),
          make("span", { class: "soft" }, p.mine ? t.who_all : open ? `${t.who_opens} ${open}` : t.who_none)),
        p.mine ? null : make("div", { class: "buttons" }, button(t.who_pick, async () => pick(p), open ? "" : "main")),
        make("ul", {}, ...p.devices.map((d) => make("li", { class: "row", "data-id": d.id },
          make("span", {}, d.name, make("br"), make("span", { class: d.blocked ? "bad" : "soft" }, d.blocked ? t.who_blocked : [d.system, d.online ? t.who_now : d.seen ? `${t.who_seen} ${moment(d.seen)}` : ""].filter(Boolean).join(", "))),
          button(d.blocked ? t.who_allow : t.who_block, async () => { if (d.blocked || confirm(t.who_block_sure)) await tell({ what: "device", device: d.id, blocked: !d.blocked })(); }))))));
    }
    const list = (all) => make("ol", {}, ...all.map((x) => make("li", {}, x)));
    const link = (url, label) => make("a", { class: "button", href: url, target: "_blank", rel: "noreferrer" }, label);
    // Whoever is added appears by itself while this is open.
    parts.push(make("details", { "data-own": true, open: adding, ontoggle: (e) => { if (adding !== e.target.open) { adding = e.target.open; if (adding) refresh(); } } }, make("summary", {}, t.who_add),
      make("h3", {}, t.who_mine), list(t.who_mine_steps), picture(o.get),
      make("h3", {}, t.who_other), list(t.who_other_steps), link(o.invite, t.who_invite)));
    // Asked for when somebody looks.
    const came = make("ul");
    const look = async () => {
      const all = await call("/api/outside/visits", {});
      const app = (a) => (a === "_panel" ? t.visits_panel : capital(a));
      came.replaceChildren(...(all.length ? all.map((v) => make("li", { class: "row" },
        make("span", {}, `${v.name}, ${app(v.app)}`, make("br"),
          make("span", { class: v.refused ? "bad" : "soft" }, [moment(v.from), v.to - v.from > 59 && `${t.visits_to} ${moment(v.to)}`, v.refused && t.visits_no].filter(Boolean).join(" ")), make("br"),
          make("span", { class: "soft" }, v.person)))) : [make("li", { class: "soft" }, t.visits_none)]));
    };
    const failed = (e) => came.replaceChildren(make("li", { class: "bad" }, t[`e_${e.message}`] ?? t.e_failed));
    parts.push(make("details", { "data-own": true, open: reading, ontoggle: (e) => { reading = e.target.open; if (reading) look().catch(failed); } }, make("summary", {}, t.visits), make("p", { class: "soft" }, t.visits_why), came));
    return parts;
  }
  function away(s) {
    // While somebody reads what will be done, nothing closes it.
    if (thinking === "who" && ["ready", "asking"].includes(s.outside?.stage) || thinking && !s.busy && !s.outside) return;
    thinking = false;
    const o = s.outside, parts = [make("h1", {}, t.away)], buttons = [];
    const say = (text, kind = "") => parts.push(make("p", { class: kind }, text));
    const steps = (all) => parts.push(make("ol", {}, ...all.map((x) => make("li", {}, x))));
    const site = (url, label, kind = "") => make("a", { class: `button ${kind}`, href: url, target: "_blank", rel: "noreferrer" }, label);
    const on = want({ do: "outside", on: true });
    if (!o) {
      say(t.away_why);
      if (route().sub === "what" && !s.busy) {
        thinking = true;
        return redraw(tunnel, [make("h1", {}, t.away), make("ul", { class: "said" }, ...t.away_will.map((x) => make("li", {}, x))),
          button(t.confirm, on, "main"),
          make("div", { class: "buttons" }, button(t.cancel, () => { location.hash = "devices"; }))]);
      }
      buttons.push(button(t.away_look, () => { location.hash = "devices/what"; }, "main"));
    } else {
      if (o.account) say(`${t.away_as} ${o.account}`, "soft link");
      if (o.stage === "ready") {
        if (!o.who?.damaged) say(t.away_ready);
        parts.push(...who(s));
        parts.push(make("details", {}, make("summary", {}, t.away_doubt), make("ul", { class: "said" }, ...t.away_doubts.map((x) => make("li", {}, x)))));
        if (o.expires != null) {
          say(t.away_key(Math.max(o.expires, 0)), o.expires < 30 ? "bad" : "soft");
          buttons.push(site(o.site, t.away_open));
        }
      } else if (o.stage === "approve") {
        parts.push(make("h3", {}, t.away_approve));
        steps(t.away_approve_steps(o.address));
        say(t.away_again, "soft");
        parts.push(site(o.site, t.away_open, "main"));
      } else if (o.stage === "signin" && o.link) {
        parts.push(make("h3", {}, t.away_sign));
        say(t.away_sign_why);
        if (shown?.of === o.link) parts.push(site(shown.link, t.away_open, "main"), picture(shown));
        else parts.push(make("div", {}, button(t.away_link, async () => { shown = { of: o.link, ...await call("/api/outside/link", {}) }; away(s); }, "main")));
      } else if (o.stage === "asking") parts.push(make("progress"));
      else if (o.stage === "signin") {
        say(t.away_wait);
        parts.push(make("progress"));
      } else if (o.stage === "offline") say(t.away_offline, "bad");
      else {
        say(t.away_stopped, "bad");
        buttons.push(button(t.away_on, on));
      }
      buttons.push(button(t.away_off, async () => { if (confirm(t.away_off_sure)) await want({ do: "outside", on: false })(); }));
    }
    if (s.busy && (!o || o.stage === "stopped")) parts.push(make("p", { class: "soft" }, t.e_busy));
    else if (!s.busy) parts.push(make("div", { class: "buttons" }, ...buttons));
    redraw(tunnel, parts);
  }
  // A new server: everything comes back from a backup. What is written there is not redrawn.
  let bringing = false;
  async function back(still) {
    const b = await call("/api/backup/found", {});
    if (!still()) return;
    bringing = true;
    if (!b.found.length) return news.replaceChildren(make("h1", {}, t.had), make("p", { class: "bad" }, t.back_none), make("div", { class: "buttons" }, button(t.look, () => back(still)), button(t.cancel, () => { location.hash = "add"; }))), head(news);
    const date = (m) => new Date(...[[0, 4], [4, 6], [6, 8], [9, 11], [11, 13]].map(([a, z], i) => Number(m.slice(a, z)) - (i === 1)));
    const which = make("select", {}, ...b.found.map((f) => make("option", { value: f.file }, `${moment(date(f.made) / 1000)} (${size(f.size)}${f.photos ? `, ${t.back_photos}` : ""})`)));
    const films = make("select", {}, make("option", { value: "" }, `${t.own_disk} (${size(b.own)} ${t.will_free})`),
      ...b.disks.map((d) => make("option", { value: d.path }, `${d.path} (${size(d.free)} ${t.will_free})`)));
    const key = make("textarea", { rows: 4, autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    const line = make("code", {});
    const alone = make("p", { class: "bad" }, t.back_alone);
    const show = () => {
      line.textContent = `sudo odiseus restore ${which.value} --data-root ${films.value || "/srv/odiseus/data"}`;
      alone.hidden = b.found.find((f) => f.file === which.value).photos;
    };
    which.onchange = films.onchange = show;
    show();
    news.replaceChildren(make("h1", {}, t.back_look), make("p", {}, t.back_what), make("label", {}, t.back_which, which), alone, make("label", {}, t.back_films, films),
      make("label", {}, t.back_key, key), make("p", { class: "soft" }, t.back_key_why), make("p", { class: "soft" }, t.back_time), make("p", { class: "link" }, line),
      make("div", {}, button(t.back_go, async () => {
        const ask = () => call("/api/backup/bring", { file: which.value, disk: films.value || null, key: key.value });
        // Finding the key takes time, and what is written here must not be lost.
        await sure(ask);
        key.value = "";
        seen = true;
        bringing = false;
        drawn = "";
        location.hash = "home";
        await refresh();
      }, "main")),
      make("div", { class: "buttons" }, button(t.cancel, () => { location.hash = "add"; })));
    head(news);
  }
  // The packages that are not here yet: what installing one would do, and a yes.
  function install(s) {
    const ask = (name, disk) => async () => { asked = name; await want({ do: "plan", package: name, disk })(); };
    const p = s.plan, first = !apps.size;
    if (!asked || p?.package !== asked) {
      const parts = s.offers.flatMap((name) => [make("h2", { "data-id": name }, t.packages[name].title), make("p", {}, t.packages[name].why),
        s.tight?.[name] ? make("p", { class: "bad" }, t.tight(s.tight[name]))
          : make("div", { class: "buttons" }, button(t.install_look, ask(name, null)))]);
      if (first) parts.push(make("h2", {}, t.had), make("p", {}, t.back_why), make("div", { class: "buttons" }, goto(["add/back", t.back_look])));
      const said = first ? [t.start_here, t.start_here_why] : [t.add_new, s.offers.length ? t.add_new_why : t.add_all];
      return [make("h1", {}, said[0]), make("p", {}, said[1]), ...parts];
    }
    const small = p.free < p.needed, about = t.packages[asked], mine = p.apps.filter((a) => !t.parts[a]);
    const pick = make("select", { onchange: () => run(pick, ask(asked, pick.value || null)) },
      make("option", { value: "" }, t.own_disk),
      ...p.disks.map((d) => make("option", { value: d.path, selected: d.path === p.folder }, `${d.path} (${size(d.free)} ${t.will_free})`)));
    // With apps, the folder of the data is chosen already.
    const other = first && p.disks.some((d) => d.path === p.folder);
    const stop = p.problems.length > 0;
    return [
      make("h1", {}, t.will), make("p", {}, t.will_apps(mine.length), " ", make("b", {}, mine.map(capital).join(", ")), "."),
      first ? null : make("p", {}, t.will_stay),
      p.docker ? null : make("p", {}, t.will_docker),
      first && p.disks.length ? make("label", {}, about.ask, pick) : null,
      make("p", {}, `${about.where} `, make("b", {}, p.folder), ` (${size(p.free)} ${t.will_free}). `, first ? t.where_why : ""),
      small ? make("p", { class: "bad" }, t.no_space(size(p.free), size(p.needed))) : null,
      stop && !small ? make("p", { class: "bad" }, t.prevented) : null,
      stop && !small ? make("ul", {}, ...p.problems.map((x) => make("li", {}, x))) : null,
      stop ? null : make("p", { class: "soft" }, t.will_time),
      stop ? null : make("div", {}, button(t.confirm, want({ do: "install", package: asked, disk: other ? p.folder : null }), "main")),
      make("div", { class: "buttons" }, button(t.cancel, async () => { asked = false; drawn = ""; await refresh(); })),
    ].filter(Boolean);
  }

  // The server does not answer: nothing of what was known is said as if it were now.
  let gone = false, missed = 0;
  const problems = ["disk", "space", "port", "backup", "update", "stopped", "silent", "missing", "unfinished", "gone", "changed", "name", "save", "kept", "copies", "outside", "newer", "unknown"];
  // The last look, unless it says nothing about now.
  const seenNow = (s) => (!gone && s.look_failed == null && !(s.old && !s.busy) ? s.report : null);
  // Everything that is wrong, the most serious first. The backups know more than the last look.
  function wrong(s) {
    const o = s.outside, b = s.backup;
    // Solved since the last look, on the website of the tunnel. And what the person has to do there is not broken.
    const fine = !o || ["signin", "approve"].includes(o.stage) || (o.stage === "ready" && !o.who?.damaged && !(o.expires != null && o.expires < 30));
    let all = (seenNow(s)?.matters ?? []).filter((m) => !(fine && m.kind === "outside"));
    if (gone) return [];
    const more = (kind) => all.push({ about: "host", kind, action: { do: "words" } });
    if (!fine && o.stage !== "asking" && !all.some((m) => m.kind === "outside")) more("outside");
    // What the backups say of themselves is newer, and tells the apps from the photos.
    const kept = b?.key ? [b.every !== "never" && !saving(s) && b.problem && "save", b.every !== "never" && !saving(s) && b.late && !b.problem && "copies", (b.photos?.problem || b.photos?.damaged) && "kept"].filter(Boolean) : [];
    // Without copies there is something to do, and it is said there.
    if (b && (!b.key || b.every === "never")) all = all.filter((m) => m.kind !== "copies");
    if (kept.length) { all = all.filter((m) => m.kind !== "copies"); kept.forEach(more); }
    // The same thing may be wrong in two ways that are said and solved alike.
    const said = new Set(), once = (m) => { const k = [m.about, m.kind, m.action.id ?? m.action.app].join(); return !said.has(k) && said.add(k); };
    const rank = (m) => (problems.indexOf(m.kind) + problems.length + 1) % (problems.length + 1);
    return all.filter(once).sort((a, b) => rank(a) - rank(b));
  }
  // Who came in with an invitation and has nothing chosen.
  const waiting = (s) => (s.outside?.who?.people ?? []).filter((p) => !p.mine && p.login && !p.devices.every((d) => d.blocked) && !p.apps.some((a) => apps.has(a)));

  // One is being made now: what was wrong with the last one is not said meanwhile.
  const saving = (s) => s.busy && !s.looking && s.work?.order.do === "save" && s.work.state === "running";
  // What is being done, step by step.
  // The server is still empty, because its backup did not come back.
  const back_failed = (s) => !apps.size && !s.busy && s.work?.order.do === "bring" && s.work.state !== "done" && (seen || s.work.recent);
  function doing(s) {
    const work = s.work?.state === "running" ? s.work : null, step = s.looking || s.taking ? null : work?.step, saves = step && saving(s) && t.save_steps[step.about];
    return [make("h1", {}, s.looking ? t.looking : s.taking ? t.back_taking : t.doing[work?.order.do] ?? t.doing.other),
      saves ? make("p", {}, `${t.step({ ...step, about: saves[0] })}. ${saves[1]}`) : step ? make("p", {}, t.step({ ...step, about: nameOf(step.about) })) : saving(s) ? make("p", {}, t.save_wait) : null,
      // Only what is done: the step that is being done does not count yet.
      step ? make("progress", { max: step.of, value: step.at - 1 }) : make("progress"),
      s.looking ? null : make("p", { class: "soft" }, t.close_ok)];
  }

  // What the page knows, as things of the drawing. The apps of the films are one island.
  const films = ["jellyfin", "seerr", "sonarr", "radarr", "prowlarr", "bazarr", "qbittorrent"];
  let offers = [];
  function drawn_from(s, r) {
    const states = new Map(r?.apps ?? []), mine = [...apps.keys()], group = mine.filter((a) => films.includes(a)), rest = mine.filter((a) => !films.includes(a));
    const isle = (id, name, all) => ({ id, name, off: all.every((a) => states.get(a) === "off"), wrong: all.some((a) => states.get(a) === "wrong") });
    const step = s.busy && s.work?.order.do === "install" ? s.work : null;
    // While one is being installed it is still an island that rises.
    offers = step ? [...new Set([...offers, ...s.offers, step.order.package])] : s.offers;
    // Always in the same order, so that nothing jumps when one begins.
    offers = Object.keys(t.packages).filter((id) => offers.includes(id));
    const kind = (d) => (/ios|android/i.test(d.system) ? "phone" : "computer");
    const boats = (s.outside?.who?.damaged ? [] : s.outside?.who?.people ?? []).flatMap((p) => p.devices.map((d) => ({ id: d.id, name: d.name, kind: kind(d), online: d.online, blocked: d.blocked, waiting: waiting(s).includes(p) && !d.blocked })));
    const weight = (d) => (d.waiting ? 0 : d.online ? 1 : d.blocked ? 3 : 2), b = s.backup;
    return {
      islands: [...(group.length > 1 ? [isle("cinema", t.films, group)] : group.map((a) => isle(a, capital(a), [a]))), ...rest.map((a) => isle(a, t.roles[a] ?? capital(a), [a]))],
      offers: offers.map((id) => ({ id, name: { multimedia: t.films, photos: t.roles.immich, files: t.roles.opencloud }[id], step: step?.order.package === id && step.step ? (step.step.at - 1) / step.step.of : 0 })),
      boats: boats.sort((x, y) => weight(x) - weight(y)),
      copies: b?.key ? [b.last && `${t.last_backup}: ${moment(b.last.at)}`, b.photos?.last && `${t.at.files}: ${moment(b.photos.last)}`].filter(Boolean) : [],
      photos: apps.has("immich"),
      guide: t.mine_guide,
    };
  }

  function draw(s) {
    last = s;
    saved(s);
    if (apps.size) away(s);
    else redraw(tunnel, [make("h1", {}, t.away), ...empty()]);
    // Once: after that it redraws itself.
    if (apps.size && !warned.firstChild) warned.append(notices(s.notices));
    const r = seenNow(s), parts = [], more = [], bad = wrong(s), waits = waiting(s);
    const b = s.backup, o = s.outside;
    const todo = gone ? [] : [
      ...waits.map((p) => [t.waits(p.login), t.waits_why, ["devices", t.go_devices]]),
      b && !b.key ? [t.copies_none, t.no_copies_why, ["backups", t.go_backups]] : null,
      b?.key && b.every === "never" ? [t.copies_off, t.no_copies_why, ["backups/where", t.copies_change]] : null,
      b?.key && b.own_disk && b.every !== "never" ? [t.at.backups, t.copies_own, ["backups/where", t.copies_change]] : null,
      o && ["signin", "approve"].includes(o.stage) ? [t.away_todo, t.away_todo_why, ["devices", t.go_devices]] : null,
      codes < 3 ? [`${t.codes_left} ${codes}`, t.few_codes, ["settings", t.at.settings]] : null,
    ].filter(Boolean);
    const left = todo.length;
    // New versions, but not while something is wrong or not known (R9).
    const packs = !s.busy && r && !bad.length ? [...new Set(s.updates.map((u) => u.package))] : [];
    if (packs.length) todo.push([t.update_title(s.updates.length), t.update_why, ["services", t.go_services]]);
    if (gone) parts.push(make("h1", { class: "warn", role: "alert" }, t.e_net), make("div", { class: "buttons" }, button(t.look, refresh)));
    else if (s.busy) parts.push(...doing(s));
    else {
      const first = bad[0], title = first && (t.heads[first.kind] ?? t.heads.unknown)(nameOf(first.about));
      // The server is still empty because its backup did not come back: that comes first.
      const back = back_failed(s);
      if (back) parts.push(make("h1", { class: "warn" }, t.back_not), make("p", {}, t.back_not_why), make("div", { class: "buttons" }, make("a", { class: "button main", href: "#add/back" }, t.back_retry)));
      else if (!apps.size && r && !bad.length) parts.push(make("h1", {}, t.start_here), make("p", {}, t.start_here_why), make("div", { class: "buttons" }, make("a", { class: "button main", href: "#add" }, t.at.add)));
      else {
        parts.push(make("h1", { class: !r || bad.length ? "warn" : "good" }, first ? title : !r ? (s.looked ? t.unsure : t.never) : left ? t.almost : t.all_good));
        if (bad.length > 1) parts.push(make("p", {}, t.and_more(bad.length - 1)));
        else if (r && !first && !left) parts.push(make("p", {}, t.nothing_to_do));
      }
      if (!back && s.work && (seen || (s.work.recent && s.work.state !== "done"))) parts.push(make("p", { class: s.work.state === "done" ? "soft" : "bad" }, s.work.state === "done" ? t.work_done : bad.length || !r ? t.work_failed : t.work_failed_fine));
      if (s.look_failed != null) parts.push(make("p", { class: "bad" }, t.look_failed));
      if (bad.some((m) => m.action.do === "repair")) {
        if (bad.some((m) => m.action.do === "decide")) parts.push(make("p", {}, t.decide_first));
        else parts.push(make("div", { class: "buttons" }, button(t.repair, want({ do: "repair" }), back ? "" : "main")), make("p", { class: "soft" }, t.repair_why));
      }
      // One that the heading and the button above already say is not said again.
      if (bad.length > 1 || first && (back_failed(s) || first.action.do !== "repair")) more.push(make("ul", {}, ...bad.map(matter)));
      const when = s.looked && moment(s.looked);
      parts.push(make("div", { class: "buttons looked" }, when ? make("span", { class: "soft" }, `${t.looked} ${when}`) : null, button(t.look, want({ do: "look" }), "plain")));
      // As in the terminal, with its own titles.
      const list = (title, lines) => (lines?.length ? [title, ...lines.map((l) => `  ${l}`), ""] : []);
      const said = [
        ...(s.look_failed != null ? [s.look_failed] : []),
        ...(s.work && s.work.state !== "done" && (seen || s.work.recent) ? [s.work.said] : []),
        ...(r && bad.length ? [...list("Checked:", r.checked), ...list("Probable cause (a guess, not checked):", r.guesses), ...list("What to do:", r.to_do)] : []),
      ].join("\n").trim();
      if (said) more.push(make("details", {}, make("summary", {}, t.details), make("pre", {}, said)));
    }
    redraw(box, parts);
    redraw(rest, more);
    // The ship says the same. While it is repaired it comes back step by step.
    const mending = s.busy && s.work?.order.do === "repair" && s.work.step;
    drawing.tell({ hurt: mending ? 1 - (mending.at - 1) / mending.of : bad.length ? 1 : 0, known: !gone && (!!mending || !!r), ...drawn_from(s, r) });
    const extra = [];
    for (const name of packs) {
      const mine = s.updates.filter((u) => u.package === name);
      extra.push(make("h2", {}, t.update_title(mine.length)),
        make("ul", {}, ...mine.map((u) => make("li", {}, make("b", {}, capital(u.app)), make("br"), make("span", { class: "soft" }, `${u.from} → ${u.to}`)))),
        make("p", { class: "soft" }, t.update_why),
        make("div", { class: "buttons" }, button(t.update_all, async () => { if (confirm(t.update_sure)) await want({ do: "update", package: name })(); }, name === packs[0] ? "main" : "")));
    }
    redraw(newer, extra);
    redraw(hands, r?.manual.length && !s.busy ? [make("h2", {}, t.yours), make("p", { class: "soft" }, t.yours_why),
      make("ul", {}, ...r.manual.map((id) => make("li", { class: "row" }, make("span", {}, id), button(t.release, want({ do: "release", id })))))] : []);
    if (!bringing) redraw(news, s.busy ? (s.work?.order.do === "install" && !s.looking ? doing(s) : [make("h1", {}, t.at.add), make("p", { class: "soft" }, t.e_busy)]) : install(s));
    // New apps are here: the page is another one now.
    if (!s.busy && ["install", "bring"].includes(s.work?.order.do) && (s.work.state === "done" || s.work.order.do === "bring") && seen) {
      location.hash = "home";
      over = true;
      return void start();
    }
    const states = new Map(r?.apps ?? []);
    const shown = (name) => { if (turning && turned.order.app === name) return make("span", { class: "state waiting" }, t.working); const state = states.get(name); return make("span", { class: `state ${state ?? "unknown"}` }, state ? t.states[state] : t.not_known); };
    // What a touch on "Turn off" did, under the app itself, until something else is done.
    const turned = ["stop", "start"].includes(s.work?.order.do) && (seen || s.work.recent) && !gone ? s.work : null, turning = turned && s.busy && turned.state === "running";
    const named = (label, e) => { e.setAttribute("aria-label", label); return e; };
    const titled = (name) => { const [a, b] = modern() && t.roles[name] ? [t.roles[name], capital(name)] : [capital(name), t.roles[name]]; return [make("b", {}, a), b ? make("small", {}, b) : null]; };
    const row = (name, ...more) => make("tr", { "data-id": name }, make("td", {}, ...titled(name).filter(Boolean)), make("td", {}, shown(name)), ...more);
    // As the order left it: the look that comes after it takes a while.
    // Once it has looked again, only what it found counts.
    const known = turned && !turning && r && s.looked > turned.ended ? states.get(turned.order.app) : null;
    if (turned?.state === "done" && s.looking && !known) states.set(turned.order.app, turned.order.do === "stop" ? "off" : "right");
    const agrees = !known || (turned.state === "done") === (known === (turned.order.do === "stop" ? "off" : "right"));
    const how_turned = () => {
      const { do: what, app } = turned.order, say = t.turned[what];
      return make("tr", { class: "how" }, make("td", { colspan: 3 },
        turning ? make("p", {}, say[0](called(app))) : make("p", { class: turned.state === "done" ? "" : "bad" }, turned.state === "done" ? say[1](called(app)) : say[2](called(app))),
        turning ? make("progress") : null, turned.state === "done" || turning ? null : make("details", {}, make("summary", {}, t.details), make("pre", {}, turned.said))));
    };
    redraw(turns, [...apps].flatMap(([name, url]) => {
      const off = states.get(name) === "off";
      return [row(name, make("td", { class: "do" }, off ? null : make("a", { class: "button", href: url, "aria-label": `${t.app_open} ${capital(name)}` }, t.app_open),
        s.busy || gone ? null : named(`${off ? t.app_on : t.app_off} ${capital(name)}`, button(off ? t.app_on : t.app_off, async () => {
          if (off || confirm(t.off_sure(called(name), (s.users[name] ?? []).map(called).join(", ")))) await want({ do: off ? "start" : "stop", app: name })();
        })))), turned?.order.app === name && agrees ? how_turned() : null].filter(Boolean);
    }));
    // The rest of Home: each thing with the way to its section.
    const card = (kind, title, ...inside) => make("section", { class: `card ${kind}`, "data-part": { [t.at.services]: "services", [t.last_backup]: "copy", [t.away]: "away" }[title] }, make("h2", {}, title), ...inside);
    const inside = (o?.who?.people ?? []).filter((p) => p.mine || p.apps.some((a) => apps.has(a))).flatMap((p) => p.devices).filter((d) => !d.blocked).length;
    const told = chosen() ? null : card("wide", t.new_look, make("p", { class: "soft" }, t.new_look_why), make("div", { class: "buttons" }, button(t.new_look_ok, () => { change({}); told.remove(); }), goto(["settings", t.at.settings])));
    // Not "nothing to do" while there is something above.
    const jobs = !todo.length && (bad.length || !r) ? null : card("", t.todo, todo.length ? make("ul", {}, ...todo.map(([title, why, to]) => make("li", { class: "matter" }, make("p", {}, make("b", {}, title)), make("p", { class: "soft" }, why), goto(to)))) : make("p", { class: "soft" }, t.todo_none));
    redraw(cards, apps.size ? [
      told, todo.length ? jobs : null,
      card("tall", t.at.services, make("table", {}, make("tbody", {}, ...[...apps].map(([name, url]) => {
        const line = row(name), label = line.querySelector("b");
        if (states.get(name) !== "off") label.replaceWith(make("a", { class: "name", href: url, "aria-label": `${t.app_open} ${capital(name)}` }, label.textContent));
        return line;
      }))), make("div", { class: "buttons" }, goto(["services", t.see_all]))),
      todo.length ? null : jobs,
      card("half", t.last_backup, make("p", { class: "big" }, b?.last ? moment(b.last.at) : t.none_yet), make("div", { class: "buttons" }, goto(["backups", t.go_backups]))),
      card("half", t.away, make("p", { class: "big" }, gone ? t.not_known : !o ? t.off : o.stage === "ready" ? t.on : o.stage === "asking" ? t.working : t.away_half), make("p", { class: "soft" }, gone ? "" : o?.stage === "ready" && !o.who?.damaged ? t.people_in(inside) : !o ? t.only_home : o.stage === "asking" ? "" : ["signin", "approve"].includes(o.stage) ? t.away_todo : t.heads.outside()), make("div", { class: "buttons" }, goto(["devices", t.manage]))),
    ] : []);
    const count = (...kinds) => bad.filter((m) => kinds.includes(m.kind)).length;
    bar.mark(gone ? "unknown" : s.busy ? "waiting" : bad.length ? "wrong" : r ? "right" : "unknown", gone ? t.offline : turning ? t.turned[turned.order.do][0](called(turned.order.app)) : s.busy ? t.working : bad.length ? t.some_bad(bad.length) : r ? t.fine : t.not_known,
      {
        home: bad.length, services: bad.filter((m) => apps.has(m.about)).length, settings: codes < 3 ? 1 : 0,
        backups: count("save", "kept", "copies", "backup") + (b && (!b.key || b.every === "never") ? 1 : 0),
        devices: waits.length + count("outside") + (o && ["signin", "approve"].includes(o.stage) ? 1 : 0),
      });
  }

  async function refresh() {
    clearTimeout(clock);
    let s;
    try {
      s = await call("/api/state");
      if (s.old && !tired) {
        // Once: if it cannot even begin, a person has to ask again.
        tired = true;
        await call("/api/do", { do: "look" }).then(() => { tired = false; unasked = !!last && Date.now() - heard < 180000; }, (e) => { if (e.message === "enter") throw e; });
        s = await call("/api/state");
      }
    } catch (e) {
      if (!box.isConnected && drawn) return;
      if (e.message === "enter") return start();
      s = null;
    }
    if (!box.isConnected && drawn) return;
    if (s && !s.old) tired = false;
    // What was said long ago is not kept on the page while it is looked at again.
    if (s && !s.looking && !s.old) heard = Date.now();
    if (!s?.looking) unasked = false;
    if (unasked && last && !gone) { clearTimeout(clock); clock = setTimeout(refresh, 1000); drawn = ""; return bar.mark("waiting", t.working); }
    if (s?.busy && s.work?.state === "running") seen = true;
    // One answer that does not come, as when the network of the apps changes, is asked for again at once.
    missed = s ? 0 : missed + 1;
    if (missed === 1 && last && !gone) { clearTimeout(clock); clock = setTimeout(refresh, 1000); return; }
    const now = JSON.stringify(s);
    gone = !s;
    if (now !== drawn) {
      drawn = now;
      if (s ?? last) {
        draw(s ?? last);
        if (over) return;
        // Turned off or on, here or elsewhere: what is seen of the photos may not be true any more.
        if (was !== (was = `${of("immich")} ${of("opencloud")}`)) look_photos();
      } else {
        redraw(box, [make("h1", { class: "warn", role: "alert" }, t.e_net), make("div", { class: "buttons" }, button(t.look, refresh))]);
        redraw(rest, []);
        drawing.tell({ hurt: 0, known: false });
        bar.mark("unknown", t.offline, {});
      }
    }
    // Also when nothing changed: what the address opens may have been waiting for this.
    if (s && box.isConnected) open();
    const soon = !s || s.busy || s.backup?.photos?.running || s.backup?.photos?.soon || (s.outside && (s.outside.stage !== "ready" || !s.outside.who || adding));
    // A page left open does not go on saying what was true yesterday.
    clearTimeout(clock);
    if (soon || !document.hidden) clock = setTimeout(refresh, !soon ? 60000 : s?.busy || s?.outside?.stage === "asking" ? 1000 : 5000);
  }

  const here = () => { const { at, sub } = route(); return `${at}/${sub}`; };
  // What an address opens inside its section, when there is what it needs.
  const forms = {
    "backups/key": [copies, () => last.backup && (last.backup.key || sure_key), (still) => newKey(last.backup, still)],
    "backups/where": [copies, () => last.backup?.key, (still) => choose(last.backup, still)],
    "add/back": [news, () => !apps.size, back],
  };
  function fail(where, e, action) {
    if (e.message === "enter") return start();
    if (where === copies) choosing = true; else bringing = true;
    const again = async () => { if (e.message === "again") await enter(); await action(); };
    where.replaceChildren(make("h1", {}, where === copies ? t.copies : t.had), make("p", { class: "bad", role: "alert" }, e.message === "again" ? t.again : t[`e_${e.message}`] ?? t.e_failed),
      make("div", { class: "buttons" }, button(e.message === "again" ? t.enter : t.look, again, "main"), button(t.cancel, () => { location.hash = where === copies ? "backups" : "add"; })));
    head(where);
  }
  // Called when the address changes and after each answer: what cannot be opened yet waits.
  let opened = "", been = null;
  function open() {
    if (!last) return;
    const now = here();
    if (now !== been) {
      const first = been == null;
      if (now !== "backups/key") sure_key = false;
      been = now;
      opened = "";
      choosing = bringing = thinking = false;
      adding = now === "devices/add";
      reading = now === "devices/visits";
      // Who opens that link puts the server in their account: it does not stay in the page.
      if (!now.startsWith("devices/")) shown = null;
      if (now === "files/recover" && !lost.hidden) lost.querySelector("details").open = true;
      if (!first || now === "devices/what") draw(last);
      if (!first) refresh();
    }
    const [where, can, action] = forms[now] ?? [];
    if (!action || opened === now || last.busy || gone || !can()) return;
    opened = now;
    const still = () => here() === now && opened === now && where.isConnected;
    const go = () => action(still);
    // A key that was asked for is asked for again if the passkey is needed first.
    const asked_key = sure_key;
    go().catch((e) => { if (still()) fail(where, e, () => { sure_key = asked_key; return go(); }); });
  }
  if (!modern()) strip.prepend(drawing.canvas);
  // How an app is, for the parts of the page that show what it has.
  const of = (name) => (last?.busy && last.work?.order.app === name && last.work.order.do === "start" ? "waiting" : new Map((last && seenNow(last)?.apps) ?? []).get(name));
  let was;
  return { of, turn_on: (name) => want({ do: "start", app: name })(), box: strip, rest, cards, news, newer, hands, turns, copies, lost, unlost, tunnel, notices: warned, refresh, open };
}

// Notices on this device when the data is not safe.
function notices(list) {
  const box = make("section", {}), able = "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
  const apple = /iPhone|iPad/.test(navigator.userAgent) || navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1;
  let tried = false;
  const again = async () => draw((await call("/api/state")).notices);
  const worker = () => navigator.serviceWorker.register("/sw.js").then(() => navigator.serviceWorker.ready);
  const named = async (to) => [...new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(to.endpoint)))].slice(0, 8).map((b) => b.toString(16).padStart(2, "0")).join("");
  const on = async () => {
    // Asked with the touch itself, or an iPhone refuses.
    if (await Notification.requestPermission() !== "granted") throw new Refused("no_permission");
    const { key } = await call("/api/notices/key", {});
    const { pushManager } = await worker();
    // Of an earlier server, or one that its service does not know any more.
    await (await pushManager.getSubscription())?.unsubscribe();
    let to;
    try { to = await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(key) }); } catch (e) { console.error(e); throw new Refused("notices"); }
    const { endpoint, keys } = to.toJSON();
    await call("/api/notices/on", { name: guessName(), lang, to: { endpoint, keys } });
    tried = true;
    await again();
  };
  async function draw(all) {
    const to = able ? await navigator.serviceWorker.getRegistration().then((r) => r?.pushManager.getSubscription()).catch(() => null) : null;
    const me = to && Notification.permission === "granted" ? await named(to) : "", here = all.some((d) => d.id === me);
    box.replaceChildren(make("h2", {}, t.notices), make("p", {}, t.notices_why),
      all.length ? make("ul", {}, ...all.map((d) => make("li", { class: "row" },
        make("span", {}, d.name, make("br"), make("span", { class: "soft" }, d.id === me ? t.notices_here : `${t.added} ${day(d.added)}`)),
        button(t.remove, async () => {
          await call("/api/notices/off", { id: d.id });
          if (d.id === me) await to.unsubscribe();
          await again();
        })))) : "",
      here ? (tried ? make("p", { class: "soft" }, t.notices_try) : "")
        : able ? make("div", {}, button(t.notices_on, on))
          : apple ? make("div", {}, make("p", {}, t.notices_apple), make("ol", {}, ...t.notices_apple_steps.map((x) => make("li", {}, x))))
            : make("p", { class: "soft" }, t.notices_unable));
  }
  draw(list).catch(console.error);
  return box;
}

// Where each app is offered by who makes it.
const stores = {
  immich: [["iPhone", "https://apps.apple.com/app/id1613945652"], ["Android", "https://play.google.com/store/apps/details?id=app.alextran.immich"]],
  opencloud: [["iPhone", "https://apps.apple.com/app/id6743121005"], ["Android", "https://play.google.com/store/apps/details?id=eu.opencloud.android"]],
  computer: [["Windows", "https://apps.microsoft.com/detail/9pbx43hcmldq"], ["Mac, Linux", "https://opencloud.eu/en/product/download-apps"]],
};

function connect(apps) {
  const immich = apps.find((a) => a.name === "immich"), files = apps.find((a) => a.name === "opencloud");
  const guide = (title, steps, app, note, kind, from) => make("details", { class: "in", "data-guide": from === "computer" ? "computer" : from ? "phone" : "family" }, make("summary", {}, title),
    make("ol", {}, ...steps.map((x) => make("li", {}, x))),
    make("div", { class: "buttons" }, ...(stores[from] ?? []).map(([name, url]) => make("a", { class: "button", href: url, target: "_blank", rel: "noreferrer" }, name)),
      from ? button(t.copy_url, async (b) => { await navigator.clipboard.writeText(app.url); b.textContent = t.copied_url; }) : null),
    note ? make("p", { class: kind }, note) : null);
  if (!immich && !files) return null;
  return make("details", {}, make("summary", {}, t.connect), make("p", {}, t.connect_where), make("p", {}, t.connect_mine),
    immich ? guide(t.phone, t.phone_steps(immich.url, "admin@odiseus.local"), immich, t.phone_warn, "bad", "immich") : null,
    files ? guide(t.files_phone, t.files_phone_steps(files.url), files, t.files_phone_note, "soft", "opencloud") : null,
    files ? guide(t.files_computer, t.files_computer_steps(files.url), files, t.files_computer_note, "soft", "computer") : null,
    files ? guide(t.files_family, t.files_family_steps(files.url), files) : null);
}

function home(s) {
  const apps = new Map(s.apps.map((a) => [a.name, a.url])), bar = menu(apps, named_as()), how = status(apps, bar, s.codes);
  const device = (d) => make("li", { class: "row" },
    make("span", {}, d.name, make("br"), make("span", { class: "soft" }, `${t.added} ${day(d.added)}, ${t.used} ${day(d.used)}`)),
    button(t.remove, async () => {
      if (!confirm(t.remove_sure)) return;
      await call("/api/device/remove", { id: d.id });
      await start();
    }));
  // Gone from the page as soon as it is not needed.
  const shown_secret = (label, lines) => {
    const box = make("div", { class: "secret" });
    let hiding, turn = 0;
    const hide = () => { turn++; clearTimeout(hiding); box.replaceChildren(); };
    const show = button(label, async () => {
      const mine = ++turn, all = await call("/api/password", {});
      // Whoever asked for it has left, or has hidden the page.
      if (mine !== turn || document.hidden) return;
      const copy = button(t.pass_copy, async () => { await navigator.clipboard.writeText(all.password); copy.textContent = t.copied; });
      box.replaceChildren(...lines(all).filter(Boolean).map(([what, value]) => make("p", {}, `${what}: `, make("code", {}, value))),
        make("p", {}, `${t.pass}: `, make("code", {}, all.password)), make("div", { class: "buttons" }, copy, button(t.hide, hide)));
      clearTimeout(hiding);
      hiding = setTimeout(hide, 60000);
    });
    return { box, hide, show };
  };
  const secret = shown_secret(t.password, ({ user, mail }) => [[t.user, user], mail && [`${t.user} (${t.roles.immich})`, mail]]);
  const secret_files = shown_secret(t.files_password, ({ user, mail }) => [apps.has("immich") && [`${t.user} (${t.roles.immich})`, mail ?? user], apps.has("opencloud") && [`${t.user} (${t.roles.opencloud})`, user]]);
  const hide = () => { secret.hide(); secret_files.hide(); };
  leave = hide;
  const title = (at) => make("h1", {}, t.at[at]), kept = s.apps.filter((a) => ["immich", "opencloud"].includes(a.name)), guides = connect(s.apps);
  const none = (at, text) => [title(at), make("p", {}, text), make("div", { class: "buttons" }, goto(["add", t.at.add]))];
  // Where the changes of the look are seen, and the choices. All at once, they are made again.
  const show_look = make("div", { class: "try" }), looks = make("div", { class: "looks" });
  const relook = () => {
    const style = document.querySelector('.styles [aria-pressed="true"] .sample')?.classList[1], on = document.activeElement?.textContent, open = [...looks.querySelectorAll("details[open] > summary")].map((e) => e.textContent);
    if (style && style !== look.style) home(s);
    else {
      looks.replaceChildren(...lookPage(relook));
      for (const e of looks.querySelectorAll("summary")) e.parentElement.open = open.includes(e.textContent);
    }
    [...document.querySelectorAll(".looks button")].find((b) => b.textContent === on)?.focus({ preventScroll: true });
  };
  looks.append(...lookPage(relook));
  // Why the photos or the files are not seen, and what to do.
  let looked = 0;
  const not_seen = (what, app, name, words) => (e, again) => {
    const state = e.message === what ? how.of(app) : "", say = (title, why, ...rest) => make("div", {}, make("h2", {}, title), why ? make("p", {}, why) : null, ...rest);
    // It may have been turned off elsewhere since the last look: another one tells.
    if (e.message === what && !["off", "waiting"].includes(state) && Date.now() - looked > 60000) {
      looked = Date.now();
      call("/api/do", { do: "look" }).then(how.refresh).catch(() => {});
    }
    if (state === "waiting") return say(t.turned.start[0](name), "", make("progress"));
    if (state === "off") return say(...words.off, make("div", { class: "buttons" }, button(t.app_on, async () => { await how.turn_on(app); await again(); }, "main")));
    const [title, why] = e.message === what ? words.wait : [t[`e_${e.message}`] ?? t.e_failed, ""];
    return say(title, why, again ? make("div", { class: "buttons" }, button(t.look, again)) : null);
  };
  const no_photos = not_seen("photos", "immich", t.at.photos, { off: [t.gallery_off, t.gallery_off_why], wait: [t.gallery_wait, t.gallery_wait_why] });
  const seen_files = apps.has("opencloud") ? folders({ ask: call, trouble: not_seen("files", "opencloud", t.at.files, { off: [t.files_off, t.files_off_why], wait: [t.files_wait, t.files_wait_why] }), enter: start }) : null;
  const seen_photos = apps.has("immich") ? gallery({ ask: call, trouble: no_photos, enter: start }) : null;
  const send = seen_photos && sending({ ask: call, enter: start, changed: () => seen_photos.again(), here: () => route().at === "photos" && route().sub === "" });
  // One place to get back a photo: the trash, and below it what is only in the backups.
  const bin_days = make("p", { class: "soft" }), lost_files = make("div", {}, how.lost), lost_photos = make("div", {}, make("p", { class: "else" }, t.bin_else));
  const binned = seen_photos && gallery({ ask: call, trouble: no_photos, enter: start, bin: true, days: (n) => { bin_days.textContent = n ? t.bin_why(n) : ""; } });
  const bin_page = binned && make("div", { hidden: true }, make("p", {}, make("a", { href: "#photos" }, `‹ ${t.at.photos}`)), make("h1", {}, t.bin_title), bin_days, binned.box, lost_photos);
  const grid_page = seen_photos && make("div", {}, make("p", { class: "up" }, make("a", { href: "#mine" }, `‹ ${t.at.mine}`)), title("photos"), make("p", { class: "soft" }, t.photos_yours, " ", make("a", { href: "#photos/bin" }, t.photos_more)), send, seen_photos.box);
  // The place of what one keeps: each thing opens from here.
  const thing = (name, why, to) => make("li", { class: "row" }, make("span", {}, make("b", {}, name), make("br"), make("span", { class: "soft" }, why)), make("a", { class: "button", href: `#${to}`, "aria-label": `${t.app_open} ${name}` }, t.app_open));
  const up = () => make("p", { class: "up" }, make("a", { href: "#mine" }, `‹ ${t.at.mine}`));
  const mine = [make("h1", {}, t.mine_title), make("p", { class: "first" }, t.mine_why),
    make("ul", { class: "things" }, seen_photos ? thing(t.at.photos, t.mine_photos, "photos") : null, seen_files ? thing(t.at.files, t.mine_files, "files") : null),
    make("div", { class: "buttons" }, goto(["files/phone", t.mine_phone]), seen_files ? goto(["files/computer", t.mine_computer]) : null, goto([binned ? "photos/bin" : "files/recover", t.mine_back])),
    seen_files ? make("p", { class: "soft" }, t.mine_family, " ", make("a", { href: "#files/family" }, t.mine_account)) : null];
  const sections = {
    mine: kept.length ? mine : [make("h1", {}, t.mine_title), make("p", { class: "first" }, t.files_none), make("div", { class: "buttons" }, goto(["add", t.at.add]))],
    photos: seen_photos ? [grid_page, bin_page] : none("photos", t.photos_none_here),
    home: [how.box, how.rest, how.cards],
    services: s.apps.length ? [title("services"), make("div", { class: "buttons" }, secret.show), secret.box,
      make("section", {}, make("table", { class: "services" }, make("thead", {}, make("tr", {}, make("th", {}, t.service), make("th", {}, t.state), make("th", {}))), how.turns)), how.newer, how.hands] : none("services", t.first_add),
    add: [how.news],
    files: kept.length ? [up(), title("files"), ...(seen_files ? [make("p", { class: "soft" }, t.files_yours), seen_files.box, make("h2", { class: "else" }, t.files_else)] : []), make("div", { class: "buttons" }, ...kept.map((a) => make("a", { class: "button", href: a.url }, t.open_mine[a.name]))), make("p", {}, t.files_ask), make("div", { class: "buttons" }, secret_files.show), secret_files.box, guides, lost_files, how.unlost] : none("files", t.files_none),
    devices: [how.tunnel],
    backups: [how.copies],
    settings: [title("settings"),
      make("section", {}, make("h2", {}, t.looks), make("p", { class: "soft" }, t.looks_why), styles((style) => { home(s); document.querySelector(`.sample.${style}`)?.parentElement.focus(); }), show_look, looks),
      s.apps.length ? how.notices : null,
      make("section", {}, make("h2", {}, t.settings_devices), make("ul", {}, ...s.devices.map(device)),
        make("div", { class: "buttons" },
          button(t.add_other, async () => otherPage(await call("/api/device/link", {}))),
          button(t.add_here, async () => { await addDevice(guessName()); await start(); }))),
      make("section", {}, make("h2", {}, t.codes_name), make("p", { class: s.codes < 3 ? "bad" : "" }, `${t.codes_left} ${s.codes}`),
        make("div", { class: "buttons" }, button(t.new_codes, async () => {
          if (confirm(t.new_codes_sure)) codesPage((await call("/api/codes", {})).codes);
        }))),
      make("section", {}, make("h2", {}, `Odiseus ${s.version}`), make("div", { class: "buttons" },
        button(t.leave, async () => { await call("/api/leave", { all: false }); await start(); }),
        button(t.leave_all, async () => { await call("/api/leave", { all: true }); await start(); })))],
  };
  const boxes = Object.entries(sections).map(([name, parts]) => [name, make("div", { class: `at ${name}${name === "mine" ? " scene" : ""}`, hidden: true }, ...parts)]);
  show(...boxes.map(([, box]) => box));
  document.body.className = "in";
  touched = (place, id) => {
    if (place === "mine") return void (location.hash = binned ? "photos/bin" : "files/recover");
    if (place === "files") return void (location.hash = "files/recover");
    const here = boxes.find(([name]) => name === place)?.[1], cinema = ["qbittorrent", "sonarr", "radarr", "prowlarr", "bazarr", "seerr", "jellyfin"].filter((a) => apps.has(a));
    const rows = (id === "cinema" ? cinema.reverse() : [id]).map((x) => here?.querySelector(`[data-id="${CSS.escape(x)}"]`)).filter(Boolean);
    const row = rows.find((x) => x.querySelector(".state.wrong")) ?? rows[0];
    if (!row) return;
    row.scrollIntoView({ block: "center" });
    (row.querySelector("a, button") ?? row.nextElementSibling?.nextElementSibling?.querySelector("button"))?.focus({ preventScroll: true });
  };
  let before = "";
  move = () => {
    const { at, sub } = route(), bin = at === "photos" && sub.startsWith("bin") && !!binned;
    // Opening one photo is not going to another place.
    const now = `${at}/${sub.replace(/-?one$/, "")}`, moved = before && before !== now;
    before = now;
    shut();
    if (moved) hide();
    for (const [name, box] of boxes) box.hidden = name !== at;
    bar.here(at);
    // The photos are seen with nothing behind.
    if (at === "photos" || (at === "files" && seen_files)) { if (modern()) drawing.canvas.remove?.(); }
    else if (at === "settings") show_look.append(drawing.canvas);
    else if (!modern()) how.box.prepend(drawing.canvas);
    else {
      // Under the heading where it has a place of its own, and before the page where it has not.
      if (at === "home") how.box.after(drawing.canvas);
      else if (["services", "files", "mine"].includes(at) && boxes.find(([name]) => name === at)[1].firstElementChild) boxes.find(([name]) => name === at)[1].firstElementChild.after(drawing.canvas);
      else main.prepend(drawing.canvas);
    }
    if (at !== "photos" && !(at === "files" && seen_files)) drawing.at(at);
    if (binned) { grid_page.hidden = bin; bin_page.hidden = !bin; }
    (bin ? lost_photos : lost_files).append(how.lost);
    document.title = at === "home" ? named_as() : `${bin ? t.bin_title : t.at[at]} · Odiseus`;
    how.open();
    seen_photos?.at(at === "photos" && !bin, at === "photos" && sub === "one");
    seen_files?.at(at === "files");
    binned?.at(bin, bin && sub === "bin-one");
    const here = bin ? bin_page : boxes.find(([name]) => name === at)[1];
    for (const d of guides?.querySelectorAll("[data-guide]") ?? []) if (d.dataset.guide === sub) guides.open = d.open = true;
    // The address says it opens, and a touch shows it: the password is not asked for by itself.
    if (moved) {
      scrollTo(0, 0);
      let to = sub === "password" ? secret.show : here.querySelector(sub === "recover" ? "summary:has(h2)" : ["phone", "computer", "family"].includes(sub) ? `[data-guide="${sub}"] summary` : "h1") ?? here.querySelector("h1");
      if (to && !to.offsetWidth) to = here.querySelector("h1");
      if (to?.tagName === "H1") to.tabIndex = -1;
      to?.focus({ preventScroll: to.tagName === "H1" });
    }
  };
  move();
  look_again = how.refresh;
  look_photos = () => { seen_files?.again(); seen_photos?.again(); binned?.again(); };
  how.refresh();
}

// What to do when the address changes, and when the page is left.
let move = () => {}, leave = () => {}, look_again = () => {}, look_photos = () => {};
addEventListener("visibilitychange", () => (document.hidden ? leave() : look_again()));

async function start() {
  move = leave = look_again = look_photos = () => {};
  const link = new URLSearchParams(location.hash.slice(1)).get("link");
  if (link) {
    // Out of the address bar and of the history.
    history.replaceState(null, "", "/");
    return addPage(link);
  }
  try {
    const s = await call("/api/look");
    if (s.entered) home(s);
    else if (s.ready) enterPage();
    else show(make("section", {}, make("h1", {}, t.not_ready), make("p", {}, t.not_ready_why), command()));
  } catch (e) {
    show(make("section", {}, make("p", { class: "bad", role: "alert" }, t[`e_${e.message}`] ?? t.e_failed)));
  }
}
addEventListener("hashchange", () => (location.hash.startsWith("#link=") ? start() : move()));
start();
