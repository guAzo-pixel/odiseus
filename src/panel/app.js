// The panel. All text goes in as text, never as HTML.
import { lang, t } from "/words.js";
import { away, left } from "/away.js";
import { files as folders, trash } from "/files.js";
import { photos as gallery } from "/photos.js";
import { sending } from "/send.js";
import { languages, pending, screens } from "/language.js";
import { others, screen as theirs_screen } from "/others.js";
import { removing } from "/removing.js";
import { video, screen as video_screen } from "/video.js";
import { library, libraries } from "/library.js";
import { broken, downloads, screens as down_screens, state as ship_state } from "/downloads.js";
import { ago, films, firsts, packages, purpose, scenes, when, who } from "/scenes.js";
import { acts, brand, menu, places, route, shut, tool } from "/shell.js";
import { grounds, hulls, sea, tones } from "/sea.js";
import { allowed, change, chosen, code as lookCode, decode, follow, less, longest, look, parts as homeParts, read as readLook, sets, suits } from "/look.js";

document.documentElement.lang = lang;
const main = document.getElementById("main");
document.querySelector("header").replaceChildren(brand());

places.services.push("tele");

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
  drawing.tell({ rise: null });
  main.replaceChildren(...parts);
  if (modern()) document.body.prepend(drawing.canvas);
  else drawing.canvas.remove?.();
  drawing.at("door");
};
// The page of a number has the ship on the water instead of the door: `rise` says how much of it is out.
const afloat = (rise) => { drawing.tell({ rise }); drawing.at("home"); };
// `data-own`: a part that opens itself, by what the page remembers of it.
// Draws a part again without taking the focus away from the button that somebody is on.
function redraw(box, parts) {
  const on = box.contains(document.activeElement) ? document.activeElement : null, like = on && `${on.tagName} ${on.textContent}`;
  const at = on ? [...box.querySelectorAll(on.tagName)].filter((e) => `${e.tagName} ${e.textContent}` === like).indexOf(on) : 0;
  const opened = [...box.querySelectorAll("details[open] > summary")].map((e) => e.textContent);
  // What was there already does not come in again.
  if (Date.now() - box.came > 250) box.classList.remove("enters");
  box.replaceChildren(...parts.filter((p) => p != null));
  for (const e of box.querySelectorAll("details > summary")) if (opened.includes(e.textContent) && !e.parentElement.hasAttribute("data-own")) e.parentElement.open = true;
  if (!on) return;
  // On a heading, the one that is there now, also when it says something else.
  if (/^H\d$/.test(on.tagName)) return head(box);
  [...box.querySelectorAll(on.tagName)].filter((e) => `${e.tagName} ${e.textContent}` === like)[at]?.focus({ preventScroll: true });
}
// What has just been done, said once over the page.
const told = make("p", { class: "just", role: "status" });
let quiet_again;
function say(text) {
  told.textContent = text;
  document.body.append(told);
  told.classList.add("on");
  clearTimeout(quiet_again);
  quiet_again = setTimeout(() => told.classList.remove("on"), 6000);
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
// What a copy had in the files of whoever manages this can go back there by itself. A folder is given in a zip.
function to_files(h) {
  if (!h.path?.startsWith("files/users/") || h.path.split("/").at(-1) !== h.name) return null;
  const b = button(t.back_home, async () => {
    let said;
    try { said = make("p", { role: "status" }, t.files_back((await call("/api/files/bring", { id: h.id })).name)); } catch (e) {
      if (e.message === "enter") throw e;
      said = make("p", { class: "bad", role: "alert" }, t.files_e[e.message] ?? t[`e_${e.message}`] ?? t.e_failed);
    }
    b.replaceWith(said);
  });
  return b;
}
function button(label, action, kind = "") {
  const b = make("button", { type: "button", class: kind }, label);
  b.addEventListener("click", () => run(b, action));
  return b;
}
// To the heading of what has just been drawn, so that a keyboard or a screen reader goes on from there.
function head(box) {
  const h = [...box.querySelectorAll("h1, h2.name")].find((x) => x.offsetWidth);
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
    says.scrollIntoView({ block: "nearest" });
    if (why === "again") says.after(button(t.enter, async () => { await enter(); await start(); }));
  } finally {
    b.removeAttribute("aria-disabled");
  }
}

const guessName = () => (/Android|iPhone|iPad|Mobile/.test(navigator.userAgent) ? t.my_phone : t.my_computer);
const day = (s) => new Date(s * 1000).toLocaleDateString(lang, { dateStyle: "medium" });
const command = () => make("p", {}, make("code", {}, "sudo odiseus panel link"));

const phone = () => /Android|iPhone|iPad|Mobile/.test(navigator.userAgent);

// Chrome and Edge say when the panel can have an icon of its own on this computer.
let installOffer;
addEventListener("beforeinstallprompt", (event) => { event.preventDefault(); installOffer = event; });
addEventListener("appinstalled", () => { installOffer = null; });

// With a link, or with a number written on a computer: then the name comes already written.
function addPage(link, computer = false) {
  const name = make("input", { value: guessName(), maxlength: 40, autocomplete: "off" });
  const label = make("label", {}, t.name, name);
  const pin = () => make("details", {}, make("summary", {}, t.no_unlock), ...t.pin_how.map((how) => make("p", { class: "soft" }, how)));
  show(make("section", {},
    make("h1", {}, computer ? t.only_you : t.add_first), make("p", { class: "first" }, computer ? t.only_you_why : t.add_first_why),
    computer ? make("details", {}, make("summary", {}, t.name_change), label) : label,
    button(computer ? t.save_entry : t.add, async () => {
      const { codes } = await addDevice(name.value, link);
      // Codes are given only with the first device of all.
      return codes ? codesPage(codes, afterFirst) : start();
    }, "main"),
    phone() ? null : pin()));
  if (computer) afloat(1);
}

const spaced = (number) => `${number.slice(0, 3)} ${number.slice(3)}`.trim();

// The first way in from a computer, and the next ones (start-on-a-computer, R7).
function numberPage(ready) {
  const field = make("input", { class: "number", inputmode: "numeric", autocomplete: "off", maxlength: 7, placeholder: "··· ···", "aria-label": t.number_name });
  const go = button(t.enter, async () => {
    const { link } = await call("/api/enter/number", { number: field.value.replace(/\D/g, "") });
    addPage(link, true);
  }, "main");
  const written = () => {
    const digits = field.value.replace(/\D/g, "").slice(0, 6);
    field.value = spaced(digits);
    afloat(digits.length / 6);
    if (digits.length < 6) go.setAttribute("aria-disabled", "true");
    else go.removeAttribute("aria-disabled");
  };
  field.addEventListener("input", written);
  field.addEventListener("keydown", (e) => { if (e.key === "Enter" && field.value.length === 7) go.click(); });
  show(make("section", {}, make("h1", {}, t.number_title), make("p", { class: "first" }, ready ? t.number_why : t.number_first),
    make("label", {}, t.number_name, field), make("div", { class: "buttons" }, go, ready ? button(t.back, enterPage) : null),
    ready ? null : make("details", {}, make("summary", {}, t.no_screen), make("p", { class: "soft" }, t.no_screen_why), command())));
  written();
  field.focus();
}

// The number for another computer, from a device that is in (start-on-a-computer, R12).
async function numberShare() {
  const { number, address } = await call("/api/device/number", {});
  show(make("section", {}, make("h1", {}, t.other_title), make("p", { class: "first" }, t.share_open),
    make("p", { class: "link" }, make("b", {}, address)), make("p", { class: "first" }, t.share_write),
    make("p", { class: "big-number" }, spaced(number)), make("p", {}, t.share_warn),
    make("div", { class: "buttons" }, button(t.back, start), button(t.share_phone, async () => otherPage(await sure(() => call("/api/device/link", {})))))));
}

// After the first way in (start-on-a-computer, R14 and R15): on a computer, its icon and then the phone;
// on a phone, once, that a computer is better.
function afterFirst() {
  if (phone()) return computerAdvice();
  return installOffer ? iconPage() : phonePage();
}

function iconPage() {
  show(make("section", {}, make("h1", {}, t.icon_title), make("p", { class: "first" }, t.icon_why[0], make("b", {}, t.icon_why[1]), t.icon_why[2]),
    make("div", { class: "buttons" }, button(t.icon_put, async () => {
      // It can be asked only once. Whatever is answered, the next thing is the phone.
      const offer = installOffer;
      installOffer = null;
      await offer.prompt();
      await phonePage();
    }, "main"), button(t.icon_later, phonePage))));
  head(main);
}

