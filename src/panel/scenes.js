// What each section says in the Modern look: a heading over the drawing, and a list below it, each
// name under its island or its boat (docs/specs/panel-design.md). It draws and keeps nothing: what is
// known comes in, and what a button does is given by who calls (`k`).
import { libraries } from "/library.js";
import { kind_of } from "/away.js";
import { lang, t } from "/words.js";

export const films = ["seerr", "radarr", "sonarr", "prowlarr", "qbittorrent", "bazarr", "jellyfin"];
// The two that Odiseus shows by itself.
export const own = { immich: "photos", opencloud: "files" };
export const packages = { multimedia: "cinema", photos: "immich", files: "opencloud", music: "navidrome", audiobooks: "audiobookshelf", recipes: "mealie" };
// In the order in which they are asked the first time.
export const firsts = ["photos", "multimedia", "files"];

export const purpose = (app) => t.roles[app] ?? `${app.charAt(0).toUpperCase()}${app.slice(1)}`;
// Whoever comes with an address of mail is called by its first part.
export const nick = (login) => { const n = login.split("@")[0].split(/[.+_\d-]/)[0] || login; return n.charAt(0).toLocaleUpperCase() + n.slice(1); };
// Without a name yet, what is known is how the device is called, and anybody can call theirs "Ana".
export const who = (p, inside = false) => {
  if (p.named !== false) return nick(p.login);
  // The one that opens when it is chosen.
  const said = t.a_device((p.devices.find((d) => !d.blocked) ?? p.devices[0]).name);
  return inside ? small_first(said) : said;
};
export const all_of = (names) => new Intl.ListFormat(lang, { type: "conjunction" }).format(names);

export const ago = (at) => {
  const min = Math.max(0, Math.round((Date.now() / 1000 - at) / 60)), f = new Intl.RelativeTimeFormat(lang, { numeric: "always" });
  return min < 1 ? t.just_now : min < 60 ? f.format(-min, "minute") : min < 1440 ? f.format(-Math.round(min / 60), "hour") : f.format(-Math.round(min / 1440), "day");
};
// "Today, 4:02", "Tuesday, 4:02" and, a week later, its date.
export function when(at) {
  const d = new Date(at * 1000), midnight = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()), days = Math.round((midnight(new Date()) - midnight(d)) / 864e5);
  const day = days < 2 ? new Intl.RelativeTimeFormat(lang, { numeric: "auto" }).format(-days, "day") : d.toLocaleDateString(lang, days < 7 ? { weekday: "long" } : { day: "numeric", month: "short" });
  return `${day.charAt(0).toLocaleUpperCase()}${day.slice(1)}, ${d.toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" })}`;
}

// A month keeps its capital in English: "Sep 12".
const small_first = (s) => /^[A-Z][a-z]{2} \d/.test(s) ? s : s.charAt(0).toLocaleLowerCase() + s.slice(1);

import { pending } from "/language.js";

