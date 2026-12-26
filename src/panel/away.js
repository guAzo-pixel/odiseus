// Taking Odiseus away from home, with one thing on each screen, and inviting somebody
// (docs/specs/away-assistant.md). The step comes from what the server knows. It keeps nothing: what was
// chosen here, and the link of an invitation, are forgotten with the page.
import { t } from "/words.js";

const on_phone = /iPhone|iPad|iPod|Android/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
const system = /Windows/.test(navigator.userAgent) ? "windows" : /Mac/.test(navigator.userAgent) ? "mac" : /Linux|CrOS/.test(navigator.userAgent) && !on_phone ? "linux" : "windows";
const systems = { windows: "Windows", mac: "Mac", linux: "Linux" };
const stores = [["Google Play", "https://play.google.com/store/apps/details?id=com.tailscale.ipn"], ["App Store", "https://apps.apple.com/app/tailscale/id1470499037"]];
if (/iPhone|iPad|iPod|Mac/.test(navigator.userAgent)) stores.reverse();
export const kind_of = (d) => (/ios|android/i.test(d.system) ? "phone" : "laptop");

// The devices of whoever manages the server, and which steps are left once the door is open.
export const own_of = (o) => (o?.who?.people ?? []).filter((p) => p.mine).flatMap((p) => p.devices).filter((d) => !d.blocked);
export function left(o) {
  if (o?.stage !== "ready" || !o.who || o.who.damaged) return [];
  const mine = own_of(o), all = [o.expires != null && 4, !mine.length && 5, mine.length && !mine.some((d) => d.entered) && 6].filter(Boolean), skipped = o.skipped ?? [];
  // The ones that were skipped are said after the others.
  return [...all.filter((n) => !skipped.includes(n)), ...all.filter((n) => skipped.includes(n))];
}