async function phonePage() {
  let code;
  // Without its drawing there is nothing to wait for: it is also in Settings.
  try { code = await sure(() => call("/api/device/link", {})); } catch { return start(); }
  show(make("section", {}, make("h1", {}, t.pocket_title), make("p", { class: "first" }, t.pocket_why), picture(code, t.pocket_drawing),
    make("p", { class: "soft small link" }, code.link), make("p", { class: "soft" }, t.share_warn),
    make("div", { class: "buttons" }, button(t.pocket_done, start, "main"), button(t.pocket_later, start))));
  head(main);
}

function computerAdvice() {
  show(make("section", {}, make("h1", {}, t.computer_better),
    make("p", { class: "first" }, t.computer_better_why[0], make("b", {}, t.computer_better_why[1])),
    make("div", { class: "buttons" }, button(t.computer_continue, computerNumber, "main"), button(t.stay_here, start))));
  head(main);
}

async function computerNumber() {
  const { number, address } = await sure(() => call("/api/device/number", {}));
  show(make("section", {}, make("h1", {}, t.computer_number), make("p", { class: "first" }, t.computer_open),
    make("p", { class: "link computer-address" }, make("b", {}, address)), make("p", { class: "first" }, t.share_write),
    make("p", { class: "big-number" }, spaced(number)),
    make("p", {}, t.computer_number_why[0], make("b", {}, t.computer_number_why[1])),
    make("div", { class: "buttons" }, button(t.computer_new_number, computerNumber), button(t.back, computerAdvice))));
  head(main);
}