export function scenes(k) {
  const { make, button, role } = k;
  // What was chosen on the plan, kept while the page is drawn again.
  const in_copies = {};
  const site = (url, label, kind = "") => make("a", { class: `button ${kind}`, href: url, target: "_blank", rel: "noreferrer" }, label);
  // An app opens in another tab, so the panel stays where it was.
  const link = (to, label, kind = "") => (to.startsWith("http") ? site(to, label, kind) : make("a", { class: `button ${kind}`, href: `#${to}` }, label));
  // Who does not know yet what an app will ask for sees it first (docs/specs/first-entry.md).
  const go_in = (a, kind) => a === "jellyfin" && k.entry.viewer ? button(t.app_open, k.entry.open_viewer, kind)
    : link(own[a] ?? (k.entry.known(a) ? k.apps.get(a) : `services/enter-${a}`), t.app_open, kind);
  const word = (to, label) => make("a", { href: `#${to}` }, label);
  const title = (text, why, kind) => [make("h1", { class: kind }, text), why ? make("p", { class: "first" }, why) : null];
  const buttons = (...all) => (all.some(Boolean) ? make("div", { class: "buttons" }, ...all.filter(Boolean)) : null);
  const small = (...all) => make("p", { class: "small soft" }, ...all);
  const row = (name, why, end) => make("li", {}, make("div", {}, make("b", {}, name), why ? make("span", {}, why) : null), end);
  const rows = (...all) => make("ul", { class: "list" }, ...all.filter(Boolean));
  const steps = (all) => make("ol", { class: "steps" }, ...all.map((x) => make("li", {}, x)));
  const going = (text, step) => [make("p", { class: "load" }, text), step ? make("progress", { max: step.of, value: step.at - 1 }) : make("progress")];
  const details = (name, ...inside) => make("details", {}, make("summary", {}, name), ...inside);
  const at_step = (s) => `${t.step_of(s.at, s.of)}${s.about ? `: ${s.about}` : ""}`;

  // Classic: a table with a heading in each column, and a state with its mark.
  const mark = (kind, text) => make("span", { class: `state ${kind}` }, text);
  const sheet = (heads, all) => make("section", { class: "sheet" }, make("table", {}, heads ? make("thead", {}, make("tr", {}, ...heads.map((h) => make("th", {}, h)))) : null,
    make("tbody", {}, ...all.map(([name, small, state, end]) => make("tr", {}, make("td", {}, make("b", {}, name), small ? make("small", {}, small) : null), state === undefined ? null : make("td", {}, state), make("td", { class: "do" }, end))))));

  // Below: a name under each island.
  const islands = (f) => make("ul", { class: `under${f.group ? " many" : ""}` }, ...f.islands.map((i) => make("li", { "data-id": i.id, class: i.wrong ? "wrong" : i.off ? "off" : "" },
    make("button", { type: "button", "aria-expanded": String(f.picked === i.id), onclick: () => k.touch(i.id) }, make("b", {}, i.name), make("span", {}, i.wrong ? t.isle_wrong : i.updating ? t.isle_updating : i.off ? t.isle_off : i.parts_off ? t.isle_parts(i.parts_off) : t.fors[i.id])))));

  // Somebody else with nothing chosen comes in to nothing.
  const opens = (p) => p.mine || p.apps.some((a) => k.apps.has(a));

  function home(f) {
    const { s, bad, first, waits } = f, top = [], foot = [];
    if (f.gone) top.push(...title(t.net, t.net_why), buttons(button(t.net_again, k.refresh, "main")));
    else if (s.busy) {
      top.push(...title(f.doing.name, f.doing.why));
      top.push(...going(f.doing.step ? at_step(f.doing.step) : t.looking_now, f.doing.step));
    } else if (f.back_failed) top.push(...title(t.back_not, t.back_not_why, "warn"), buttons(link("add/back", t.back_retry, "main")));
    else if (first) {
      const mends = bad.some((m) => m.action.do === "repair"), decides = bad.some((m) => m.action.do === "decide");
      top.push(...title(first.kind === "stopped" && !k.classic && t.stopped[first.about] ? t.stopped[first.about] : t.heads[first.kind] ? t.heads[first.kind](f.name_of(first.about)) : t.heads.unknown(), mends && !decides ? t.mend_why : t.head_whys[first.kind] ?? (t.kinds[first.kind] ?? t.kinds.unknown)[1], "warn"));
      if (mends && decides) top.push(make("p", {}, t.decide_first));
      const app = k.apps.has(f.owner(first.about)) ? f.owner(first.about) : null;
      top.push(buttons(mends && !decides && button(t.repair, k.want({ do: "repair" }), "main"), ["save", "kept", "copies"].includes(first.kind) && link("backups", t.go_backups, "main"), first.kind === "outside" && link("devices", t.go_devices, "main"), app && button(t.see_what, () => k.show(app)), ["disk", "space", "port"].includes(first.kind) && button(t.look, k.want({ do: "look" }), "main")));
      if (waits.length) top.push(make("p", { class: "also" }, t.also_waits(who(waits[0], true)), " ", word("devices", t.waits_see)));
    } else if (!f.report) top.push(...title(s.looked ? t.unsure_now : t.never, s.looked ? t.unsure_why(ago(s.looked)) : "", "warn"), buttons(button(t.look, k.want({ do: "look" }), "main")));
    else if (!k.apps.size) top.push(...title(t.empty, t.empty_why), buttons(link("add", t.empty_go, "main")));
    else if (s.work?.order.do === "prepare" && s.work.state === "done" && s.work.recent) {
      const photo = k.apps.has("immich");
      top.push(...title(t.first_done, photo ? t.first_photo : t.first_see), buttons(link(photo ? "photos" : "services", photo ? t.first_photo_go : t.first_see_go, "main")));
    } else if (waits.length) top.push(...title(t.wants_in(who(waits[0])), waits[0].named === false ? t.whose : t.wants_in_why), buttons(button(t.wants_in_go, () => k.person(waits[0]), "main")));
    else {
      const off = [...k.apps.keys()].filter((a) => f.state(a) === "off");
      top.push(...title(t.fine_now, f.todo.length ? t.fine_todo : off.length ? t.fine_off(all_of(off.map(role))) : t.nothing_to_do, "good"));
    }
    if (f.failed) top.push(make("p", { class: "bad" }, f.failed));
    const seen = !f.gone && !s.busy && s.looked && f.report && k.apps.size && small(`${t.looked_ago(ago(s.looked))} `, button(t.look, k.want({ do: "look" }), "plain")), more = f.said && details(t.details, make("pre", {}, f.said));
    if (seen || more) top.push(make("div", { class: "tail" }, seen || null, more || null));
    if (!k.apps.size || f.gone) return { top, foot };

    // All that is wrong, when it is more than what the heading says.
    if (bad.length > 1 || (first && !["repair", "words"].includes(first.action.do))) foot.push(make("ul", { class: "matters" }, ...bad.map(k.matter)));
    const open = ["jellyfin", "seerr", "immich", "opencloud", "navidrome", "audiobookshelf", "mealie"].filter((a) => k.apps.has(a)).map((a) => {
      const state = f.state(a);
      return row(role(a), t.opens[a], state === "wrong" ? make("i", {}, t.not_answering) : state === "off" ? make("i", {}, t.isle_off) : go_in(a));
    });
    const b = s.backup, ideas = [];
    for (const [name, why, end] of f.todo) ideas.push(make("li", {}, make("b", {}, name), make("span", {}, why), end));
    if (k.classic && waits.length && !bad.length) ideas.unshift(make("li", {}, make("b", { class: "bad" }, t.waits(who(waits[0]))), make("span", {}, t.waits_why), button(t.boat_choose, () => k.person(waits[0]))));
    const part = (name, head, ...inside) => make("section", { "data-part": name }, make("h2", {}, head), ...inside);
    const outside = s.outside?.stage === "ready", inside = f.boats.filter(({ d, p }) => !d.blocked && opens(p)).length;
    const parts = [
      k.classic ? part("services", t.at.services, word("services", t.see_all), lines(f, false)) : part("services", t.app_open, rows(...open)),
      part("copy", t.last_backup, ...(!b?.key || !b.last ? [make("p", {}, b?.key ? t.copies_first : t.copy_none), buttons(link("backups", b?.key ? t.go_backups : t.copy_begin))]
        : [make("p", { class: "grand" }, when(b.last.at)), make("p", { class: "soft" }, b.problem && !s.busy ? t.copies_problem : t.copy_has(b.photos?.last && !b.photos.problem && !b.photos.damaged, b.own_disk)), buttons(link("backups", t.go_backups))])),
      part(f.must ? "must" : "away", k.classic ? t.notices_now : t.ideas, ideas.length ? make("ul", { class: "ideas" }, ...ideas) : make("p", { class: "soft" }, t.ideas_none)),
    ];
    if (k.classic) parts.splice(1, 2, parts[2], parts[1], part("gate", t.gate_part, make("p", { class: "grand" }, outside ? t.gate_on : !s.outside || s.outside.stage === "stopped" ? t.gate_off : s.outside.stage === "offline" ? t.no_tunnel : t.away_half), make("p", { class: "soft" }, outside ? (s.outside.who ? t.gate_count(inside) : "") : t.gate_closed), buttons(outside ? link("devices", t.gate_run) : link("devices/away", t.away_look))));
    foot.push(make("div", { class: "three" }, ...parts));
    return { top, foot };
  }

  // For who knows the name of each program: all of them, one under another.
  const state_of = (f, a) => { const now = f.turning && f.turned.order.app === a ? "waiting" : f.state(a); return make("span", { class: `state ${now ?? "unknown"}` }, now === "waiting" && f.turning ? t.working : now ? t.states[now] : t.not_known); };
  const lines = (f, more) => make("table", {}, more ? make("thead", {}, make("tr", {}, make("th", {}, t.col_app), make("th", {}, t.col_state), make("th", {}))) : null, make("tbody", {}, ...[...k.apps.keys()].map((a) => make("tr", { "data-id": a, "data-find": more ? plain(`${role(a)} ${k.capital(a)} ${purpose(a)} ${t.fors[a] ?? ""}`) : null, class: f.picked === a ? "picked" : "" },
    make("td", {}, make("button", { type: "button", class: "name", onclick: () => (more ? k.touch(a) : k.show(a)) }, role(a)), more ? make("small", {}, `${purpose(a)}. ${t.fors[a] ?? ""}`) : null), make("td", {}, state_of(f, a)),
    more ? make("td", { class: "do" }, f.gone || f.turning ? null : f.state(a) === "off" ? (f.s.busy ? null : button(t.app_on, k.want({ do: "start", app: a }))) : f.state(a) === "wrong" ? null : go_in(a)) : null))));
  let sought = "";
  const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const sift = (box) => { for (const e of box.querySelectorAll("tr[data-find]")) e.hidden = !e.dataset.find.includes(plain(sought.trim())); return box; };
  const seek = () => make("input", { type: "search", class: "sift", placeholder: t.sift, "aria-label": t.sift, value: sought, oninput: (e) => { sought = e.target.value; sift(document.querySelector(".at.services")); } });
  const table = (f) => make("div", { class: `pair${f.picked ? " open" : ""}` }, make("section", { class: "sheet" }, (f.sub === "password" ? (box) => box : sift)(lines(f, true))), f.picked ? card(f) : null);

  // One service, without leaving the others.
  function card(f) {
    const a = f.picked, state = f.state(a), off = state === "off", wrong = f.bad.filter((m) => f.owner(m.about) === a), needs = f.uses(a).filter((x) => k.apps.has(x)).map(role), needed = (f.s.users[a] ?? []).map(role), url = k.apps.get(a);
    const turning = f.turned?.order.app === a ? f.turned : null, now = turning && f.s.busy && turning.state === "running", asks = f.asks_off === a;
    const how = now ? "" : wrong.length ? t.now_wrong : f.gone || !state ? t.now_unknown : off ? t.now_off : state === "right" ? t.now_fine : `${t.states[state]}.`;
    const box = [make("h2", { class: "name" }, role(a)), make("p", {}, `${t.fors[a] ?? ""}. ${how}`)];
    if (now) box.push(...going(t.turned[turning.order.do][0](role(a))));
    else if (asks) box.push(make("p", {}, make("b", {}, t.off_ask), ` ${needed.length ? t.off_needed(all_of(needed), needed.length) : t.off_alone} ${t.off_keeps}`),
      buttons(button(t.off_yes, async () => { await k.want({ do: "stop", app: a })(); }, "main"), button(t.cancel, () => k.ask_off(null))));
    else {
      box.push(buttons(wrong.some((m) => m.action.do === "repair") && button(t.repair, k.want({ do: "repair" }), "main"),
        !off && !wrong.length && !f.gone && go_in(a, "main"),
        ...Object.entries(libraries).map(([x, app]) => a === app && !f.gone && link(`services/${x}`, t.lib[x].add)),
        a === "jellyfin" && !off && !f.gone && make("a", { class: "button", href: "/look" }, t.player_look),
        !f.s.busy && !f.gone && (off ? button(t.app_on, k.want({ do: "start", app: a }), "main") : button(t.app_off, () => k.ask_off(a))), button(t.close, () => k.touch(a))));
      if (turning && turning.state !== "running" && turning.state !== "done") box.push(make("p", { class: "bad" }, t.turned[turning.order.do][2](role(a))), details(t.details, make("pre", {}, turning.said)));
      const decide = wrong.filter((m) => m.action.do !== "repair");
      if (decide.length) box.push(make("ul", { class: "matters" }, ...decide.map(k.matter)));
      box.push(make("p", { class: "soft" }, needs.length || needed.length ? [needs.length && t.works_with(all_of(needs)), needed.length && t.needed_by(all_of(needed), needed.length)].filter(Boolean).join(" ") : t.works_alone));
      if (!own[a] && !off && (a === "jellyfin" || k.entry.known(a))) box.push(buttons(link(`services/enter-${a}`, t.enter_how)));
      if (own[a]) box.push(buttons(link("mine/phone", t.to_phone)));
      // What it is for comes first, and then what it is called in the shop (small-catalog, R2).
      else if (k.stores[a]) box.push(details(t.to_phone, make("p", {}, t.phone_app[a]),
        buttons(...k.stores[a].map(([name, to]) => site(to, name)), button(t.copy_url, async (b) => { await navigator.clipboard.writeText(url); b.textContent = t.copied_url; }))));
      box.push(details(t.experts, make("p", { class: "soft" }, t.experts_why(k.capital(a)), " ", make("a", { href: url, target: "_blank", rel: "noreferrer" }, url))));
    }
    return make("div", { class: "card solid" }, ...box.filter(Boolean));
  }
  // The ways to the language of the films, where there are films.
  const tongue_links = ({ s }) => (s.language ? [link("services/language", t.tongue.open), pending(s).length ? link("services/other", t.tongue.count(pending(s).length)) : null] : []);
  // What was removed and is still there.
  const taken = (s) => (s.removed?.length ? link("services/data", t.rm.see_data) : null);
  function services(f) {
    const { s } = f;
    // Told of every screen, so that nothing stays ticked or written on the way out.
    k.removing.at(f.sub);
    if (k.removing.owns(f.sub)) return k.removing.scene(f);
    if (f.sign) return k.tongue.scene(f);
    if (f.down) return k.downloads.scene(f);
    if (f.sub === "others") return k.theirs.scene();
    if (f.sub === "video") return k.videos.scene();
    if (Object.hasOwn(libraries, f.sub) && k.library.has(f.sub)) return k.library.scene(f.sub);
    if (!k.apps.size) return { top: [...title(t.isles_none, t.isles_none_why), buttons(link("add", t.at.add, "main"), taken(s), k.theirs.link(), s.video?.added && k.videos.link())], foot: [] };
    const foot = [k.classic ? table(f) : islands(f)];
    if (f.sub === "player-name" && k.entry.viewer && !f.gone && !["off", "wrong"].includes(f.state("jellyfin"))) {
      const notes = t.viewer_notes.map(([heading, why]) => make("section", {}, make("h2", {}, heading), make("p", {}, why)));
      return { top: [make("p", { class: "soft" }, role("jellyfin")), ...k.entry.first_viewer()], foot: [make("div", { class: "three" }, ...notes)] };
    }
    // Off or broken, the card says it instead.
    if (f.entering && !f.gone && !["off", "wrong"].includes(f.state(f.entering))) return { top: k.entry.sheet(f.entering), foot: [k.classic ? table({ ...f, picked: null }) : islands(f)] };
    if (f.sub === "password") return { top: [...title(t.pass_title, t.pass_why), k.secret.box, buttons(k.secret.show, link("services", t.back))], foot };
    if (f.picked && !k.classic) return { top: [card(f)], foot };
    if (f.group && !k.classic) return { top: [...title(t.films_in, t.films_in_why), buttons(...tongue_links(f), link("services", t.films_out))], foot };
    const top = k.classic ? [make("div", { class: "head" }, make("h1", {}, t.at.services), link("add", t.at.add, f.picked ? "" : "main"))] : [...title(t.isles, t.isles_why)];
    if (s.downloads) top.push(make("p", { class: s.downloads.protected ? "soft" : "bad" }, make("a", { href: "#services/downloads" }, t.downloads_now(s.downloads))));
    top.push(buttons(k.classic && seek(), button(t.pass_all, k.password), ...(k.classic ? tongue_links(f) : []), ...Object.keys(libraries).map((x) => k.library.has(x) && link(`services/${x}`, t.lib[x].add)), ...f.packs.map((p) => button(t.update_some(p.apps.length, f.packs.length > 1 ? t.packages[p.name].short : ""), k.update(p.name))), s.busy ? null : link("services/quit", t.rm.quit_some), taken(s), k.theirs.link(), s.video?.added && k.videos.link()));
    if (s.busy) top.push(...going(f.doing.step ? `${f.doing.name} ${at_step(f.doing.step)}` : f.doing.name, f.doing.step));
    if (f.report?.manual.length && !s.busy) top.push(details(t.yours, make("p", { class: "soft" }, t.yours_why), rows(...f.report.manual.map((id) => row(id, "", button(t.release, k.want({ do: "release", id })))))));
    return { top, foot };
  }

  // The first time: all that is chosen is prepared at once, and the page can be closed.
  function first(f) {
    const { s, keep, preparing } = f, on = (id) => (keep ?? preparing.order.packages).includes(id);
    const end = (id) => {
      if (preparing) return !on(id) ? make("i") : !s.offers.includes(id) ? make("i", {}, t.first_ready) : make("i", { class: f.at_now === id ? "load" : "" }, f.at_now === id ? t.first_now : t.first_wait);
      if (!s.choices.some((c) => c.includes(id))) return make("i", {}, t.first_no);
      return make("button", { type: "button", class: "take", "aria-pressed": String(on(id)), "aria-label": t.firsts[id][0], onclick: () => k.keep(id) });
    };
    const foot = [make("ul", { class: "offers asked" }, ...firsts.map((id) => make("li", { "data-id": id, class: on(id) ? "" : "no" }, make("b", {}, t.firsts[id][0]), make("span", {}, t.firsts[id][1]), end(id))))];
    if (preparing) return { top: [...title(t.first_doing, t.close_ok), ...going(preparing.step ? `${f.at_now ? `${t.firsts[f.at_now][0]}. ` : ""}${at_step({ ...preparing.step, about: "" })}` : t.adding_now, preparing.step)], foot };
    const most = Math.max(...s.choices.map((c) => c.length));
    return { top: [...title(t.first_what, t.first_fits[most - 1]), s.without_faces && on("photos") && on("multimedia") ? make("p", { class: "soft" }, t.no_faces) : null, buttons(button(t.first_go, k.want({ do: "prepare", packages: keep }), "main"), taken(s))],
      foot: [...foot, make("p", { class: "small soft others" }, make("button", { type: "button", class: "plain", onclick: k.one_by_one(true) }, t.first_disk), word("add/back", t.had_before))] };
  }
  // If what it will keep goes in the second copy, and if there is room for it (small-catalog, R14).
  function second_copy(plan) {
    const name = plan.package, on = in_copies[name] ?? true, free = plan.second_copy.free;
    const said = () => (box.checked ? (free == null ? t.second_later : t.second_room(k.size(free))) : t.second_none);
    const note = make("small", { class: "soft" });
    const box = make("input", { type: "checkbox", checked: on, onchange: () => { in_copies[name] = box.checked; note.textContent = said(); } });
    note.textContent = said();
    return make("div", { class: "field-of" }, make("label", {}, box, t.second_keep), note);
  }
  // The dotted island rises out of the water.
  function add(f) {
    if (f.keep || f.preparing) return first(f);
    const { s, plan } = f, here = k.apps.size > 0, going_on = s.busy && s.work?.order.do === "install" ? s.work : null;
    const cat = k.classic ? sheet(null, Object.keys(packages).map((name) => {
      const tight = s.tight?.[name], mine = going_on?.order.package === name;
      return [t.packages[name].short, t.packages[name].what, undefined, mine ? mark("waiting", t.adding_now) : !f.offers.includes(name) ? mark("right", t.is_in) : tight ? mark("off", t.tight_short(tight)) : s.busy ? null : button(t.at.add, k.plan(name))];
    }).concat([[t.video.title, t.video.island, undefined, s.video?.added ? mark("right", t.is_in) : link("services/video", t.at.add)]])) : make("ul", { class: "offers" }, ...Object.keys(packages).map((name) => {
      const have = !f.offers.includes(name), tight = s.tight?.[name], mine = going_on?.order.package === name;
      return make("li", { "data-id": name, class: tight ? "no" : "" }, make("b", {}, t.packages[name].short), make("span", {}, t.packages[name].what),
        mine ? make("i", { class: "load" }, t.adding_now) : have ? link(name === "multimedia" ? "services/films" : name === "photos" || name === "files" ? "mine" : "services", t.have) : tight ? make("i", {}, t.tight_short(tight)) : s.busy ? null : button(t.at.add, k.plan(name)));
    }), make("li", { "data-id": "video" }, make("b", {}, t.video.title), make("span", {}, t.video.island), link("services/video", s.video?.added ? t.have : t.at.add)));
    if (going_on) return { top: [...title(t.adding(t.packages[going_on.order.package].short), t.close_ok), ...going(going_on.step ? at_step({ ...going_on.step, about: "" }) : t.adding_now, going_on.step)], foot: [cat] };
    if (plan) {
      const about = t.packages[plan.package], mine = plan.apps.filter((a) => !t.parts[a]), tight = plan.free < plan.needed, stop = plan.problems.length > 0, first = !here;
      const pick = make("select", { onchange: () => k.run(pick, k.plan(plan.package, pick.value || null)) }, make("option", { value: "" }, `${t.own_disk} (${k.size(plan.free)} ${t.will_free})`),
        ...plan.disks.map((d) => make("option", { value: d.path, selected: d.path === plan.folder }, `${d.path} (${k.size(d.free)} ${t.will_free})`)));
      if (first && plan.disks.some((d) => d.path === plan.folder)) pick.options[0].textContent = t.own_disk;
      return { quiet: true, top: [...title(`${about.short}.`, t.plan_why),
        rows(row(t.plan_put(all_of(mine.map(role))), mine.length > 1 ? t.plan_many(mine.length) : here ? t.plan_one : ""), row(t.plan_time, plan.docker ? (here ? t.plan_keeps : "") : t.will_docker), plan.memory ? row(t.plan_memory(plan.memory >= 1000 ? `${(plan.memory / 1000).toLocaleString(lang, { maximumFractionDigits: 1 })} GB` : `${plan.memory} MB`), t.plan_memory_why) : null, first && plan.disks.length ? null : row(`${about.where} ${plan.folder}`, `${k.size(plan.free)} ${t.will_free}. ${first ? t.where_fixed : ""}`)),
        first && plan.disks.length ? make("label", { class: "field-of" }, about.ask, pick, make("small", { class: "soft" }, t.where_fixed)) : null,
        plan.without_faces ? make("p", { class: "soft" }, t.no_faces) : null,
        tight ? make("p", { class: "bad" }, t.no_space(k.size(plan.free), k.size(plan.needed))) : stop ? make("p", { class: "bad" }, t.prevented) : null,
        stop && !tight ? make("ul", { class: "said" }, ...plan.problems.map((x) => make("li", {}, x))) : null,
        !stop && plan.second_copy ? second_copy(plan) : null,
        buttons(!stop && button(t.confirm, () => k.want({ do: "install", package: plan.package, disk: first && plan.disks.some((d) => d.path === plan.folder) ? plan.folder : null, copies: plan.second_copy ? in_copies[plan.package] ?? true : null })(), "main"), button(t.cancel, k.unplan))], foot: [cat] };
    }
    const none = !f.offers.length, tight = !none && f.offers.every((n) => s.tight?.[n]);
    return { top: [...title(!here ? t.start_what : tight ? t.tight_all : t.add_new, !here ? t.start_what_why : tight ? t.tight_all_why : none ? t.add_all : t.add_new_how),
      s.busy ? make("p", { class: "soft" }, t.e_busy) : null, !here ? buttons(link("add/back", t.had_before), s.choices?.length ? button(t.first_all, k.one_by_one(false)) : null, taken(s)) : null], foot: [cat] };
  }

  // Who comes in from outside: each device by its name, and the one that is chosen, drawn.
  const water = () => make("div", { class: "water", "data-sea": "", "data-stars": "" });
  function devices(f) {
    const { s, o, sub } = f, off = !s.busy && button(t.gate_shut, k.close);
    if (!k.apps.size) return { top: [...title(t.gate_closed, t.first_add), buttons(link("add", t.at.add, "main"))], foot: [] };
    if (f.opening || ["asking", "signin", "approve"].includes(o?.stage)) return { quiet: true, top: [...title(f.opening ? t.gate_doing : t.away_half, f.opening ? t.trip_opening : t.away_half_why), buttons(link("devices/away", t.trip_go_on, "main"), off)], foot: [] };
    const note = s.busy && (!o || o.stage === "stopped") ? make("p", { class: "soft" }, t.e_busy) : null;
    if (!o) return { top: [...title(t.gate_closed, t.gate_closed_why), note ?? buttons(link("devices/away", t.away_look, "main"))], foot: [] };
    if (o.stage !== "ready") return { quiet: true, top: [...title(o.stage === "offline" ? t.no_tunnel : t.away_stopped, o.stage === "offline" ? t.no_tunnel_why : t.gate_closed_why, "warn"), note ?? buttons(o.stage !== "offline" && button(t.away_on, k.want({ do: "outside", on: true }), "main"), off)], foot: [] };
    if (!o.who) return { top: [...title(t.who, t.who_why), make("progress"), buttons(off)], foot: [] };
    if (o.who.damaged) return { quiet: true, top: [...title(t.who_nobody_in, t.who_damaged, "warn"), buttons(button(t.who_over, async () => { if (confirm(t.who_over_sure)) await k.tell({ what: "startover" }); }, "main"), off)], foot: [] };
    // Of one's own, what matters is if it has got in from outside; of the others, if they wait for a yes.
    const waits = new Set(f.waits), asks = ({ d, p }) => waits.has(p) && !d.blocked, never = ({ d, p }) => p.mine && !d.blocked && !d.entered && o.sees !== false;
    const seen = (d) => (d.online ? t.who_now : d.seen ? small_first(when(d.seen)) : "");
    const state = (b) => (b.d.blocked ? t.who_blocked : asks(b) ? t.boat_waits : never(b) ? t.never_in : b.p.mine && b.d.last ? t.came_in(small_first(when(b.d.last))) : [!b.p.mine && b.p.login && b.p.named !== false && nick(b.p.login), b.p.mine || opens(b.p) ? seen(b.d) : t.boat_nothing].filter(Boolean).join(", "));
    const all = f.boats, one = all.find(({ d }) => d.id === (f.boat ?? f.picked)) ?? all.find(asks) ?? all.find(never) ?? all[0];
    const table = () => sheet([t.col_device, t.col_state, ""], all.map((b) => [b.d.name, asks(b) ? (b.p.named === false ? t.unsure : t.boat_accepted) : [b.p.mine && t.boat_yours, seen(b.d)].filter(Boolean).join(", "),
      mark(asks(b) || never(b) ? "wrong" : b.d.blocked || !opens(b.p) ? "off" : "right", asks(b) ? t.boat_asks : b.d.blocked ? t.who_blocked : never(b) ? t.never_in : opens(b.p) ? t.boat_enters : t.boat_nothing), make("div", { class: "buttons" }, never(b) ? button(t.try_first, () => k.prove(b.d.id)) : null, button(b.p.mine ? t.boat_see : t.boat_opens, () => k.boat(b.d.id)))]));
    // Until it can open something, it is of the sea.
    const foot = k.classic ? (all.length ? [table()] : []) : [make("div", { class: "route whole" }, one && make("i", { "data-device": kind_of(one.d), "data-on": "water", "data-mine": !one.d.blocked && opens(one.p), "aria-hidden": "true" })), water()];
    if (f.boat && one?.d.id === f.boat) {
      const { d, p } = one, here = o.here === d.id;
      const block = button(d.blocked ? t.who_allow : asks(one) ? t.boat_refuse : t.boat_block, async () => { if (d.blocked || confirm(here ? t.block_here : t.who_block_sure)) { await k.tell({ what: "device", device: d.id, blocked: !d.blocked }, d.blocked ? t.boat_in(d.name) : t.boat_out(d.name)); k.boat(null); } });
      const leave = button(t.back, () => k.boat(null));
      if (p.mine) return { quiet: true, top: [...title(`${d.name}.`, `${t.boat_mine} ${d.blocked ? t.boat_is_out : t.boat_lose}`), buttons(block, leave)], foot };
      return { quiet: true, top: [...title(t.boat_what(!p.login ? d.name : p.named === false ? small_first(t.a_device(d.name)) : nick(p.login)), p.login && p.named === false ? `${t.whose_all}${asks(one) ? ` ${t.whose_sure}` : ""}` : t.boat_what_why(p.login ?? t.who_nobody)),
        make("div", { class: "marks" }, ...[...k.apps.keys()].filter((a) => ["jellyfin", "seerr", "immich", "opencloud", "navidrome", "audiobookshelf", "mealie"].includes(a) || f.picks.has(a)).map((a) => make("label", {}, make("input", { type: "checkbox", checked: f.picks.has(a), onchange: (e) => (e.target.checked ? f.picks.add(a) : f.picks.delete(a)) }), role(a)))),
        buttons(button(asks(one) ? t.boat_let : t.who_save, async () => { const some = [...f.picks]; await k.tell({ what: "person", person: p.id, apps: some }, some.length ? t.boat_opens_now(p.login && p.named !== false ? nick(p.login) : d.name, all_of(some.map(role))) : ""); k.boat(null); }, "main"), block, leave)], foot };
    }
    if (sub === "visits") return { quiet: true, top: [...title(t.visits_title, t.visits_why), k.visits, buttons(link("devices", t.back))], foot };
    const expires = o.expires != null && o.expires < 30 ? make("p", { class: "bad" }, t.away_key(Math.max(o.expires, 0)), " ", word("devices/away", t.trip_go_on)) : null, ways = [link("devices/add", t.add_own), link("devices/invite", t.trip_invite), link("devices/visits", t.visits), off];
    const doubts = details(t.away_doubt, make("ul", { class: "said" }, ...t.away_doubts.map((x) => make("li", {}, x))), o.account ? small(`${t.away_as} ${o.account}`) : null);
    if (!all.length) return { top: [...title(...t.away_left[5]), buttons(link("devices/away", t.trip_go_on, "main"), ...ways.slice(1)), expires], foot };
    if (k.classic) return { top: [...title(t.who, waits.size ? t.who_waits(who(f.waits[0])) : t.who_why), buttons(...ways), expires, doubts], foot };
    return { quiet: true, top: [make("h1", { class: "asks-of" }, t.at.devices),
      make("ul", { class: `names crew${all.length > 5 ? " many" : all.length > 3 ? " some" : ""}` }, ...all.map((b) => make("li", { class: asks(b) || never(b) ? "new" : "" }, make("button", { type: "button", "aria-pressed": String(b === one), onclick: () => k.look_at(b.d.id) }, b.d.name), make("span", {}, state(b))))),
      buttons(never(one) && button(t.try_first, () => k.prove(one.d.id), "main"), button(asks(one) ? t.boat_choose : one.p.mine ? t.boat_see : t.boat_opens, () => k.boat(one.d.id), asks(one) ? "main" : "")), expires,
      make("nav", { class: "tail", "aria-label": t.at.devices }, word("devices/add", t.add_own), word("devices/invite", t.trip_invite), word("devices/visits", t.visits), !s.busy && button(t.gate_shut, k.close, "plain"), doubts)], foot };
  }

  // Under the water, how everything was each night.
  const same = (a, b) => new Date(a.at * 1000).toDateString() === new Date(b.at * 1000).toDateString();
  function backups(f) {
    const { s, b, night } = f;
    if (!b) return { top: [...title(t.copies_none, t.first_add), buttons(link("add", t.at.add, "main"))] };
    if (!b.key) return { top: [...title(t.copies_none, t.no_copies_why), rows(row(t.copies_what, t.copies_what_why), row(t.copies_who, t.copies_who_why)), s.busy ? make("p", { class: "soft" }, t.e_busy) : buttons(button(t.copies_begin, k.make_key, "main"))] };
    const p = b.photos, runs = p?.running, top = [], where = b.own_disk ? t.in_own : t.in_other, off = b.every === "never";
    const wrong = !s.busy && (b.problem ? (b.last?.clean === false ? t.copies_odd : "") : b.late ? t.copies_late : "");
    const half = p && (!p.last || p.problem || p.damaged);
    if (f.gone) top.push(...title(`${t.at.backups}.`, b.last ? t.copies_were(small_first(when(b.last.at))) : ""));
    else if (f.saving) top.push(...title(t.copying, f.doing.why || t.save_wait));
    else if (runs) top.push(...title(t.copying, t.copying_why));
    else if (off) top.push(...title(t.copies_off, t.no_copies_why, "warn"));
    else if (b.problem && b.last?.clean !== false) top.push(...title(t.copy_failed, b.last ? t.copy_failed_why(small_first(when(b.last.at))) : "", "warn"));
    else top.push(...title(!b.last ? t.copies_soon : b.late ? t.copies_old : half ? t.copies_half : t.copies_fine, !b.last ? t.copies_first : half && !p.last && !p.problem ? t.photos_first : t.copies_how(t.every[b.every], where), b.late || (half && p.last) ? "warn" : ""));
    if (k.classic && !f.saving && !runs && !s.busy && !off) top[0] = make("div", { class: "head" }, top[0], button(t.copies_now, k.want({ do: "save" }), "main"));
    // As many as the server says that it keeps.
    if (f.nights.length > 1 && !k.classic) top.push(make("div", { class: "nights", role: "group", "aria-label": t.night_which }, ...f.nights.map((n, i) => { const at = when(n.at).split(",")[0]; return make("button", { type: "button", class: "night", "aria-pressed": String(i === night), "aria-label": when(n.at), onclick: () => k.night(i) }, make("i", {}), i && same(n, f.nights[i - 1]) ? new Date(n.at * 1000).toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" }) : i || !same(n, { at: Date.now() / 1000 }) ? new Date(n.at * 1000).toLocaleDateString(lang, { weekday: "short" }) : at); })));
    if (f.saving) top.push(...going(f.doing.step ? at_step(f.doing.step) : t.copying, f.doing.step));
    else if (runs) {
      top.push(make("p", { class: "load" }, runs.copied ? t.photos_ending : runs.total ? t.photos_done(k.size(runs.done), k.size(runs.total)) : t.photos_running), runs.total ? make("progress", { max: runs.total, value: runs.done }) : make("progress"));
      if (!s.busy && !runs.by_hand) top.push(buttons(button(t.photos_stop, async () => { if (confirm(t.photos_sure)) { await k.call("/api/backup/photos/stop", {}); await k.refresh(); } })));
    } else if (k.classic) { /* each night has its line below */ }
    else if (night) top.push(make("p", {}, make("b", {}, t.night_was(small_first(when(f.nights[night].at)))), make("br"), make("span", { class: "soft" }, `${t.night_has} (${k.size(f.nights[night].size)})`)), buttons(link("mine/recover", t.night_take), button(t.night_back, () => k.night(0))));
    else top.push(buttons(!s.busy && !f.gone && !off && button(t.copies_now, k.want({ do: "save" }), b.problem ? "main" : ""), p?.last && link("mine/recover", t.mine_back)));
    if (night && !k.classic) return { top, quiet: true };
    if (wrong) top.push(make("p", { class: "bad" }, wrong));
    for (const [is, text] of [[p?.damaged, t.photos_damaged], [p?.problem && !s.busy, t.photos_problem], [p && !p.last && off, t.photos_none], [b.own_disk && !off, t.copies_own]]) if (is) top.push(make("p", { class: "bad" }, text));
    // What was chosen to be left out is said (small-catalog, R14).
    const left = Object.entries({ "media.music": "music", "media.audiobooks": "audiobooks" }).filter(([role_of]) => b.left_out?.includes(role_of)).map(([, name]) => t.packages[name].short);
    if (left.length) top.push(make("p", { class: "soft" }, t.second_left(all_of(left))));
    if (b.problem || p?.problem) top.push(details(t.details, make("pre", {}, [b.problem, p?.problem].filter(Boolean).join("\n"))));
    const kept = `${t.copies_keeps(b.kept)}${p?.last ? ` ${t.photos_at(small_first(when(p.last)), k.size(p.size))}` : ""}`, change = (to) => (s.busy ? null : link(to, t.copies_change));
    if (k.classic) return { top, foot: [f.nights.length ? sheet([t.col_night, t.col_holds, ""], f.nights.map((n) => [when(n.at), "", `${t.night_holds} (${k.size(n.size)})`, p?.last ? link("mine/recover", t.night_some) : null])) : null,
      make("div", { class: "halves" }, make("section", {}, make("h2", {}, t.where_part), make("p", {}, `${t.every[b.every]}, ${where}. ${kept}`), buttons(change("backups/where"))), make("section", {}, make("h2", {}, t.key_part), make("p", {}, `${t.copies_shut_why}.`), buttons(change("backups/key"))))].filter(Boolean) };
    top.push(rows(row(`${t.every[b.every]}, ${where}`, kept, change("backups/where")), row(t.copies_shut, t.copies_shut_why, change("backups/key"))));
    return { top };
  }

  // What one keeps, and how to reach it.
  function mine(sub, { photos, files, urls }) {
    const back = link("mine", t.back), store = (all) => all.map(([name, url]) => site(url, name)), copy = (url) => button(t.copy_url, async (b) => { await navigator.clipboard.writeText(url); b.textContent = t.copied_url; });
    const pass = button(t.pass_see, k.password);
    if (!photos && !files && sub !== "recover") return [...title(t.mine_none, t.mine_none_why), buttons(link("add", t.at.add, "main"))];
    if (sub === "phone") return [...title(t.phone_title, t.phone_why),
      ...(photos ? [steps(t.phone_steps(urls.immich, "admin@odiseus.local").slice(0, 4)), buttons(...store(k.stores.immich), copy(urls.immich), pass, back), make("p", { class: "mind" }, t.phone_warn)] : []),
      ...(files ? [details(t.files_phone, steps(t.files_phone_steps(urls.opencloud)), buttons(...store(k.stores.opencloud), copy(urls.opencloud)), small(t.files_phone_note))] : []), photos ? null : buttons(pass, back)];
    if (sub === "computer") return [...title(t.computer_title, t.computer_why), ...(files ? [steps(t.files_computer_steps(urls.opencloud)), buttons(...store(k.stores.computer), copy(urls.opencloud), pass, back), small(t.files_computer_note)] : [make("p", {}, t.computer_needs), buttons(link("add", t.computer_add, "main"), back)])];
    if (sub === "family") return [...title(t.family_title, t.mine_family), ...(files ? [make("h2", {}, t.at.files), steps(t.files_family_steps(urls.opencloud))] : []), ...(photos ? [make("h2", {}, t.at.photos), steps(t.family_photos(urls.immich))] : []), buttons(pass, back)];
    if (sub === "recover") return [...title(k.lost.hidden ? t.lost_none : t.lost_title, k.lost.hidden ? t.gone_later : t.lost_why), k.lost, buttons(k.lost.hidden && link("backups", t.go_backups, "main"), photos && link("photos/bin", t.lost_bin), back)];
    return [...title(t.mine_title, t.mine_why), rows(photos && row(t.at.photos, t.mine_photos, link("photos", t.app_open)), files && row(t.at.files, t.mine_files, link("files", t.app_open))),
      buttons(link("mine/phone", t.mine_phone), link("mine/computer", t.mine_computer), link("mine/recover", t.mine_back)), small(`${t.mine_family} `, word("mine/family", t.mine_account))];
  }
  // Classic: what is not a table goes on a card, with its heading over it.
  const leaf = (all) => { const [h, ...rest] = all.filter(Boolean); return [h, make("section", { class: "leaf" }, ...rest)]; };
  if (!k.classic) return { home, services, add, devices, backups, mine };
  const paged = (draw) => (f) => { const page = draw(f); return page.quiet ? { ...page, top: leaf(page.top) } : page; };
  return { home, services, add: paged(add), devices: paged(devices), backups, mine: (...all) => leaf(mine(...all)) };
}
