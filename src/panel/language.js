// The language of films and series: the question, what happens when it does not exist, the account
// for the subtitles and what is not in the language (spec: your-language).
import { lang, t } from "/words.js";

export const screens = ["language", "subtitles", "account", "other"];
// The first ones offered, in the order of the approved screens.
const offered = ["es-ES", "it", "fr-FR", "en", "de", "original"];
const signed = { "es-ES": "es", it: "it", "fr-FR": "fr", en: "en", de: "de", original: "vo" };
const site = "https://www.opensubtitles.com/";

// Every title of which there is something to say.
export const others = (s) => Object.values(s.language?.apps ?? {}).flat().sort((a, b) => a.name.localeCompare(b.name));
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
  const opened = new Set(), shut = new Set();

  // Kept between answers, so that what is being written stays.
  const user = make("input", { type: "text", autocomplete: "off", autocapitalize: "off", spellcheck: "false" });
  const password = make("input", { type: "password", autocomplete: "off" });
  const form = [make("label", {}, w.user, user), make("label", {}, w.password, password)];

  const chosen = (s) => picked ?? (s.language.language || proposed());
  const sign = (s, sub) => (sub === "language" || !s.language.language ? signed[chosen(s)] : sub === "other" ? "vo" : "subs");

  // What was asked for is done: on to what comes next. Told after each answer.
  function after(s) {
    if (!wanted || s.busy) return;
    const done = s.language?.language === wanted;
    wanted = null;
    if (!done) return;
    picked = null;
    location.hash = s.language.account !== "none" ? "services/films" : s.language.language === "original" ? "services/account" : "services/subtitles";
  }
  async function choose(id) {
    await k.want({ do: "language", language: id, ...(id === "original" ? { subtitles: lang === "es" ? "es-ES" : "en" } : {}) })();
    wanted = id;
  }

  const working = (s, kind) => (s.busy && s.work?.order.do === kind ? [make("p", { class: "load" }, t.doing[kind]), make("progress")] : null);
  const failed = (s, kind) => (!s.busy && s.work?.order.do === kind && s.work.state !== "done" && s.work.recent
    ? [make("p", { class: "bad", role: "alert" }, w.failed), make("details", {}, make("summary", {}, t.details), make("pre", {}, s.work.said))] : []);

  function question(s) {
    const id = chosen(s);
    const pick = (other) => make("button", { type: "button", "aria-pressed": String(other === id), onclick: () => { picked = other; k.again(); } },
      w.names[other], other === "original" ? make("small", {}, w.with_subtitles) : null);
    return { top: [heading(w.question), make("div", { class: "tongues", role: "group", "aria-label": w.question }, ...offered.map(pick)),
      ...(working(s, "language") ?? [...failed(s, "language"), buttons(button(w.take(w.names[id]), () => choose(id), "main"))]),
      make("p", { class: "fine" }, w.from_now)], foot: [] };
  }

  function missing(s) {
    const into = w.in[s.language.subtitles] ?? w.in[s.language.language];
    return {
      top: [make("h1", {}, w.missing[0], make("br"), w.missing[1]), make("p", { class: "first" }, w.missing_why[0], make("b", {}, w.missing_why[1](into)), w.missing_why[2]),
        buttons(link("services/account", w.prepare, "main"), link(others(s).length ? "services/other" : "services/films", w.later))],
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
      ...(working(s, "languageaccount") ?? [...failed(s, "languageaccount"), said, buttons(button(w.try, send, "main"), make("a", { class: "button", href: site, target: "_blank", rel: "noreferrer" }, w.web))].filter(Boolean)),
      make("p", { class: "fine" }, w.kept)], foot: [] };
  }

  // How a title is, in words (R26).
  const moment = (at) => new Date(at * 1000).toLocaleString(lang, { weekday: "long", hour: "numeric", minute: "2-digit" });
  const target = (s, title) => (title.language === "original" ? s.language.subtitles : title.language);
  const waited = (x) => x.left || x.searched > 0 || x.next != null;
  function how(s, x) {
    const into = w.in[target(s, x)], from = w.from[x.original] ?? ((lang === "en" && x.original) || w.unknown_from);
    if (x.found === "unconfirmed") return w.unconfirmed(into, w.accent[x.language]);
    if (x.episodes > 1 && x.in_language > 0 && x.found !== "language") return w.episodes(x.in_language, x.episodes, into);
    if (x.found === "none") return x.left ? w.not_yet : `${w.not_yet}. ${x.next == null ? w.tonight : w.next(moment(x.next))}`;
    return x.without_subtitles ? w.bare(from) : w.filmed(from, into);
  }
  function why(s, x) {
    const into = w.in[target(s, x)], said = [];
    if (x.found === "unconfirmed") said.push(w.why_accent(into, w.accent[x.language]));
    else if (x.found !== "language" && x.language !== "original") {
      if (x.gave_up) said.push(w.why_gave_up(into));
      else if (waited(x)) {
        said.push(x.searched ? w.why_searched(x.searched, into) : w.why_searching(into));
        said.push(x.left ? w.why_left : x.next == null ? w.why_tonight : w.why_next(moment(x.next)));
      } else said.push(w.why_filmed);
    }
    if (x.without_subtitles) said.push(s.language.account === "none" || s.language.account === "refused" ? w.why_no_account : w.why_subtitles);
    const can = x.found !== "language" && x.found !== "unconfirmed" && !x.gave_up && waited(x);
    const ask = (search) => async () => { await k.want({ do: "title", app: x.app, id: x.id, search })(); };
    return make("div", { class: "reason" }, make("p", {}, said.join(" ")), buttons(
      can && button(w.search, ask(true), "main"), can && !x.left && button(w.leave, ask(false)),
      x.without_subtitles && (s.language.account === "none" || s.language.account === "refused") && link("services/account", w.prepare)));
  }
  function list(s) {
    const all = others(s);
    if (!all.length) return { top: [heading(w.all_well), make("p", { class: "first" }, s.language.at ? w.all_well_why : w.not_looked), buttons(link("services/films", t.back))], foot: [] };
    const row = (x, i) => {
      const key = `${x.app} ${x.id}`, open = opened.has(key) || (i === 0 && !shut.has(key));
      const toggle = make("button", { type: "button", "aria-expanded": String(open), "aria-label": `${w.why} ${x.name}`, onclick: () => { (open ? shut : opened).add(key); (open ? opened : shut).delete(key); k.again(); } }, w.why);
      return make("li", {}, make("b", {}, x.name), make("span", {}, how(s, x)), toggle, open ? why(s, x) : null);
    };
    return { top: [heading(w.some(all.length)), ...(s.work?.order.do === "languagetitle" ? working(s, "languagetitle") ?? failed(s, "languagetitle") : []), make("ul", { class: "titles" }, ...all.map(row))], foot: [] };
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