function codesPage(codes, done = start) {
  const copy = button(t.copy, async () => {
    await navigator.clipboard.writeText(codes.join("\n"));
    copy.textContent = t.copied;
  });
  show(make("section", {},
    make("h1", {}, t.codes_title), make("p", { class: "first" }, t.codes_why),
    make("ul", { class: "codes" }, ...codes.map((c) => make("li", {}, c))),
    make("div", { class: "buttons" }, button(t.saved, () => (chosen() ? done() : stylePage(done)), "main"), copy)));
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
function stylePage(done = start) {
  const again = (style) => { stylePage(done); document.querySelector(`.sample.${style}`)?.parentElement.focus(); };
  show(make("section", {}, make("h1", {}, t.style_pick), make("p", { class: "first" }, t.style_later), styles(again),
    make("div", { class: "buttons" }, button(t.style_go, () => { change({}); return done(); }, "main"))));
}

function picture({ width, dark }, label = "QR") {
  // Black on white with a margin in any theme, or cameras do not read it.
  const size = 6, edge = 4, side = (width + 2 * edge) * size;
  const canvas = make("canvas", { width: side, height: side, class: "qr", role: "img", "aria-label": label });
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
  show(make("section", {}, make("h1", {}, t.other_title), make("p", { class: "first" }, t.other_why), picture(code),
    make("p", { class: "soft small link" }, code.link), make("div", { class: "buttons" }, button(t.back, start))));
}

function enterPage() {
  show(make("section", {},
    make("h1", {}, t.hello), make("p", { class: "first" }, t.enter_why),
    make("div", { class: "buttons" }, button(t.enter, async () => { await enter(); await start(); }, "main"), button(t.have_number, () => numberPage(true)), button(t.lost, lostPage))));
}

function lostPage() {
  const code = make("input", { autocomplete: "off", autocapitalize: "characters", spellcheck: "false" });
  const go = button(t.use_code, async () => { await call("/api/enter/code", { code: code.value }); await start(); }, "main");
  code.addEventListener("keydown", (e) => { if (e.key === "Enter") go.click(); });
  show(make("section", {}, make("h1", {}, t.lost_page), make("p", { class: "first" }, t.code_why), make("label", {}, t.code, code),
    make("div", { class: "buttons" }, go, button(t.back, enterPage)), make("details", {}, make("summary", {}, t.no_codes), make("p", { class: "soft" }, t.lost_all), command())));
}

const capital = (s) => t.parts[s] ?? ({ qbittorrent: "qBittorrent", opencloud: "OpenCloud" }[s] ?? (s.charAt(0).toUpperCase() + s.slice(1)));
// What it is for: nobody has to know the name of an app. Classic is for who knows it.
const role = (s) => (modern() ? purpose(s) : capital(s));
const nameOf = (about) => (about === "host" ? t.server : about === "caddy" ? t.caddy : t.roles[about] ? role(about) : capital(about));

// How the server is, and what each place says of it. It draws itself again while something is being done.
function status(apps, bar, codes, secret, entry) {
  const view = () => ({ top: make("div", { class: "top" }), foot: make("div", { class: "foot" }), quiet: false });
  const views = { home: view(), services: view(), add: view(), devices: view(), backups: view(), mine: view() };
  const warned = make("div");
  let last = null;
  let drawn = "", clock, seen = false, tired = false, over = false, making = false;
  // What a person has opened in a place, until they leave it: a service, its question, a boat with what is marked, a night, a plan.
  let picked = null, asks_off = null, boat = null, picks = new Set(), night = 0, night_at, asked = null, next = {};
  // While a person writes there, or saves a key, what arrives does not draw it again.
  let held = "";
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
    seen = !["look", "plan", "removeplan", "datalist"].includes(order.do); tired = false;
    asks_off = null;
    await refresh();
  };
  const again = () => { if (last) draw(last); };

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

  // What is asked for in a place, instead of what it says.
  const ask_in = (at, title, why, ...rest) => {
    held = at;
    views[at].quiet = true;
    const told = [why && make("p", { class: "first" }, why), ...rest].filter(Boolean);
    views[at].top.replaceChildren(make("h1", {}, title), ...(modern() ? told : [make("section", { class: "leaf" }, ...told)]));
    tell_drawing();
    head(views[at].top);
  };
  const free = async () => { held = ""; drawn = ""; await refresh(); if (here().startsWith("backups/")) location.hash = "backups"; };
  // A key is made when somebody asks for it with a button, never because of an address.
  let sure_key = false;
  const makeKey = () => { if (making) return; sure_key = true; opened = ""; if (here() === "backups/key") open(); else location.hash = "backups/key"; };
  async function newKey(b, still) {
    if (!sure_key) return ask_in("backups", t.key_change, t.key_old, make("div", { class: "buttons" }, button(t.key_new, makeKey), button(t.cancel, free)));
    sure_key = false;
    making = true;
    const { key } = await call("/api/backup/key", {}).finally(() => { making = false; });
    if (!still()) return;
    const end = make("input", { maxlength: 12, autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    const copy = button(t.key_copy, async () => { await navigator.clipboard.writeText(key); copy.textContent = t.key_copied; });
    ask_in("backups", t.key_title, t.key_why, make("p", { class: "order" }, make("code", {}, key)),
      make("div", { class: "buttons" }, copy, button(t.key_file, async () => {
        const text = `${t.key_text(new Date().toLocaleDateString(lang, { dateStyle: "long" })).replace(/^/gm, "# ")}\n${key}\n`;
        const url = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
        make("a", { href: url, download: "odiseus-backup-key.txt" }).click();
        setTimeout(() => URL.revokeObjectURL(url), 60000);
      })),
      make("label", {}, t.key_end, end),
      make("div", { class: "buttons" }, button(t.key_done, async () => { await call("/api/backup/key/keep", { end: end.value }); if (b.key && b.every !== "never") return free(); held = ""; await refresh(); location.hash = "backups/where"; }, "main"), button(t.cancel, free)));
  }
  async function choose(b, still) {
    const p = await call("/api/backup/places", {});
    if (!still()) return;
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
    ask_in("backups", t.where_title, t.where_why, make("label", {}, t.copies_where, where), own, make("label", {}, t.copies_every, every),
      make("div", { class: "buttons" }, button(t.copies_save, async () => { await call("/api/backup/every", { every: every.value, disk: where.value || null }); await free(); }, "main"), button(t.cancel, free)),
      make("p", { class: "small soft" }, t.copies_night));
  }
  // What is in the copies and not here. It has its own pace: what is typed is never redrawn.
  function rescue() {
    const zone = make("div", { class: "lost" }), said = make("div", { "aria-live": "polite" }), list = make("ul", { class: "list" });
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
        parts.push(make("div", { class: "buttons" }, make("a", { class: "button main", href: url, download: h.name }, t.back_save), to_files(h)), make("p", { class: "soft" }, t.back_then));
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
    zone.append(said, first, tools);
    zone.look = async () => { wanted = null; await look(); };
    return zone;
  }
  // A new server: everything comes back from a backup. What is written there is not redrawn.
  async function back(still) {
    const b = await call("/api/backup/found", {});
    if (!still()) return;
    if (!b.found.length) return ask_in("add", t.back_look, t.back_none, make("div", { class: "buttons" }, button(t.look, () => back(still), "main"), button(t.cancel, () => { location.hash = "add"; })));
    const date = (m) => new Date(...[[0, 4], [4, 6], [6, 8], [9, 11], [11, 13]].map(([a, z], i) => Number(m.slice(a, z)) - (i === 1)));
    const which = make("select", {}, ...b.found.map((f) => make("option", { value: f.file }, `${moment(f.at ?? date(f.made) / 1000)} (${size(f.size)}${f.photos ? `, ${t.back_photos}` : ""})`)));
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
    ask_in("add", t.back_look, t.back_short, make("p", {}, make("b", {}, t.back_mind)), make("label", {}, t.back_which, which), alone, make("label", {}, t.back_films, films),
      make("label", {}, t.back_key, key),
      make("div", { class: "buttons" }, button(t.back_go, async () => {
        const ask = () => call("/api/backup/bring", { file: which.value, disk: films.value || null, key: key.value });
        // Finding the key takes time, and what is written here must not be lost.
        await sure(ask);
        key.value = "";
        seen = true;
        held = "";
        drawn = "";
        location.hash = "home";
        await refresh();
      }, "main"), button(t.cancel, () => { location.hash = "add"; })),
      make("details", {}, make("summary", {}, t.back_more_of), make("p", {}, t.back_what), make("p", {}, t.back_key_why), make("p", {}, t.back_time), make("p", { class: "order" }, line)));
  }

  // The server does not answer: nothing of what was known is said as if it were now.
  let gone = false, missed = 0;
  const problems = ["disk", "space", "port", "network", "backup", "update", "stopped", "silent", "missing", "unfinished", "gone", "changed", "name", "save", "kept", "copies", "outside", "newer", "unknown"];
  // The last look, unless it says nothing about now.
  const seenNow = (s) => (!gone && s.look_failed == null && !(s.old && !s.busy) ? s.report : null);
  // Everything that is wrong, the most serious first. The backups know more than the last look.
  // The gate is being opened: until then it is not stopped, it has not arrived.
  const opening = (s) => !["ready", "signin", "approve", "asking"].includes(s.outside?.stage) && s.work?.order.do === "outside" && s.work.order.on && (s.busy ? s.work.state === "running" : s.work.state === "done" && Date.now() < arrives);
  let arrives = 0;
  function wrong(s) {
    const o = s.outside, b = s.backup;
    // Solved since the last look, on the website of the tunnel. And what the person has to do there is not broken.
    const fine = !o || opening(s) || ["signin", "approve"].includes(o.stage) || (o.stage === "ready" && !o.who?.damaged && !(o.expires != null && o.expires < 30));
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
  // The server is still empty, because its backup did not come back.
  const back_failed = (s) => !apps.size && !s.busy && s.work?.order.do === "bring" && s.work.state !== "done" && (seen || s.work.recent);
  // What is being done, step by step.
  function doing(s) {
    const work = s.work?.state === "running" ? s.work : null, step = s.looking || s.taking ? null : work?.step, saves = step && saving(s) && t.save_steps[step.about];
    return { name: s.looking ? t.looking : s.taking ? t.back_taking : t.doing[work?.order.do] ?? t.doing.other, why: s.looking ? "" : saves ? saves[1] : saving(s) ? t.save_wait : t.close_ok,
      step: step && { at: step.at, of: step.of, about: saves ? saves[0] : nameOf(step.about) } };
  }

  // Everything that a scene needs to say how things are.
  let offers = [], facts = null;
  // What to keep, the first time: the groups that fit together in this machine, and the one that is chosen.
  let keep = null, by_one = false, led = false;
  const group_of = (s) => {
    const fits = (names) => (s.choices ?? []).find((c) => c.length === names.length && names.every((n) => c.includes(n)));
    // As much as fits, and with one place less, the photos and the files.
    keep = fits(keep ?? []) ?? fits(["photos", "multimedia", "files"]) ?? fits(["photos", "files"]) ?? [...(s.choices ?? [])].sort((a, b) => b.length - a.length)[0];
    return keep;
  };
  const owner = (x) => (apps.has(x) ? x : [...apps.keys()].find((a) => x.startsWith(`${a}-`)) ?? x);
  function know(s) {
    const r = seenNow(s), states = new Map(r?.apps ?? []), bad = wrong(s), waits = waiting(s), mine = [...apps.keys()], o = s.outside, b = s.backup, { at, sub } = route();
    // What a touch on "Turn off" did, until something else is done.
    const turned = ["stop", "start"].includes(s.work?.order.do) && (seen || s.work.recent) && !gone ? s.work : null, turning = turned && s.busy && turned.state === "running";
    // As the order left it: the look that comes after it takes a while. Once it has looked again, only what it found counts.
    if (turned?.state === "done" && s.looking && !(r && s.looked > turned.ended)) states.set(turned.order.app, turned.order.do === "stop" ? "off" : "right");
    // A part that is not a service by itself, such as `immich-db`, is of the one that needs it.
    for (const m of bad) if (!apps.has(m.about) && states.get(owner(m.about)) !== "off" && apps.has(owner(m.about))) states.set(owner(m.about), "wrong");
    const cinema = films.filter((a) => apps.has(a)), rest = mine.filter((a) => !films.includes(a)), entering = at === "services" && sub.startsWith("enter-") && apps.has(sub.slice(6)) ? sub.slice(6) : null, group = at === "services" && (sub === "films" || films.includes(entering)) && cinema.length > 1, uses = (a) => mine.filter((x) => (s.users[x] ?? []).includes(a));
    const updating = s.busy && !s.looking && ["update", "finish", "rollback"].includes(s.work?.order.do) ? s.work.step?.about : null;
    const isle = (id, name, all) => { const off = all.filter((a) => states.get(a) === "off").length; return { id, name, off: off === all.length, parts_off: off === all.length ? 0 : off, wrong: all.some((a) => states.get(a) === "wrong"), updating: all.includes(updating), changed: bad.some((m) => m.action.do === "decide" && all.includes(m.about)), uses: uses(id) }; };
    const adding_now = s.busy && s.work?.order.do === "install" ? s.work : null;
    const preparing = s.busy && !s.looking && s.work?.order.do === "prepare" ? s.work : null, part = preparing?.step && owner(preparing.step.about);
    // Which one it is at now: its steps say the app.
    const at_now = part && (films.includes(part) ? "multimedia" : Object.keys(packages).find((n) => packages[n] === part) ?? null);
    const choosing = !mine.length && !s.busy && !gone && !!s.choices?.length && !by_one;
    // While one is being added it is still an island that rises.
    offers = adding_now ? [...new Set([...offers, ...s.offers, adding_now.order.package])] : s.offers;
    const boats = (o?.who?.damaged ? [] : o?.who?.people ?? []).flatMap((p) => p.devices.map((d) => ({ d, p }))), late = ({ d, p }) => (waits.includes(p) && !d.blocked ? 1 : 0);
    boats.sort((x, y) => late(x) - late(y));
    // New versions, but not while something is wrong or not known (R9).
    const packs = !s.busy && r && !bad.length ? [...new Set(s.updates.map((u) => u.package))].map((name) => ({ name, apps: s.updates.filter((u) => u.package === name) })) : [];
    const work = s.work && !s.busy && (seen || s.work.recent) && s.work.state !== "done" ? s.work : null;
    const list = (title, lines) => (lines?.length ? [title, ...lines.map((l) => `  ${l}`), ""] : []);
    const nights = (b?.key && (b.nights?.length ? b.nights : b.last ? [b.last] : [])) || [];
    // The one that was chosen, also when a newer one comes before it.
    if (night) night = Math.max(0, nights.findIndex((n) => n.at === night_at));
    return {
      preparing, at_now, choosing, keep: choosing ? group_of(s) : null, s, bad, waits, gone, turned, turning, entering, group, uses, sub, packs, offers, adding_now, o, b, boats, boat, picks, night, nights, picked, asks_off, states, cinema, back_failed: back_failed(s), first: bad[0], doing: doing(s), report: r, saving: saving(s),
      owner, down: !!s.downloads && at === "services" && down_screens.includes(sub), sign: s.language && at === "services" && screens.includes(sub) ? tongue.sign(s, sub) : null, opening: opening(s), state: (a) => states.get(a), name_of: nameOf, plan: asked && s.plan?.package === asked ? s.plan : null,
      islands: group ? cinema.map((a) => isle(a, role(a), [a])) : [...(cinema.length > 1 ? [isle("cinema", t.films, cinema)] : cinema.map((a) => isle(a, role(a), [a]))), ...rest.map((a) => isle(a, role(a), [a]))],
      failed: s.look_failed != null ? t.look_failed : work && !back_failed(s) ? (bad.length || !r ? t.work_failed : t.work_failed_fine) : "",
      // As in the terminal, with its own titles.
      said: s.busy || gone ? "" : [s.look_failed, work?.said, ...(r && bad.length ? [...list("Checked:", r.checked), ...list("Probable cause (a guess, not checked):", r.guesses), ...list("What to do:", r.to_do)] : [])].filter(Boolean).join("\n").trim(),
    };
  }
  // What is left to do goes first, all of it. Then, what could be done, without filling the page.
  function ideas(f) {
    const { s, b, o } = f, go = (to, label) => goto([to, label]);
    const must = [
      // Nothing of films changes until this is answered, and what is not in the language is seen here.
      s.language && !s.language.language && !s.busy ? [t.tongue.ask, t.tongue.ask_why, go("services/language", t.tongue.choose)] : null,
      // The same choice as a notice until it is answered (protected-downloads, R3), and a VPN that fell.
      s.downloads?.choice === "unasked" ? [t.down.leak.join(" "), t.down.leak_why, go("services/downloads", t.down.cover)] : null,
      s.downloads?.choice === "held" ? (s.downloads.problem === "homeaddress" ? [t.down.stopped.join(" "), t.down.home_why, go("services/downloads", t.down.cover)] : [t.down.first.join(" "), t.down.first_why, go("services/downloads", t.down.cover)]) : null,
      s.downloads?.choice === "vpn" && !s.downloads.protected && !s.downloads.problem && !s.busy && f.state("qbittorrent") !== "off" ? [t.down.checking, t.down.checking_why, go("services/downloads", t.down.try_now)] : null,
      broken(s.downloads) ? [t.down.stopped.join(" "), t.down.problems[s.downloads.problem]?.(t.down.names[s.downloads.company] ?? t.down.a_vpn) ?? "", go("services/downloads", t.down.try_now)] : null,
      s.language?.nowhere ? [t.tongue.nowhere, t.tongue.nowhere_why, apps.has("prowlarr") ? make("a", { class: "button", ...entry.way("prowlarr") }, t.tongue.nowhere_go) : null] : null,
      s.language?.language && pending(s).length ? [t.tongue.count(pending(s).length), t.tongue.count_why, go("services/other", t.tongue.see)] : null,
      ...f.waits.slice(f.bad.length || !f.report ? 0 : 1).map((p) => [t.waits(who(p)), t.waits_why, button(t.wants_in_go, () => k.person(p))]),
      apps.size && b && !b.key ? [t.copy_none, t.no_copies_why, go("backups", t.copy_begin)] : null,
      b?.key && b.every === "never" ? [t.copies_off, t.no_copies_why, go("backups/where", t.copies_change)] : null,
      b?.key && b.own_disk && b.every !== "never" ? [t.at.backups, t.copies_own, go("backups/where", t.copies_change)] : null,
      o && ["signin", "approve"].includes(o.stage) ? [t.away_half, t.away_half_why, go("devices/away", t.trip_go_on)] : null,
      codes < 3 ? [`${t.codes_left} ${codes}`, t.few_codes, go("settings", t.at.settings)] : null,
    ].filter(Boolean);
    const could = [
      // What was skipped, or not done yet, is not a fault.
      o?.stage === "ready" && !(o.expires != null && o.expires < 30) ? left(o).slice(0, 1).map((n) => [...t.away_left[n], go("devices/away", t.trip_go_on)])[0] : null,
      ...f.packs.map((p) => [t.idea_update(p.apps.length), t.idea_update_why, button(t.update_all, k.update(p.name))]),
      !s.notices.length && [t.idea_notices, t.idea_notices_why, warned.firstChild?.turn_on ? button(t.idea_notices_go, warned.firstChild.turn_on) : go("settings", t.idea_notices_go)],
      !o && apps.size && !s.busy ? [t.idea_away, t.idea_away_why, go("devices/away", t.idea_away_go)] : null,
    ].filter(Boolean);
    return { must: must.length, todo: [...must, ...could.slice(0, Math.max(0, 2 - must.length))] };
  }
  const k = {
    make, button, apps, want, matter, secret, entry, capital, size, picture, run, call, stores, role, again, classic: !modern(), refresh: () => refresh(),
    show: (a) => { next = { picked: a }; const to = films.includes(a) && films.filter((x) => apps.has(x)).length > 1 ? "services/films" : "services"; if (location.hash === `#${to}`) { picked = a; again(); } else location.hash = to; },
    touch(id) {
      if (id === "cinema") return void (location.hash = "services/films");
      if (picked === id && route().sub.startsWith("enter-")) return void (location.hash = "services");
      if (!route().sub || route().sub === "films") { picked = picked === id ? null : id; asks_off = null; again(); if (picked) head(views.services.foot.querySelector(".card") ? views.services.foot : views.services.top); } else k.show(id);
    },
    ask_off: (a) => { asks_off = a; again(); },
    password: () => { next = { secret: true }; if (here() === "services/password") secret.show.click(); else location.hash = "services/password"; },
    update: (name) => async () => { if (confirm([t.update_sure, "", ...last.updates.filter((u) => u.package === name).map((u) => `${nameOf(u.app)}: ${u.from} → ${u.to}`)].join("\n"))) await want({ do: "update", package: name })(); },
    plan: (name, disk = null) => async () => { asked = name; if (!apps.size) by_one = true; await want({ do: "plan", package: name, disk })(); if (here() !== "add/") location.hash = "add"; },
    // One more, or one less. When it does not fit with the others, it takes the place of what is needed.
    keep(name) {
      const less = keep.filter((n) => n !== name), stay = (c) => c.filter((n) => keep.includes(n)).length + (c.includes("files") ? 0.5 : 0);
      // Something has to be kept.
      if (less.length < keep.length) keep = less.length ? less : keep;
      else keep = last.choices.filter((c) => c.includes(name) && c.every((n) => n === name || keep.includes(n))).sort((a, b) => stay(b) - stay(a))[0];
      again();
    },
    one_by_one: (yes) => () => { by_one = yes; again(); head(views.add.top); },
    unplan: () => { asked = null; again(); head(views.add.top); },
    person: (p) => k.boat((p.devices.find((d) => !d.blocked) ?? p.devices[0]).id),
    boat(id) {
      const p = facts.boats.find(({ d }) => d.id === id)?.p;
      const mark = () => { boat = id; picks = new Set(p?.apps.filter((a) => apps.has(a))); };
      if (id == null && route().at !== "devices") return;
      if (route().at !== "devices" || route().sub) { next = { boat: mark }; location.hash = "devices"; return; }
      mark(); again(); head(views.devices.top);
    },
    // One of the list of devices, and the one that has to be proved.
    look_at: (id) => { picked = id; again(); }, prove: (id) => trip.prove(id),
    // It says before if the one who closes it is left outside.
    close: async () => { if (!confirm(last.outside?.here ? t.away_off_here : t.away_off_sure)) return false; await want({ do: "outside", on: false })(); return true; },
    sure, redraw, head, role, drawing: () => tell_drawing(), want_sure: (order) => () => sure(want(typeof order === "function" ? order() : order)), scene: (f) => say_all.devices(f),
    tell: async (body, said) => { await call("/api/outside/who", body); if (said) say(said); drawn = ""; await refresh(); },
    make_key: makeKey, night: (i) => { night = i; night_at = facts.nights[i]?.at; again(); },
  };
  const tongue = languages(k);
  k.tongue = tongue;
  const theirs = others(k);
  k.theirs = theirs;
  const videos = video(k);
  k.videos = videos;
  k.busy = () => !!last?.busy;
  const removal = removing(k);
  const lib = library(k, start);
  k.library = lib;
  k.removing = removal;
  k.downloads = downloads(k);
  k.ago = ago;
  const say_all = scenes(k), trip = away(k);
  const visits = make("ul", { class: "list" });
  const look_visits = async () => {
    const all = await call("/api/outside/visits", {}), app = (a) => (a === "_panel" ? t.visits_panel : role(a));
    visits.replaceChildren(...(all.length ? all.map((v) => make("li", {}, make("div", {}, make("b", {}, `${v.name}, ${app(v.app)}`), make("span", { class: v.refused ? "bad" : "" }, [when(v.from), v.to - v.from > 59 && `${t.visits_to} ${new Date(v.to * 1000).toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" })}`, v.refused && t.visits_no].filter(Boolean).join(" ")), make("span", {}, v.person)))) : [make("li", {}, t.visits_none)]));
  };
  Object.assign(k, { visits });
  const lost = rescue();
  k.lost = lost;

  // The drawing says the same as the words. While it is repaired, the ship comes back step by step.
  function tell_drawing() {
    const f = facts;
    if (!f) return drawing.tell({ hurt: 0, known: false });
    const { s, report: r, bad, b } = f, { at, sub } = route(), mending = s.busy && s.work?.order.do === "repair" && s.work.step, adding = f.adding_now;
    const own = look.server.trim(), foreign = at === "services" && sub === theirs_screen ? theirs.islands() : at === "services" && sub === video_screen ? videos.islands() : at === "services" && Object.hasOwn(libraries, sub) && lib.has(sub) ? lib.islands(sub, role(libraries[sub])) : null, taken = at === "services" ? removal.islands({ ...f, sub }) : null;
    // On its pages the ship is beside the words, and the islands are not there.
    const boat = f.down && k.downloads.boat(sub);
    const viewer = at === "services" && sub === "player-name" && entry.viewer;
    drawing.tell({
      downloads: ship_state(s.downloads, f.down ? sub : "", f.down && ["hire", "key", "give"].includes(sub) ? k.downloads.hiring() : null), boat: !!boat,
      hurt: mending ? 1 - (mending.at - 1) / mending.of : !bad.length ? 0 : ["save", "copies", "kept", "update"].includes(bad[0].kind) ? 0.6 : 1, known: !gone && (!!mending || !!r),
      islands: viewer ? [{ id: "jellyfin", name: role("jellyfin"), x: 0.74, uses: [] }] : f.down ? [] : foreign ?? taken ?? f.islands, group: !foreign && !taken && f.group, picked: foreign || taken || viewer ? null : picked,
      offers: f.keep || f.preparing ? firsts.map((id) => ({ id, name: t.firsts[id][0], tight: f.keep && !s.choices.some((c) => c.includes(id)), chosen: (f.keep ?? f.preparing.order.packages).includes(id), have: !!f.preparing && !s.offers.includes(id), step: f.at_now === id && s.offers.includes(id) ? (f.preparing.step.at - 0.5) / f.preparing.step.of : null })) : [...Object.keys(packages).map((id) => ({ id, name: t.packages[id].short, have: !f.offers.includes(id), tight: !!s.tight?.[id], step: adding?.order.package === id ? (adding.step ? (adding.step.at - 0.5) / adding.step.of : 0.02) : null })), { id: "video", name: t.video.title, have: !!s.video?.added }],
      tunnel: ["ready", "offline"].includes(f.o?.stage), nights: f.nights.map((n, i) => (i && i < 6 && new Date(n.at * 1000).toDateString() !== new Date(f.nights[i - 1].at * 1000).toDateString() ? when(n.at).split(",")[0] : when(n.at))), night, copying: f.saving || !!b?.photos?.running, photos: apps.has("immich"), empty: !apps.size,
      quiet: at === "mine" ? !!sub : !!views[at]?.quiet,
      guides: { ...t.guides, add: f.keep || f.preparing ? t.guides.keep : t.guides.add, home: t.guides.home(own || t.guide_own), hurt: mending ? t.guides.mending : t.guides.hurt },
    });
  }

  const lost_it = () => [make("p", { class: "bad", role: "alert" }, `${t.net} `, button(t.net_again, refresh, "plain"))];
  function draw(s) {
    last = s;
    // Once: after that it draws itself again.
    if (apps.size && !warned.firstChild) warned.append(notices(s.notices));
    // The first time there is one thing to do, and it is there.
    if (!led && !apps.size && !s.busy && s.choices?.length && !back_failed(s) && here() === "home/") location.hash = "add";
    led = true;
    const f = facts = know(s), { bad, waits, report: r, turned, o, b } = f;
    Object.assign(f, ideas(f));
    // The island of the films, with the sign of what is being asked.
    if (f.sign && apps.has("jellyfin")) f.islands = [{ id: "jellyfin", name: role("jellyfin"), sign: f.sign, x: 0.74, uses: [] }];
    tongue.after(s);
    if (route().at === "services") theirs.ask();
    if (here() === `services/${video_screen}`) videos.ask();
    if (route().at === "services" && Object.hasOwn(libraries, route().sub) && lib.has(route().sub)) lib.ask(route().sub);
    lost.hidden = !b?.photos?.last;
    // Removed: what there is to delete of it and how to have it back, on the page without it.
    if (!s.busy && s.work?.order.do === "remove" && s.work.state === "done" && seen) {
      location.hash = `services/gone-${s.work.order.package}`;
      over = true;
      return void start();
    }
    // New apps are here: the page is another one now.
    if (!s.busy && ["install", "bring", "prepare"].includes(s.work?.order.do) && (s.work.state === "done" || s.work.order.do !== "install") && seen) {
      location.hash = s.work.order.do !== "install" ? "home" : { multimedia: "services/language", music: "services/songs", audiobooks: "services/books" }[s.work.order.package] ?? "services";
      over = true;
      return void start();
    }
    if (told_gone !== gone) draw_mine();
    for (const [name, v] of Object.entries(views)) {
      if (name === held || name === "mine") continue;
      const said = name === "services" ? entry.services(f, say_all[name]) : say_all[name](f);
      v.quiet = !!said.quiet;
      redraw(v.top, [...(gone && name !== "home" ? lost_it() : []), ...said.top].filter(Boolean));
      redraw(v.foot, (said.foot ?? []).filter(Boolean));
    }
    if (route().at === "mine") draw_mine();
    trip.draw(f);
    tell_drawing();
    settled();
    const count = (...kinds) => bad.filter((m) => kinds.includes(m.kind)).length;
    bar.mark(gone ? "unknown" : s.busy ? "waiting" : bad.length ? "wrong" : r ? "right" : "unknown", gone ? t.offline : f.turning ? t.turned[turned.order.do][0](role(turned.order.app)) : s.busy ? t.working : bad.length ? t.some_bad(bad.length) : r ? t.fine : t.not_known,
      {
        home: bad.length, services: bad.filter((m) => apps.has(owner(m.about))).length, settings: codes < 3 ? 1 : 0,
        backups: count("save", "kept", "copies", "backup") + (b && (!b.key || b.every === "never") ? 1 : 0),
        devices: waits.length + count("outside") + (o && ["signin", "approve"].includes(o.stage) ? 1 : 0),
      });
  }
  const urls = Object.fromEntries(apps);
  let told_gone = false;
  function draw_mine() {
    told_gone = gone;
    redraw(views.mine.top, [...(gone ? lost_it() : []), ...say_all.mine(route().sub, { photos: apps.has("immich"), files: apps.has("opencloud"), urls })].filter(Boolean));
  }
  // What was asked for has ended: it is said once, wherever one is.
  let was_doing = null, mended = null;
  function ended(s) {
    const order = s?.work?.order, running = s?.busy && s.work?.state === "running" ? order : null;
    if (was_doing && !running && s?.work?.state === "done" && JSON.stringify(order) === JSON.stringify(was_doing)) {
      if (t.turned[order.do]) say(t.turned[order.do][1](role(order.app)));
      else if (order.do === "save") say(t.save_done);
      else if (order.do === "repair") mended = s.work.ended;
    }
    if (s) was_doing = running;
    // Repaired, only when it has looked again and nothing is wrong.
    if (mended != null && s && !s.busy && s.looked > mended) { mended = null; if (seenNow(s) && !wrong(s).length) say(t.mended); }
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
      if (!views.home.top.isConnected && drawn) return;
      if (e.message === "enter") return start();
      s = null;
    }
    if (!views.home.top.isConnected && drawn) return;
    if (s && !s.old) tired = false;
    // What was said long ago is not kept on the page while it is looked at again.
    if (s && !s.looking && !s.old) heard = Date.now();
    if (!s?.looking) unasked = false;
    if (unasked && last && !gone) { clearTimeout(clock); clock = setTimeout(refresh, 1000); drawn = ""; return bar.mark("waiting", t.working); }
    if (s?.busy && s.work?.state === "running") seen = true;
    // It has 45 seconds from when it is done, by the clock of this browser.
    if (s?.busy && s.work?.order.do === "outside" && s.work.state === "running") arrives = Date.now() + 45000;
    ended(s);
    // One answer that does not come, as when the network of the apps changes, is asked for again at once.
    missed = s ? 0 : missed + 1;
    if (missed === 1 && last && !gone) { clearTimeout(clock); clock = setTimeout(refresh, 1000); return; }
    // The same answer says another thing once the gate had its time.
    const now = JSON.stringify([s, !!s && opening(s)]);
    gone = !s;
    if (now !== drawn) {
      drawn = now;
      if (s ?? last) {
        draw(s ?? last);
        if (over) return;
        // Turned off or on, here or elsewhere: what is seen of the photos may not be true any more.
        if (was !== (was = `${of("immich")} ${of("opencloud")}`)) look_photos();
      } else {
        for (const v of Object.values(views)) redraw(v.top, [make("h1", { class: "warn", role: "alert" }, t.net), make("p", { class: "first" }, t.net_why), make("div", { class: "buttons" }, button(t.net_again, refresh, "main"))]);
        tell_drawing();
        bar.mark("unknown", t.offline, {});
      }
    }
    // Also when nothing changed: what the address opens may have been waiting for this.
    if (s && views.home.top.isConnected) open();
    const soon = !s || s.busy || opening(s) || s.backup?.photos?.running || s.backup?.photos?.soon || (s.outside && (s.outside.stage !== "ready" || !s.outside.who ));
    // Where one waits for something to be seen, it is asked more often.
    const stepping = /^devices\/(away|add)$/.test(here()) && s?.outside;
    // A page left open does not go on saying what was true yesterday.
    clearTimeout(clock);
    if (soon || !document.hidden) clock = setTimeout(refresh, stepping && !s.busy && s.outside.stage !== "asking" ? 3000 : !soon ? 60000 : s?.busy || s?.outside?.stage === "asking" ? 1000 : 5000);
  }


  const here = () => { const { at, sub } = route(); return `${at}/${sub}`; };
  // What an address opens inside its place, when there is what it needs.
  const forms = {
    "backups/key": ["backups", () => last.backup && (last.backup.key || sure_key), (still) => newKey(last.backup, still)],
    "backups/where": ["backups", () => last.backup?.key, (still) => choose(last.backup, still)],
    "add/back": ["add", () => !apps.size, back],
    "mine/recover": ["mine", () => !lost.hidden, () => lost.look()],
    "devices/visits": ["devices", () => last.outside, look_visits],
  };
  function fail(at, e, action) {
    if (e.message === "enter") return start();
    if (at === "devices") return visits.replaceChildren(make("li", { class: "bad" }, t[`e_${e.message}`] ?? t.e_failed));
    if (at === "mine") return;
    const more = async () => { if (e.message === "again") await enter(); await action(); };
    ask_in(at, at === "backups" ? t.at.backups : t.had, "", make("p", { class: "bad", role: "alert" }, e.message === "again" ? t.again : t[`e_${e.message}`] ?? t.e_failed),
      make("div", { class: "buttons" }, button(e.message === "again" ? t.enter : t.look, more, "main"), button(t.cancel, () => { location.hash = at; })));
  }
  // Called when the address changes and after each answer: what cannot be opened yet waits.
  let opened = "", been = null;
  function open() {
    if (!last) return;
    const now = here();
    if (now !== been) {
      const first = been == null;
      if (now !== "backups/key") sure_key = false;
      if (now !== "add/") asked = null;
      been = now;
      opened = held = "";
      picked = next.picked ?? (now.startsWith("services/enter-") && apps.has(now.slice(15)) ? now.slice(15) : null);
      asks_off = boat = null;
      night = 0;
      next.boat?.();
      const see = next.secret;
      next = {};
      if (!first || picked) draw(last);
      else if (now.startsWith("mine")) draw_mine();
      tell_drawing();
      if (see) secret.show.click();
      if (!first) refresh();
    }
    const [at, can, action] = forms[now] ?? [];
    if (!action || opened === now || last.busy && at !== "devices" || gone || !can()) return;
    opened = now;
    const still = () => here() === now && opened === now && views[at].top.isConnected;
    const go = () => action(still);
    // A key that was asked for is asked for again if the passkey is needed first.
    const asked_key = sure_key;
    go().catch((e) => { if (still()) fail(at, e, () => { sure_key = asked_key; return go(); }); });
  }
  Object.assign(acts, {
    can: (what) => (what === "update" ? !!facts?.packs.length : what === "save" ? !!apps.size : what === "other" || what === look.style),
    update: () => { location.hash = "services"; const [p] = facts?.packs ?? []; if (p) k.update(p.name)().catch(failed); },
    save: () => { const b = last?.backup; location.hash = "backups"; if (b?.key && b.every !== "never" && !last.busy) want({ do: "save" })().catch(failed); },
    other: () => { location.hash = "settings"; sure(numberShare).catch(failed); },
    guides: () => { change({ labels: look.labels === "yes" ? "no" : "yes" }); say(look.labels === "yes" ? t.guides_on : t.guides_off); },
  });
  function failed(e) { if (e.message === "enter") return void start(); say(t[`e_${e.message}`] ?? t.e_failed); }
  // How an app is, for the parts of the page that show what it has.
  const of = (name) => (last?.busy && last.work?.order.app === name && last.work.order.do === "start" ? "waiting" : new Map((last && seenNow(last)?.apps) ?? []).get(name));
  let was, settled = () => {};
  return { of, trip, on_settled: (f) => { settled = f; }, turn_on: (name) => want({ do: "start", app: name })(), views, notices: warned, refresh, open, k };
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
  if (able) box.turn_on = on;
  return box;
}

// Where each app is offered by who makes it.
const stores = {
  immich: [["iPhone", "https://apps.apple.com/app/id1613945652"], ["Android", "https://play.google.com/store/apps/details?id=app.alextran.immich"]],
  opencloud: [["iPhone", "https://apps.apple.com/app/id6743121005"], ["Android", "https://play.google.com/store/apps/details?id=eu.opencloud.android"]],
  navidrome: [["iPhone", "https://apps.apple.com/app/id1530145038"], ["Android", "https://play.google.com/store/apps/details?id=org.moire.ultrasonic"]],
  audiobookshelf: [["iPhone", "https://apps.apple.com/app/id6475201956"], ["Android", "https://play.google.com/store/apps/details?id=com.audiobookshelf.app"]],
  computer: [["Windows", "https://apps.microsoft.com/detail/9pbx43hcmldq"], ["Mac, Linux", "https://opencloud.eu/en/product/download-apps"]],
};

// What an app is going to ask for, before it opens. What is known by heart is remembered in this browser.
function entries(apps, state) {
  const key = "odiseus-known";
  let known = [], app = "", all = null, hiding, turn = 0, parts = [];
  let viewer_failed = false, tele;
  try { const v = JSON.parse(localStorage.getItem(key)); if (Array.isArray(v)) known = v; } catch { /* private window */ }
  const pass = make("span", {}), see = button(t.enter_see, async () => { if (shown()) return hide(); await ask(); reveal(); });
  const shown = () => !!pass.querySelector("code");
  const reveal = () => { if (all) { pass.replaceChildren(make("code", {}, all.password)); see.textContent = t.hide; } };
  // Gone from the page as soon as it is not needed.
  function hide() { turn++; clearTimeout(hiding); all = null; pass.textContent = t.enter_covered; see.textContent = t.enter_see; }
  async function ask() {
    if (all) return;
    const mine = ++turn, got = await sure(() => call("/api/password", {}));
    if (mine !== turn || document.hidden) return;
    all = got;
    clearTimeout(hiding);
    hiding = setTimeout(hide, 60000);
  }
  const copier = (what) => button(t.enter_copy, async (b) => {
    await what();
    if (b === copy_pass && !all) return;
    // A browser may not let it copy after asking for the passkey: then it is seen, and the next touch copies.
    try { await navigator.clipboard.writeText(b === copy_pass ? all.password : "admin"); } catch { return b === copy_pass ? reveal() : undefined; }
    say(t.enter_copied);
    b.textContent = t.enter_copied;
    setTimeout(() => { b.textContent = t.enter_copy; }, 3000);
  });
  const copy_user = copier(async () => {}), copy_pass = copier(ask);
  copy_user.setAttribute("aria-label", `${t.enter_copy}: ${t.user}`);
  copy_pass.setAttribute("aria-label", `${t.enter_copy}: ${t.pass}`);
  const line = (what, value, ...end) => make("li", {}, make("div", {}, make("b", {}, what), value), make("div", { class: "pair-of" }, ...end));
  const sheet = (a) => {
    if (a === app) return parts;
    app = a;
    hide();
    const knows = make("input", { type: "checkbox", checked: known.includes(a), onchange: () => {
      known = known.filter((x) => x !== a).concat(knows.checked ? a : []);
      try { localStorage.setItem(key, JSON.stringify(known)); } catch { /* private window */ }
    } });
    return parts = [make("h1", {}, t.enter_title), make("p", { class: "first" }, t.enter_sheet),
      make("ul", { class: "list entry" }, line(t.user, make("span", {}, make("code", {}, "admin")), copy_user), line(t.pass, pass, see, copy_pass)),
      make("label", { class: "pick" }, knows, t.enter_known),
      make("div", { class: "buttons" }, make("a", { class: "button main", href: apps.get(a), target: "_blank", rel: "noreferrer" }, t.enter_open(purpose(a))), make("a", { class: "button", href: "#services" }, t.back)),
      make("p", { class: "small soft" }, `${t.enter_mind} ${t.enter_yours}`)];
  };
  const open_viewer = async (name) => {
    const tab = window.open("about:blank", "_blank");
    if (tab) {
      tab.opener = null;
      try {
        const answer = await call("/api/player/entry", { name });
        if (answer.name_needed) {
          tab.close();
          state.player_entry = "new";
          location.hash = "services/player-name";
          return;
        }
        tab.location.replace(answer.url);
        state.player_entry = "ready";
        if (name !== undefined) location.hash = "services";
        return;
      } catch (e) {
        tab.close();
        if (e instanceof Refused && ["name", "taken", "enter", "busy"].includes(e.message)) throw e;
      }
    }
    viewer_failed = true;
    location.hash = "services/enter-jellyfin";
  };
  const name_input = (id) => make("input", { id, type: "text", maxlength: 20, autocomplete: "off", required: true });
  const name = name_input("viewer-name");
  const submit = make("button", { type: "submit", class: "main" }, t.viewer_open);
  const form = make("form", { onsubmit: (e) => { e.preventDefault(); run(submit, () => open_viewer(name.value)); } },
    make("label", { for: name.id }, t.viewer_name, name), make("div", { class: "buttons" }, submit,
      make("a", { class: "button", href: "#services/enter-jellyfin" }, t.viewer_password)));
  const first_viewer = () => [make("h1", {}, t.viewer_title), make("p", { class: "first" }, t.viewer_why, " ", make("b", {}, t.viewer_no_password)), form];
  const tele_link = (href = "#services/tele") => make("a", { class: "button", href }, t.tele.link);
  function quick_connect() {
    const w = t.tele, path = "/api/player/number";
    const heading = make("h1", {}, w.title), content = make("div");
    const notes = make("div", { class: "three" }, ...w.notes.map(([title, why]) => make("section", {}, make("h2", {}, title), make("p", {}, why))));
    const steps = make("ol", { class: "steps" }, make("li", {}, w.install),
      make("li", {}, w.address, " ", make("b", { class: "addr" }, apps.get("jellyfin"))), make("li", {}, w.choose));
    const back = goto(["services", t.back]);
    async function load() {
      heading.textContent = w.title;
      content.replaceChildren(steps, make("p", { role: "status" }, t.looking), back);
      let viewer;
      try {
        viewer = await call(path);
      } catch (e) {
        if (!content.isConnected || location.hash !== "#services/tele") return;
        if (e.message === "enter") return start();
        content.replaceChildren(steps, make("p", { class: "bad", role: "alert" }, t[`e_${e.message}`] ?? t.e_failed),
          make("div", { class: "buttons" }, button(t.look, load), back));
        return;
      }
      const code = make("input", { type: "text", class: "number", maxlength: 7, inputmode: "numeric", autocomplete: "off", placeholder: "··· ···", "aria-label": w.number });
      const name = name_input("tele-name"), label = make("label", { for: name.id }, t.viewer_name, name);
      const account = make("p");
      const submit = make("button", { type: "submit", class: "main", disabled: true }, w.allow);
      const digits = () => code.value.replaceAll(" ", "");
      const show_account = () => {
        label.hidden = name.disabled = !viewer.name_needed;
        account.textContent = w.as(viewer.name ?? name.value.trim());
        submit.disabled = !/^[0-9]{6}$/.test(digits());
      };
      code.addEventListener("input", show_account);
      name.addEventListener("input", show_account);
      const form = make("form", { onsubmit: (e) => {
        e.preventDefault();
        if (submit.disabled) return;
        run(submit, async () => {
          const body = { code: digits(), name: viewer.name_needed ? name.value : undefined };
          let answer;
          try {
            answer = await sure(() => call(path, body));
          } catch (e) {
            if (viewer.name_needed && e.message === "player_number") {
              viewer = await call(path).catch(() => viewer);
              show_account();
            }
            throw e;
          }
          if (answer.name_needed) {
            viewer = answer;
            show_account();
            name.focus();
            return;
          }
          state.player_entry = "ready";
          heading.textContent = w.done;
          content.replaceChildren(make("p", { class: "first" }, w.done_why),
            make("div", { class: "buttons" }, goto(["services", w.finish]), button(w.more, load)));
          if (heading.isConnected) head(heading.parentElement);
        });
      } }, code, label, account, make("div", { class: "buttons" }, submit, back));
      show_account();
      content.replaceChildren(steps, form, notes);
    }
    void load();
    return { quiet: true, top: [heading, content], foot: [] };
  }
  const knows = (a) => known.includes(a);
  // Where a link to an app goes: to the app, or to the sheet for who does not know yet.
  return {
    sheet, hide, known: knows, first_viewer, viewer: !!state.player_entry,
    services(f, scene) {
      if (f.entering !== "jellyfin") viewer_failed = false;
      if (f.sub === "tele" && f.s.player_entry) return tele ??= quick_connect();
      tele = null;
      const said = scene(f);
      if (f.s.player_entry && (f.sub === "films" || f.entering === "jellyfin")) {
        const href = viewer_failed ? `https://${location.host}/#services/tele` : undefined;
        const why = viewer_failed ? make("p", { role: "status" }, t.viewer_failed) : null;
        return { ...said, top: [...said.top, why, make("div", { class: "buttons" }, tele_link(href))] };
      }
      return said;
    },
    open_viewer: () => {
      if (state.player_entry === "new") location.hash = "services/player-name";
      else return open_viewer();
    },
    way: (a) => (knows(a) ? { href: apps.get(a), target: "_blank", rel: "noreferrer" } : { href: `#services/enter-${a}` }),
  };
}

function home(s) {
  const apps = new Map(s.apps.map((a) => [a.name, a.url])), bar = menu(apps, named_as());
  // Gone from the page as soon as it is not needed.
  const shown_secret = () => {
    const box = make("div", { class: "secret" });
    let hiding, turn = 0;
    const hide = () => { turn++; clearTimeout(hiding); box.replaceChildren(); };
    const show = button(t.pass_see, async () => {
      const mine = ++turn, all = await call("/api/password", {});
      // Whoever asked for it has left, or has hidden the page.
      if (mine !== turn || document.hidden) return;
      const copy = button(t.copy, async () => { await navigator.clipboard.writeText(all.password); copy.textContent = t.copied; });
      const line = (what, value, end) => make("li", {}, make("div", {}, make("b", {}, what), make("span", {}, make("code", {}, value))), end);
      box.replaceChildren(make("ul", { class: "list" }, line(t.user, all.user), all.mail && apps.has("immich") ? line(`${t.user} (${t.roles.immich})`, all.mail) : null, line(t.pass, all.password, copy)),
        make("div", { class: "buttons" }, button(t.hide, () => { hide(); location.hash = "services"; })));
      clearTimeout(hiding);
      hiding = setTimeout(hide, 60000);
    }, "main");
    return { box, hide, show };
  };
  const secret = shown_secret(), entry = entries(apps, s), how = status(apps, bar, s.codes, secret, entry);
  leave = () => { secret.hide(); entry.hide(); };
  const device = (d) => make("li", {}, make("div", {}, make("b", {}, d.name), make("span", {}, `${t.added} ${day(d.added)}, ${t.used} ${day(d.used)}`)),
    button(t.remove, async () => {
      if (!confirm(t.remove_sure)) return;
      await call("/api/device/remove", { id: d.id });
      await start();
    }));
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
  const no_files = not_seen("files", "opencloud", t.at.files, { off: [t.files_off, t.files_off_why], wait: [t.files_wait, t.files_wait_why] });
  const seen_files = apps.has("opencloud") ? folders({ ask: call, trouble: no_files, enter: start }) : null;
  const thrown = seen_files && trash({ ask: call, trouble: no_files, enter: start });
  const send_files = seen_files && sending({ ask: call, enter: start, changed: () => seen_files.again(), here: seen_files.seen, into: seen_files.folder });
  const seen_photos = apps.has("immich") ? gallery({ ask: call, trouble: no_photos, enter: start }) : null;
  const send = seen_photos && sending({ ask: call, enter: start, changed: () => seen_photos.again(), here: () => route().at === "photos" && route().sub === "", see: seen_photos.show });
  const bin_days = make("p", { class: "soft" }), up = (to, name) => make("p", { class: "up" }, make("a", { href: `#${to}` }, `‹ ${name}`));
  const binned = seen_photos && gallery({ ask: call, trouble: no_photos, enter: start, bin: true, days: (n) => { bin_days.textContent = n ? t.bin_why(n) : ""; } });
  const bin_page = binned && make("div", { hidden: true }, up("photos", t.at.photos), make("h1", {}, t.bin_title), bin_days, binned.box, make("p", { class: "else" }, t.bin_else), make("div", { class: "buttons" }, goto(["mine/recover", t.mine_back])));
  const grid_page = seen_photos && make("div", {}, up("mine", t.at.mine), make("div", { class: "head-of" }, make("h1", {}, `${t.at.photos}.`), make("div", { class: "tools" }, seen_photos.kit, tool(send.buttons[0], "up", t.tools.up, t.send))), make("p", { class: "soft whose" }, t.photos_yours), send, seen_photos.box);
  const thrown_page = thrown && make("div", { hidden: true }, thrown.box);
  const files_page = seen_files && make("div", {}, seen_files.box);
  seen_files?.uploads(send_files);
  const none = (at) => [make("h1", {}, `${t.at[at]}.`), make("p", { class: "first" }, t.mine_none_why), make("div", { class: "buttons" }, goto(["add", t.at.add]))];
  const v = how.views, close = make("a", { class: "close", href: "#home" }, t.close);
  const sections = Object.fromEntries(Object.entries(v).map(([name, { top, foot }]) => [name, [top, foot]]));
  // The assistant for the access away from home has the whole page of the devices.
  sections.devices = [...sections.devices, how.trip.box];
  // In Classic the drawing is a strip, with how the server is on it.
  const strip = make("div", { class: "strip" }, v.home.top);
  if (!modern()) sections.home = [strip, v.home.foot];
  Object.assign(sections, {
    photos: seen_photos ? [grid_page, bin_page] : none("photos"),
    files: seen_files ? [files_page, thrown_page] : none("files"),
    settings: [make("div", { class: "cap" }, make("h1", {}, t.at.settings), close),
      make("section", {}, make("h2", {}, t.looks), make("p", { class: "soft" }, t.looks_why), styles((style) => { home(s); document.querySelector(`.sample.${style}`)?.parentElement.focus(); }), show_look, looks),
      s.apps.length ? how.notices : null,
      make("section", {}, make("h2", {}, t.settings_devices), make("ul", { class: "list" }, ...s.devices.map(device)),
        make("div", { class: "buttons" },
          button(t.add_other, () => sure(numberShare)),
          button(t.add_here, async () => { await addDevice(guessName()); await start(); }))),
      make("section", {}, make("h2", {}, t.codes_name), make("p", { class: s.codes < 3 ? "bad" : "" }, `${t.codes_left} ${s.codes}`),
        make("div", { class: "buttons" }, button(t.new_codes, async () => {
          if (confirm(t.new_codes_sure)) codesPage((await call("/api/codes", {})).codes);
        }))),
      make("section", {}, make("h2", {}, `Odiseus ${s.version}`), make("div", { class: "buttons" },
        button(t.leave, async () => { await call("/api/leave", { all: false }); await start(); }),
        button(t.leave_all, async () => { await call("/api/leave", { all: true }); await start(); })))],
  });
  const boxes = Object.entries(sections).map(([name, parts]) => [name, make("div", { class: `at ${name}`, hidden: true }, ...parts)]), box_of = (at) => boxes.find(([name]) => name === at)[1];
  show(...boxes.map(([, box]) => box));
  document.body.className = "in";
  for (const style of ["classic", "modern"]) acts[style] = () => { change({ style }); home(s); };
  touched = (place, id) => {
    if (place === "services") how.k.touch(id);
    else if (place === "add") { if (Object.hasOwn(packages, id) || id === "video") box_of("add").querySelector(`.foot [data-id="${id}"] :is(a, button)`)?.click(); }
    else if (place === "mine") location.hash = "mine/recover";
    else if (place === "backups") how.k.night(+id.split(" ")[1]);
    else if (place === "devices") location.hash = "devices/away";
  };
  let before = "", under = "home", deep = false;
  // The files, and the devices once there is a list of them, are over a sea of their own that the page places.
  const at_sea = (at) => modern() && (at === "files" ? !!seen_files : at === "photos" ? !!seen_photos && matchMedia("(min-width: 56.3125em)").matches : at === "devices" && !!box_of("devices").querySelector(":scope > :not([hidden]) [data-sea]"));
  const drawn_at = (at) => (at === "files" ? (seen_files ? at : "mine") : at === "photos" && at_sea(at) ? at : at === "devices" && at_sea(at) ? "trip" : at);
  const float = (at) => { const on = at_sea(at); document.body.classList.toggle("afloat", on); document.body.classList.toggle("sunken", on && (at === "devices" || deep)); };
  how.on_settled(() => { const at = document.body.classList.contains("over") ? under : route().at; if (at === "devices" && modern()) { float(at); drawing.at(drawn_at(at)); } });
  move = () => {
    const { at, sub } = route(), bin = at === "photos" && sub.startsWith("bin") && !!binned, away = at === "files" && sub === "bin" && !!thrown, flat = (at === "photos" && !!seen_photos) || (at === "files" && !!seen_files && !modern());
    // Opening one photo is not going to another place.
    const now = `${at}/${sub.replace(/-?one$/, "")}`, moved = before && before !== now;
    // In Modern, Settings open at one side of where one was.
    const over = modern() && at === "settings";
    if (!over && !flat) { under = at; close.href = `#${now.replace(/\/$/, "")}`; }
    before = now;
    shut();
    if (moved) leave();
    for (const [name, box] of boxes) {
      box.hidden = name !== at && !(over && name === under);
      box.inert = over && name === under;
    }
    document.body.classList.toggle("flat", flat);
    document.body.classList.toggle("over", over);
    // The files are over a sea of their own, which stays below however long they are.
    const trip = at === "devices" && ["away", "add", "invite"].includes(sub);
    if (!over) { for (const part of [v.devices.top, v.devices.foot]) part.hidden = trip; how.trip.at(at === "devices" ? sub : ""); }
    if (!over) deep = away;
    float(over ? under : at);
    bar.here(over ? under : at);
    // The photos are seen with nothing behind.
    const dry = flat && !at_sea(at);
    if (dry) drawing.canvas.remove?.();
    else if (modern()) document.body.prepend(drawing.canvas);
    else (at === "settings" ? show_look : strip).prepend(drawing.canvas);
    if (!dry) drawing.at(modern() ? drawn_at(over ? under : at) : "home", !!moved && modern());
    if (binned) { grid_page.hidden = bin; bin_page.hidden = !bin; }
    if (thrown) { files_page.hidden = away; thrown_page.hidden = !away; }
    document.title = at === "home" ? named_as() : `${bin ? t.bin_title : away ? t.files_bin : t.at[at]} · Odiseus`;
    how.open();
    seen_photos?.at(at === "photos" && !bin, at === "photos" && sub === "one");
    seen_files?.at(at === "files" && !away);
    thrown?.at(away);
    binned?.at(bin, bin && sub === "bin-one");
    const here = bin ? bin_page : away ? thrown_page : box_of(at);
    if (moved) {
      scrollTo(0, 0);
      if (!over) for (const e of here.querySelectorAll(":scope > :is(.top, .foot)")) { e.classList.remove("enters"); void e.offsetWidth; e.classList.add("enters"); e.came = Date.now(); }
      const to = here.querySelector("h1, h2.name");
      if (to) { to.tabIndex = -1; to.focus({ preventScroll: true }); }
    }
  };
  move();
  look_again = how.refresh;
  look_photos = () => { seen_files?.again(); thrown?.again(); seen_photos?.again(); binned?.again(); };
  how.refresh();
}

// What to do when the address changes, and when the page is left.
let move = () => {}, leave = () => {}, look_again = () => {}, look_photos = () => {};
addEventListener("visibilitychange", () => (document.hidden ? leave() : look_again()));

async function start() {
  leave();
  move = leave = look_again = look_photos = () => {};
  const link = new URLSearchParams(location.hash.slice(1)).get("link");
  if (link) {
    // Out of the address bar and of the history.
    history.replaceState(null, "", "/");
    return addPage(link);
  }
  try {
    const s = await call("/api/look");
    // Somebody came from the look of the player, and had to enter first.
    if (s.entered && location.hash === "#look") location.replace("/look");
    else if (s.entered) home(s);
    else if (s.ready) enterPage();
    else numberPage(false);
  } catch (e) {
    show(make("section", {}, make("p", { class: "bad", role: "alert" }, t[`e_${e.message}`] ?? t.e_failed)));
  }
}
addEventListener("hashchange", () => (location.hash.startsWith("#link=") ? start() : move()));
start();