export function away(k) {
  const { make, button } = k;
  const box = make("div", { class: "trip", hidden: true });
  const site = (url, label, kind = "") => make("a", { class: `button ${kind}`, href: url, target: "_blank", rel: "noreferrer" }, label);
  const go = (to, label, kind = "") => make("a", { class: `button ${kind}`, href: `#${to}` }, label);
  const word = (to, label) => make("a", { href: `#${to}` }, label);
  const buttons = (...all) => make("div", { class: "buttons" }, ...all.filter(Boolean));
  // What goes between two asterisks is what one looks for on the other page.
  const rich = (text) => text.split("*").map((s, i) => (i % 2 ? make("b", {}, s) : s));
  const steps = (all) => make("ol", { class: "steps" }, ...all.map((x) => make("li", {}, ...rich(x))));
  const first = (text) => make("p", { class: "first" }, ...rich(text));
  const small = (text) => make("p", { class: "small soft" }, ...rich(text));
  const wait = (text) => make("p", { class: "wait", role: "status" }, make("i"), make("i"), make("i"), make("span", {}, text));

  let f = null, sub = "", drawn = "", since = 0, clock;
  // What one takes, the one that is being proved, and the ones that were here before adding another.
  let choice = on_phone ? "this" : "phone", target = null, before = null, unaware = false, also_linux = system === "linux";
  // The link to sign in, and the one that makes a passkey.
  let visit = 0, link = null, asked = null, door = null, no_key = false;
  const reached = new Map();
  // Since this page was opened: step 4 was left for later, and somebody was asked to try a device.
  let later = false, tried = false;

  // ---- Which step it is
  function where() {
    const { s, o } = f;
    if (!k.apps.size || o?.who?.damaged || o?.stage === "offline" || (o?.stage === "stopped" && !f.opening)) return { at: "else" };
    if (f.opening) return { at: "opening", n: 1 };
    if (!o) return { at: "need", n: 1 };
    if (o.stage === "signin") return { at: "account", n: 2 };
    if (o.stage === "approve") return { at: "leave", n: 3 };
    // For some seconds nobody knows: what was there stays.
    if (o.stage !== "ready" || !o.who) return { at: "unsure" };
    const mine = own_of(o), one = target ? mine.find((d) => d.id === target) : before ? mine.find((d) => !before.has(d.id)) : null, skipped = o.skipped ?? [];
    if (target && one) return prove(one, [one]);
    if (before) return one ? prove(one, [one]) : { at: "take", n: 5 };
    const next = left(o).find((n) => !(n === 4 && later)), inside = mine.find((d) => d.entered);
    // What was skipped before does not hide that the test has just gone well. Without a device that got in, it is never done.
    if (inside && (!next || (tried && skipped.includes(next)))) return { at: "done", d: inside };
    if (next === 4) return { at: "lasting", n: 4 };
    if (next === 5) return { at: "take", n: 5 };
    return prove(mine.find((d) => kind_of(d) === (choice === "laptop" ? "laptop" : "phone")) ?? mine[0], mine);
  }
  function prove(d, all) {
    if (d.entered) return { at: "done", d };
    tried = true;
    if (f.o.sees === false) return { at: "blind", n: 6, d };
    // While somebody puts their finger, it is not missing yet.
    if (d.reached != null && !reached.has(d.id)) { reached.set(d.id, Date.now()); setTimeout(() => again(), 45500); }
    if (no_key || (d.reached != null && Date.now() - reached.get(d.id) > 45000)) return { at: "no_key", n: 6, d };
    return { at: "prove", n: 6, d, all };
  }

  // ---- What each one says
  // Their website, with where to press. It is a drawing: what it says is in the steps too.
  const spot = (n, tag, text) => make(tag, { class: "spot" }, text, make("i", {}, String(n)));
  const web = (...inside) => make("figure", { class: "web" }, make("figcaption", {}, t.trip_where), make("div", { "aria-hidden": "true" }, make("p", { class: "tab" }, make("i"), make("i"), "Tailscale · Machines"), ...inside));
  const line = (...all) => make("p", { class: "line" }, ...all);
  const code = (what, over, under) => make("figure", { class: "code" }, over && make("figcaption", {}, over), k.picture(what), under && make("p", { class: "small soft" }, under));
  const gadget = (kind, extra = {}) => make("i", { "data-device": kind, "data-on": "water", "aria-hidden": "true", ...extra });
  const mine_name = (d) => t.trip_mine[kind_of(d)];

  const says = {
    need: ({ s }) => ({ title: t.trip_need, tell: [first(t.trip_need_why), make("div", { class: "ready" }, make("b", {}, t.trip_ready), ...t.trip_ready_all.map((x) => make("span", {}, x))),
      ...(s.work?.order.do === "outside" && f.failed ? [make("p", { class: "bad", role: "alert" }, f.failed), f.said ? make("details", {}, make("summary", {}, t.details), make("pre", {}, f.said)) : null] : []),
      s.busy ? make("p", { class: "soft" }, t.e_busy) : buttons(button(t.trip_begin, k.want({ do: "outside", on: true }), "main"))],
      route: [gadget("laptop", { class: "two-of" }), gadget("phone", { class: "two-of" })] }),
    opening: () => ({ title: t.gate_doing, tell: [first(t.trip_opening), make("progress")] }),
    account: ({ o }, stuck) => {
      const again = button(t.trip_link_again, async () => { await k.sure(() => k.call("/api/outside/again", {})); link = asked = null; since = Date.now(); await k.refresh(); }, stuck ? "main" : "");
      const open = () => link ? site(link.link, t.away_open, "main") : button(t.away_link, async () => { const mine = visit, l = await k.sure(() => k.call("/api/outside/link", {})); if (mine !== visit) return; link = { of: o.link, ...l }; since = Date.now(); again_now(); }, stuck ? "" : "main");
      if (o.internet === false) return { title: t.trip_no_net, tell: [first(t.trip_no_net_why), wait(t.trip_waits.net)] };
      if (!o.link) return { title: t.trip_account, tell: [first(t.trip_account_why), wait(t.away_wait)] };
      return { title: t.trip_account, tell: [first(t.trip_account_why), buttons(open()), link || !asked ? wait(t.trip_waits.account) : null, on_phone && link ? small(t.trip_nobody) : null], stuck: [buttons(again, open())],
        aside: link && !on_phone ? code(link, t.trip_or_camera, t.trip_nobody) : null };
    },
    leave: ({ o }) => {
      const server = o.needs === "server", a = `${o.address}/32`;
      return { title: t.trip_leave, tell: [first(server ? t.trip_leave_server_why : t.trip_leave_why), steps(server ? t.trip_leave_server : t.trip_leave_steps(a)), buttons(site(o.site, t.away_open, "main")), wait(t.trip_waits.leave)],
        stuck: [buttons(site(o.site, t.away_open, "main"))], reasons: t.trip_stuck.leave(a),
        aside: server ? web(line(spot(1, "b", "odiseus"), make("span", {}, "Needs approval")), make("div", { class: "drop" }, spot(2, "b", "Approve"), make("span", {}, "Remove machine…")))
          : web(line(spot(1, "b", "odiseus"), make("span", {}, "Connected")), make("hr"), line(make("b", {}, "Subnets"), spot(2, "span", "Review / Edit")), line(spot(2, "span", `☑ ${a}`)), line(make("span"), spot(3, "strong", "Save"))) };
    },
    lasting: ({ o }) => ({ title: t.trip_lasting, tell: [first(t.trip_lasting_why), steps(t.trip_lasting_steps), buttons(site(o.site, t.away_open, "main"), skipper(4, t.trip_skip_this)), small(t.trip_stolen)], stuck: [buttons(site(o.site, t.away_open, "main"), skipper(4, t.trip_skip_this))], reasons: t.trip_stuck.lasting,
      aside: web(line(make("b", {}, "odiseus"), spot(1, "span", "···")), make("div", { class: "drop" }, make("span", {}, "Edit machine name…"), spot(2, "b", "Disable key expiry"), make("span", {}, "Edit route settings…"), make("span", {}, "Remove machine…"))) }),
    take: ({ o }) => {
      const laptop = choice === "laptop", pick = (id, label) => make("button", { type: "button", "aria-pressed": String(choice === id), onclick: () => { choice = id; since = Date.now(); again_now(); } }, label), all = [system, ...Object.keys(systems).filter((x) => x !== system)];
      const names = make("div", { class: "names" }, ...(on_phone ? [pick("this", t.trip_takes.this), pick("phone", t.trip_takes.other)] : [pick("phone", t.trip_takes.phone)]), pick("laptop", t.trip_takes.laptop));
      const get = choice === "this" ? buttons(...stores.map(([name, url], i) => site(url, name, i ? "" : "main"))) : laptop && !on_phone ? buttons(...all.map((x, i) => { const a = site(`https://tailscale.com/download/${x}`, i ? systems[x] : t.trip_get(systems[x]), i ? "" : "main"); if (x === "linux") a.addEventListener("click", () => { also_linux = true; again_now(); }); return a; })) : null;
      const linux = laptop && (on_phone || also_linux) ? make("p", { class: "small soft" }, t.trip_linux, " ", make("code", {}, "sudo tailscale set --accept-routes")) : null;
      return { title: t.trip_take, small: true, tell: [names, steps(choice === "this" ? t.trip_take_this : laptop ? (on_phone ? t.trip_take_there : t.trip_take_laptop) : t.trip_take_phone), get, linux, wait(laptop ? t.trip_waits.laptop : t.trip_waits.phone)],
        stuck: [get], reasons: t.trip_stuck.take(o.account), stuck_title: laptop ? t.trip_stuck_titles.laptop : t.trip_stuck_titles.phone,
        aside: choice === "phone" ? code(o.get, "", "Android, iPhone") : null, beside: !laptop, route: [gadget(laptop ? "laptop" : "phone"), laptop && !on_phone ? make("p", { class: "near small soft" }, t.trip_not_yet) : null] };
    },
    prove: ({ o }, stuck, { d, all }) => {
      const phone = kind_of(d) === "phone", here = on_phone && phone && choice !== "phone", open = here ? buttons(site(`https://${location.host}/`, t.trip_open, "main")) : null;
      const which = all.length > 1 ? make("div", { class: "which-of" }, make("span", { class: "soft" }, t.trip_which), ...all.map((x) => make("button", { type: "button", "aria-pressed": String(x === d), onclick: () => { target = x.id; since = Date.now(); again_now(); } }, x.name))) : null;
      return { title: t.trip_prove, tell: [which, steps(here ? t.trip_prove_here : phone ? t.trip_prove_phone : t.trip_prove_laptop(location.host)), open, wait(phone ? t.trip_waits.in_phone : t.trip_waits.in_laptop), make("p", { class: "small" }, button(phone ? t.trip_no_key.phone : t.trip_no_key.laptop, async () => { no_key = true; again_now(); }, "plain"))],
        stuck: [open], reasons: t.trip_stuck.prove, aside: phone && !here && o.panel ? code(o.panel) : null, beside: true, route: [gadget(kind_of(d), { "data-mine": "" })] };
    },
    no_key: (_, __, { d }) => ({ title: t.trip_unknown(mine_name(d)), tell: [first(t.trip_unknown_why), door ? null : buttons(button(t.trip_make_key, async () => { const mine = visit, l = await k.sure(() => k.call("/api/device/link", {})); if (mine !== visit) return; door = l; again_now(); }, "main")),
      door ? make("p", { class: "small link" }, door.link) : small(t.trip_make_key_why), door ? buttons(button(t.copy, async (b) => { await navigator.clipboard.writeText(door.link); b.textContent = t.copied_one; })) : null, door ? wait(kind_of(d) === "phone" ? t.trip_waits.in_phone : t.trip_waits.in_laptop) : null,
      make("p", { class: "small" }, button(t.trip_has_key, async () => { no_key = false; reached.set(d.id, Infinity); again_now(); }, "plain"))],
      aside: door ? code(door, "", t.trip_door) : null, beside: true, route: [gadget(kind_of(d), { "data-mine": "", "data-broken": "" })] }),
    blind: ({ s }, _, { d }) => ({ title: t.trip_blind, tell: [first(t.trip_blind_why), s.busy ? make("p", { class: "soft" }, t.e_busy) : buttons(button(t.repair, k.want({ do: "repair" }), "main"))], route: [gadget(kind_of(d))] }),
    done: (_, __, { d }) => ({ title: t.trip_done, tell: [first(t.trip_done_why(mine_name(d))), buttons(go("devices", t.trip_end, "main"), button(t.trip_another, async () => { if (sub === "add") { begin(); again_now(); } else location.hash = "devices/add"; }), go("devices/invite", t.trip_invite)), small(t.trip_only_yours)], route: [gadget(kind_of(d), { "data-mine": "" })] }),
  };
  // If it was already skipped, what the server says is the same and nobody else draws it again.
  const skipper = (n, label, kind = "") => button(label, async () => { await k.call("/api/outside/skip", { step: n, skip: true }); if (n === 4) later = true; if (n > 4) { location.hash = "devices"; return k.refresh(); } await k.refresh(); again_now(); }, kind);
  const shut = () => button(t.gate_shut, async () => { if (await k.close()) location.hash = "devices"; }, "plain");

  // ---- The page of a step
  // The sea, with a buoy for each step. The ones that were passed have their light on.
  function route(n, things = []) {
    const mark = (props, i) => { const e = make("i", { "aria-hidden": "true", ...props }); e.style.setProperty("--i", i); return e; };
    return [make("div", { class: `route${n ? "" : " whole"}` }, ...(n === null ? [] : Array.from({ length: 6 }, (_, i) => (i + 1 === n ? null : mark({ "data-buoy": "", "data-lit": !n || i + 1 < n }, i)))), n === null ? null : mark({ "data-boat": "" }, (n || 7) - 1), ...things), make("div", { class: "water", "data-sea": "", "data-stars": "" })];
  }
  function draw_step() {
    const now = where();
    if (now.at === "unsure" && drawn) return;
    const key = `${now.at} ${now.d?.id ?? ""}`, changed = key !== drawn;
    if (changed) { since = Date.now(); if (now.at !== "no_key") door = null; }
    if (now.at === "account" && f.o.link && asked !== f.o.link) {
      // By itself when it can. If the passkey is needed, the button asks for it.
      const of = asked = f.o.link, mine = visit;
      k.call("/api/outside/link", {}).then((l) => { if (mine === visit) { link = { of, ...l }; again_now(); } }, () => again_now());
    }
    if (link && link.of !== f.o?.link) link = null;
    const waits = ["account", "leave", "lasting", "take", "prove"].includes(now.at), stuck = waits && Date.now() - since > 119000 && !(now.at === "account" && (!f.o.link || f.o.internet === false));
    // Nobody is looking at it any more: the code goes, and it is asked for again.
    if (stuck && now.at === "account") link = null;
    clearTimeout(clock);
    if (waits && !stuck) clock = setTimeout(again, 120500 - (Date.now() - since));
    let parts;
    if (now.at === "else" || now.at === "unsure") parts = [make("div", { class: "tell" }, ...(now.at === "unsure" ? [make("h1", {}, t.gate_doing), make("progress")] : k.scene(f).top.filter(Boolean))), ...route(null)];
    else {
      const p = says[now.at](f, stuck, now), n = now.n ?? 0;
      const title = stuck ? p.stuck_title ?? t.trip_stuck_titles[now.at] : p.title;
      const told_now = stuck ? [first(t.trip_stuck_why), steps(p.reasons ?? t.trip_stuck[now.at]), ...p.stuck, make("p", { class: "small" }, button(t.trip_steps_again, async () => { since = Date.now(); again_now(); }, "plain"))] : p.tell;
      const links = [n === 1 && now.at === "need" ? word("devices", t.trip_not_now) : now.at === "done" ? null : word("devices", t.trip_later), n > 4 ? skipper(n, t.trip_skip, "plain") : null, now.at === "need" || f.s.busy ? null : shut()];
      parts = [make("div", { class: "way-of" }, make("p", {}, make("span", { class: "long" }, t.trip), " ", n > 1 ? make("span", {}, make("span", { class: "short" }, `${t.trip_step} `), make("b", {}, t.trip_of(n))) : null), make("nav", { "aria-label": t.trip }, ...links.filter(Boolean))),
        f.gone ? make("p", { class: "bad", role: "alert" }, `${t.net} `, button(t.net_again, k.refresh, "plain")) : null,
        make("div", { class: `both-of${p.beside ? " beside" : ""}`, "data-kind": now.d ? kind_of(now.d) : choice === "laptop" ? "laptop" : "phone" }, make("div", { class: "tell" }, make("h1", { class: p.small && !stuck ? "asks-of" : "" }, title), ...told_now), p.aside ? make("div", { class: "aside" }, p.aside) : null), ...route(now.at === "done" ? 0 : n, p.route)];
    }
    box.dataset.at = now.at;
    for (const e of parts.flatMap((p) => (p ? [...p.querySelectorAll?.(".tell > *, .aside > *") ?? []] : []))) e.dataset.room = "";
    k.redraw(box, parts);
    if (changed && drawn && !box.hidden) { scrollTo(0, 0); k.head(box); }
    drawn = key;
  }

  // ---- Inviting somebody. What is pasted is seen by nobody else: it goes in the message, and with the page
  const pasted = make("input", { autocomplete: "off", spellcheck: "false", inputmode: "url", placeholder: "https://login.tailscale.com/…", "aria-label": t.invite_steps[1] });
  const letter = make("textarea", { rows: 11, spellcheck: "false", "aria-label": t.invite_letter }), wrong = make("p", { class: "bad", role: "alert" }), many = make("p", { class: "small soft" });
  let in_letter = t.invite_blank;
  // The link of step 2 is of the same site, and gives the server away: it is never sent to anybody.
  const real = () => {
    const m = /^(?:https:\/\/)?(login\.tailscale\.com\/\S+)$/i.exec(pasted.value.trim());
    if (!m) return null;
    try { return /^\/+((a|login)(\/|$)|$)/i.test(decodeURIComponent(new URL(`https://${m[1]}`).pathname)) ? null : `https://${m[1]}`; } catch { return null; }
  };
  pasted.addEventListener("input", () => {
    const l = real() ?? t.invite_blank;
    wrong.textContent = "";
    // Also in what somebody has written of their own.
    if (letter.value.includes(in_letter)) letter.value = letter.value.replace(in_letter, () => l);
    in_letter = l;
  });
  pasted.addEventListener("change", () => { if (pasted.value.trim() && !real()) wrong.textContent = t.invite_wrong; });
  const ready = () => { if (real()) return true; wrong.textContent = t.invite_first; pasted.focus(); return false; };
  const send = [button(t.invite_copy, async (b) => { if (!ready()) return; await navigator.clipboard.writeText(letter.value); b.textContent = t.copied_one; setTimeout(() => { b.textContent = t.invite_copy; }, 4000); }, "main"),
    on_phone && navigator.share ? button(t.invite_share, async () => { if (ready()) await navigator.share({ text: letter.value }).catch((e) => { if (e.name !== "AbortError") throw e; }); }) : null];
  const forget = () => { pasted.value = wrong.textContent = ""; in_letter = t.invite_blank; letter.value = t.invite_text(t.invite_blank); };
  forget();
  function draw_invite() {
    const o = f.o, open = o?.stage === "ready" && o.who && !o.who.damaged, key = `invite ${!!open}`;
    if (open) { const n = Math.max(1, o.who.people.filter((p) => p.login && !p.tagged).length); many.textContent = `${t.invite_then} ${t.invite_many(n)}`; }
    if (key === drawn) return;
    drawn = key;
    box.dataset.at = "invite";
    const back = make("div", { class: "way-of" }, make("p", {}, word("devices", `‹ ${t.at.devices}`)));
    if (!open) return box.replaceChildren(back, make("div", { class: "tell" }, make("h1", {}, t.invite_title), first(t.invite_before), buttons(go("devices/away", t.trip_go_on, "main"))), ...route(null));
    const [one, two] = t.invite_steps, list = steps(["", two]);
    list.firstChild.append(`${one} `, make("a", { href: o.invite, target: "_blank", rel: "noreferrer" }, t.away_open));
    box.replaceChildren(back, make("div", { class: "both-of" }, make("div", { class: "tell" }, make("h1", {}, t.invite_title), list, pasted, wrong, many),
      make("div", { class: "aside" }, make("p", { class: "small soft" }, t.invite_letter), make("div", { class: "roll", "data-roll": "" }, letter), buttons(...send))), ...route(null));
    for (const e of box.querySelectorAll(".tell > *, .aside > p")) e.dataset.room = "";
  }

  const again_now = () => { if (f && sub) (sub === "invite" ? draw_invite : draw_step)(); };
  const again = () => { if (!box.hidden) again_now(); };
  function begin() { target = null; before = sub === "add" ? new Set(own_of(f?.o).map((d) => d.id)) : null; unaware = !!before && !f?.o?.who; door = null; no_key = later = tried = false; }
  let next = null;
  return {
    box,
    // The one of the list that has never got in from outside.
    prove(id) { next = id; location.hash = "devices/away"; },
    at(to) {
      const mine = ["away", "add", "invite"].includes(to) ? to : "";
      box.hidden = !mine;
      if (mine === sub) return again_now();
      if (sub === "invite") forget();
      // Whoever opens that link keeps the server: it does not stay in the page, not even hidden. What
      // was asked for and comes now is not kept either.
      visit++;
      link = asked = null;
      box.replaceChildren();
      drawn = "";
      sub = mine;
      begin();
      if (next && mine === "away") target = next;
      next = null;
      again_now();
    },
    draw(facts) {
      f = facts;
      // Closed: in the next tunnel every device is new.
      if (!f.o) { later = tried = unaware = false; if (before) before = new Set(); }
      // Without the devices nobody knows which one is new. Once known, a moment without them changes nothing.
      if (unaware && f.o.who) begin();
      again();
    },
  };
}
