// The language of films and series: the question, what happens when it does not exist, the account
// for the subtitles and what is not in the language (spec: your-language).
import { lang, t } from "/words.js";

export const screens = ["language", "subtitles", "account", "other"];
// The first ones offered, in the order of the approved screens.
const offered = ["es-ES", "it", "fr-FR", "en", "de", "original"];
const signed = { "es-ES": "es", it: "it", "fr-FR": "fr", en: "en", de: "de", original: "vo" };
// Tried with invented titles only: nobody who speaks them has used them yet (R2).
const unproven = ["it", "fr-FR", "de"];
const site = "https://www.opensubtitles.com/";

// Every title of which there is something to say.
export const others = (s) => Object.values(s.language?.apps ?? {}).flat().sort((a, b) => a.name.localeCompare(b.name));
// Those that are not in the language and that nobody has settled.
export const pending = (s) => others(s).filter((x) => !x.left && x.found !== "unconfirmed");
const proposed = () => {
  const of = (navigator.language ?? "").slice(0, 2);
  return offered.find((id) => id.slice(0, 2) === of) ?? (lang === "es" ? "es-ES" : "en");
};

export function languages(k) {
  const { make, button } = k, w = t.tongue;
  const link = (to, label, kind = "") => make("a", { class: `button ${kind}`, href: `#${to}` }, label);
  const buttons = (...all) => make("div", { class: "buttons" }, ...all.filter(Boolean));
  const heading = (text) => make("h1", { class: "s" }, text);
  let picked = null, wanted = null;
  const opened = new Set();

  // Kept between answers, so that what is being written stays.
  const user = make("input", { type: "text", autocomplete: "off", autocapitalize: "off", spellcheck: "false" });
  const password = make("input", { type: "password", autocomplete: "off" });
  const form = [make("label", {}, w.user, user), make("label", {}, w.password, password)];

  const chosen = (s) => picked ?? (s.language.language || proposed());
  const sign = (s, sub) => (sub === "language" || !s.language.language ? signed[chosen(s)] : sub === "other" ? "vo" : "subs");

  // What was asked for is done: on to what comes next. Told after each answer.
  function after(s) {
    if (!wanted || s.busy) return;
    const done = s.language?.language === wanted && s.work?.order.do === "language" && s.work.state === "done";
    wanted = null;
    // Who has gone elsewhere meanwhile stays there.
    if (!done || location.hash !== "#services/language") return;
    picked = null;
    location.hash = s.language.account !== "none" ? "services/films" : s.language.language === "original" ? "services/account" : "services/subtitles";
  }
  async function choose(s, id) {
    // As filmed, the subtitles stay as they were, or are of the language of this browser.
    const subtitles = s.language.subtitles || (proposed() === "original" ? "en" : proposed());
    await k.want({ do: "language", language: id, ...(id === "original" ? { subtitles } : {}) })();
    wanted = id;
  }

  const working = (s, kind) => (s.busy && s.work?.order.do === kind ? [make("p", { class: "load" }, t.doing[kind]), make("progress")] : null);
  const failed = (s, kind, says = w.failed) => (!s.busy && s.work?.order.do === kind && s.work.state !== "done" && s.work.recent
    ? [make("p", { class: "bad", role: "alert" }, says), make("details", {}, make("summary", {}, t.details), make("pre", {}, s.work.said))] : []);

  // What was not changed because somebody else had (R29).
  const theirs = (s) => (s.language.changed_by_others?.length ? make("p", { class: "fine" }, `${w.theirs} ${s.language.changed_by_others.join(", ")}`) : null);

  // With no site to search in, nothing else matters (R31). Which ones is the person's choice.
  const sites = () => (k.apps.has("prowlarr") ? make("a", { class: "button", href: k.apps.get("prowlarr"), target: "_blank", rel: "noreferrer" }, w.nowhere_go) : null);
  const nowhere = (s) => (s.language.nowhere ? make("div", { role: "status" }, make("p", { class: "bad" }, w.nowhere), make("p", { class: "fine" }, w.nowhere_why), buttons(sites())) : null);
  // The day's subtitles ran out (R24).
  const out = (s) => (s.language.out_of_subtitles ? make("p", { class: "fine", role: "status" }, w.out) : null);

  function question(s) {
    const id = chosen(s);
    const pick = (other) => make("button", { type: "button", "aria-pressed": String(other === id), onclick: () => { picked = other; k.again(); } },
      w.names[other], other === "original" ? make("small", {}, w.with_subtitles) : unproven.includes(other) ? make("small", {}, w.fresh) : null);
    return { top: [heading(w.question), make("div", { class: "tongues", role: "group", "aria-label": w.question }, ...offered.map(pick)),
      ...(working(s, "language") ?? [...failed(s, "language"), buttons(button(w.take(w.names[id]), () => choose(s, id), "main"))]),
      unproven.includes(id) ? make("p", { class: "fine" }, w.fresh_why) : null, make("p", { class: "fine" }, w.from_now), nowhere(s), theirs(s)], foot: [] };
  }

  function missing(s) {
    const into = w.in[s.language.subtitles] ?? w.in[s.language.language];
    return {
      top: [make("h1", {}, w.missing[0], make("br"), w.missing[1]), make("p", { class: "first" }, w.missing_why[0], make("b", {}, w.missing_why[1](into)), w.missing_why[2]),
        buttons(link("services/account", w.prepare, "main"), link(others(s).length ? "services/other" : "services/films", w.later)), theirs(s)],
      foot: [make("div", { class: "facts" }, ...w.facts.map(([name, text]) => make("div", {}, make("h2", {}, name), make("p", {}, text))))],
    };
  }

  function account(s) {
    const state = s.language.account;
    const send = async () => {
      if (!user.value.trim() || !password.value) return void user.focus();
      await k.call("/api/language/account", { user: user.value, password: password.value });
      password.value = "";
      await k.refresh();
    };
    const said = state === "none" ? null : make("p", { class: state === "refused" ? "bad" : "", role: "status" }, w.account[state]);
    return { top: [heading(w.account_title), make("p", { class: "first" }, w.account_why), ...form,
      ...(working(s, "languageaccount") ?? [...(state === "none" ? failed(s, "languageaccount") : []), said, buttons(button(w.try, send, "main"), make("a", { class: "button", href: site, target: "_blank", rel: "noreferrer" }, w.web))].filter(Boolean)),
      make("p", { class: "fine" }, w.kept)], foot: [] };
  }

  // How a title is, in words (R26).
  const moment = (at) => new Date(at * 1000).toLocaleString(lang, { weekday: "long", hour: "numeric", minute: "2-digit" });
  const target = (s, title) => (title.language === "original" ? s.language.subtitles : title.language);
  const waited = (x) => x.left || x.searched > 0 || x.next != null;
  const subtitled = (s) => s.language.account === "works";
  // A film for which no more is tried. In a series it is of some episodes only.
  const over = (x) => x.gave_up && !(x.episodes > 1 && x.in_language > 0);
  function how(s, x) {
    const into = w.in[target(s, x)], from = w.from[x.original] ?? ((lang === "en" && x.original) || w.unknown_from);
    if (x.found === "unconfirmed") return w.accent[x.language] ? w.unconfirmed(into, w.accent[x.language]) : w.unsure(into);
    if (x.found === "none") return x.left || x.gave_up ? w.not_yet : `${w.not_yet}. ${x.next == null ? w.tonight : w.next(moment(x.next))}`;
    if (x.without_subtitles) return w.bare(from);
    if (x.in_language > 0 && x.in_language < x.episodes) return w.episodes(x.in_language, x.episodes, into);
    // What was kept after giving up may be in any language.
    if (x.gave_up) return w.not_in(into);
    // Only an account that works lets one say that there are subtitles.
    return subtitled(s) ? w.filmed(from, into) : w.as_filmed(from);
  }
  function why(s, x) {
    const into = w.in[target(s, x)], said = [];
    if (x.found === "unconfirmed") said.push(w.accent[x.language] ? w.why_accent(into, w.accent[x.language]) : w.why_unsure);
    else if (x.found !== "language" && x.language !== "original") {
      if (over(x)) said.push(w.why_gave_up(into));
      else {
        if (x.gave_up) said.push(w.why_some(into));
        if (waited(x)) {
          if (!x.gave_up) said.push(x.searched ? w.why_searched(x.searched, into) : w.why_searching(into));
          said.push(x.left ? w.why_left : x.next == null ? w.why_tonight : w.why_next(moment(x.next)));
        } else if (!x.gave_up) said.push(w.why_filmed);
      }
    }
    const account = x.without_subtitles && !subtitled(s) && s.language.account !== "unchecked";
    if (x.without_subtitles) said.push(account ? w.why_no_account : s.language.out_of_subtitles ? w.out : w.why_subtitles);
    const can = x.found !== "language" && x.found !== "unconfirmed" && !over(x) && waited(x);
    const ask = (search) => async () => { await k.want({ do: "title", app: x.app, id: x.id, search })(); };
    return make("div", { class: "reason" }, make("p", {}, said.join(" ")), buttons(
      can && button(w.search, ask(true), "main"), can && !x.left && button(w.leave, ask(false)),
      account && link("services/account", w.prepare)));
  }
  function list(s) {
    const all = others(s);
    // Nothing to list only because nothing can be found: not said to be all well.
    if (!all.length && s.language.nowhere) return { top: [heading(w.nowhere), make("p", { class: "first" }, w.nowhere_why), out(s), buttons(sites(), link("services/films", t.back))].filter(Boolean), foot: [] };
    if (!all.length) return { top: [heading(s.language.at ? w.all_well : w.not_looked_yet), make("p", { class: "first" }, s.language.at ? w.all_well_why : w.not_looked), out(s), buttons(link("services/films", t.back))], foot: [] };
    const row = (x, i) => {
      const key = `${x.app} ${x.id}`, open = opened.has(key) || (i === 0 && !opened.size);
      const toggle = make("button", { type: "button", "aria-expanded": String(open), "aria-label": `${w.why} ${x.name}`, onclick: () => { opened.add(key); k.again(); } }, w.why);
      return make("li", {}, make("b", {}, x.name), make("span", {}, how(s, x)), toggle, open ? why(s, x) : null);
    };
    return { top: [heading(pending(s).length ? w.some(pending(s).length) : w.all_well), ...(s.work?.order.do === "languagetitle" ? working(s, "languagetitle") ?? failed(s, "languagetitle", w.half_done) : []), nowhere(s), out(s), make("ul", { class: "titles" }, ...all.map(row)), theirs(s)].filter(Boolean), foot: [] };
  }

  const scene = (f) => {
    const { s, sub } = f;
    if (sub === "language" || !s.language.language) return question(s);
    return sub === "subtitles" ? missing(s) : sub === "account" ? account(s) : list(s);
  };
  // They take the left half, so that the island has the right one.
  const half = (f) => { const { top, foot } = scene(f); return { top: [make("div", { class: "half" }, ...top.filter(Boolean))], foot }; };
  return { scene: half, sign, after };
}
