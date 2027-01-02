// Protected downloads: the risk, choosing a VPN, the three steps to connect it, and how it is now
// (spec: protected-downloads). The ship, drawn by the sea, says the same as the words.
import { thing } from "/vpn.js";
import { lang, t } from "/words.js";

export const screens = ["downloads", "choose", "compare", "hire", "key", "give"];
const companies = ["proton", "airvpn", "mullvad"];
// Who is hired, and where its file is. No link of these pays anybody.
const links = {
  proton: ["https://protonvpn.com/pricing", "https://account.protonvpn.com/downloads"],
  airvpn: ["https://airvpn.org/plans/", "https://airvpn.org/generator/"],
  mullvad: ["https://mullvad.net/en/pricing", "https://mullvad.net/en/account/wireguard-config"],
};
// What was looked at to say what the table says, on 30 December 2026.
const sources = [
  "https://protonvpn.com/blog/no-logs-audit", "https://cybernews.com/best-vpn/protonvpn-review/pricing/",
  "https://airvpn.org/plans/", "https://www.top10vpn.com/reviews/airvpn/", "https://mullvad.net/en/pricing",
  "https://mullvad.net/en/blog/2023/4/20/mullvad-vpn-was-subject-to-a-search-warrant-customer-data-not-compromised/",
];

// Nothing is downloaded by the home: asked, chosen and seen.
export const exposed = (d) => d?.choice === "unasked" || d?.choice === "open";
export const broken = (d) => d?.choice === "vpn" && !!d.problem;
// What the ship shows, on the page and at Home. While it is being connected, board by board.
export const state = (d, sub = "", hiring = null) => {
  if (!d) return null;
  const step = { hire: "leak", key: "patch0.33", give: "patch0.66" }[sub];
  // The boards are of the company that is being hired or that is there.
  const company = hiring ?? d.company;
  if (step) return { side: step, company };
  if (exposed(d)) return { side: "leak" };
  // Boards only when it has been seen to work, or with the sail in when it is known not to.
  if (d.choice === "vpn") return broken(d) || d.protected ? { side: "patch", cut: broken(d), company: d.company } : { side: "", cut: false };
  return { side: "", cut: false };
};

export function downloads(k) {
  const { make, button } = k, w = t.down;
  const link = (to, label, kind = "") => make("a", { class: `button ${kind}`, href: `#services/${to}` }, label);
  const site = (url, label, kind = "") => make("a", { class: `button ${kind}`, href: url, target: "_blank", rel: "noreferrer" }, label);
  const word = (to, label) => make("a", { href: `#services/${to}` }, label);
  const buttons = (...all) => make("div", { class: "buttons" }, ...all.filter(Boolean));
  const big = (lines) => make("h1", {}, lines[0], make("br"), lines[1]);
  const small = (text) => make("h1", { class: "s" }, text);
  const facts = (all) => make("div", { class: "facts" }, ...all.filter(Boolean).map(([name, ...text]) => make("div", {}, make("h2", {}, name), ...text.map((x) => (typeof x === "string" ? make("p", {}, x) : x)))));
  const list = (all) => make("ol", { class: "steps" }, ...all.map((x) => make("li", {}, x)));
  const crumb = (title, ...after) => make("div", { class: "crumb" }, make("span", {}, title), ...after);
  // Which one is being hired. It is kept while the page is open.
  let chosen = null, other = false, there = null, sent = false, wrong = "";

  // Kept between answers, so that what is being written stays.
  const text = make("textarea", { rows: "3", autocomplete: "off", autocapitalize: "off", spellcheck: "false", placeholder: "[Interface] …" });
  const port = make("input", { type: "number", min: "1", max: "65535", inputmode: "numeric", autocomplete: "off" });
  const file = make("input", { type: "file", accept: ".conf,.txt,text/plain", class: "unseen" });
  const taken = async (f) => {
    wrong = "";
    // A file of a VPN is a few lines.
    if (!f || f.size > 16384) wrong = w.not_a_file;
    else text.value = await f.text();
    // The same one can be chosen again.
    file.value = "";
    k.again();
  };
  file.addEventListener("change", () => taken(file.files[0]));
  const drop = make("label", { class: "drop-here" }, make("b", {}, w.drop), make("span", {}, w.or_choose), file);
  drop.addEventListener("dragover", (e) => e.preventDefault());
  drop.addEventListener("drop", (e) => { e.preventDefault(); e.stopPropagation(); taken(e.dataTransfer.files[0]); });

  // A canvas of a drawing, made once: it stays while the page is drawn again.
  const drawings = new Map();
  const drawing = (id, name) => {
    const key = `${id} ${name}`;
    if (!drawings.has(key)) {
      const canvas = make("canvas", { class: `thing ${name}`, "aria-hidden": "true" });
      drawings.set(key, canvas);
      thing(canvas, { proton: "monte", airvpn: "torre", mullvad: "caballo" }[id], () => document.documentElement.dataset.rests === "yes");
    }
    return drawings.get(key);
  };

  const working = (s) => (s.busy && ["protect", "unprotected", "stopdownloads", "checkdownloads"].includes(s.work?.order.do) ? [make("p", { class: "load", role: "status" }, t.doing[s.work.order.do]), make("progress")] : null);
  const failed = (s) => (!s.busy && ["protect", "unprotected", "stopdownloads", "checkdownloads"].includes(s.work?.order.do) && s.work.state !== "done" && s.work.recent
    ? [make("p", { class: "bad", role: "alert" }, s.work.order.do === "protect" ? w.failed : w.not_done, exposed(s.downloads) ? ` ${w.still_open}` : ""), make("details", {}, make("summary", {}, t.details), make("pre", {}, s.work.said))] : []);
  const ask = (order) => k.want({ do: order });
  // Taking the protection off stops the downloads until it is chosen again (R14).
  const remove = async () => { if (confirm(w.remove_sure)) await k.sure(ask("stopdownloads")); };

  function leak(s, d) {
    const held = d.choice === "held", home = d.problem === "homeaddress";
    return {
      top: [crumb(exposed(d) ? w.crumb_open : w.crumb), big(held ? (home ? w.stopped : w.first) : w.leak),
        make("p", { class: "first" }, held ? (home ? w.home_why : w.first_why) : w.leak_why),
        ...(working(s) ?? [...failed(s), buttons(link("choose", w.cover, "main"),
          d.choice === "open" ? make("a", { class: "button", href: "#services" }, t.back) : button(w.go_on, () => k.sure(ask("unprotected"))))])],
      foot: [facts(w.risk)],
    };
  }

  function choose(s) {
    const row = (key, name) => [make("div", { class: "l" }, name), ...companies.map((c) => make("div", { class: `v${c === at() ? " on" : ""}${w.of[c].no?.includes(key) ? " no" : ""}`, "data-c": c }, w.of[c][key]))];
    const pick = make("div", { class: "pick" },
      make("div", { class: "l none" }), ...companies.map((c) => make("div", { class: `v${c === at() ? " on" : ""}`, "data-c": c }, drawing(c, "of-pick"), make("h2", {}, w.names[c]), make("p", {}, w.of[c].why))),
      ...row("price", w.rows.price), ...row("you", w.rows.you), ...row("seen", w.rows.seen), ...row("fast", w.rows.fast),
      make("div", { class: "more" }, word("compare", w.more)),
      make("div", { class: "l none" }),
      ...companies.map((c) => make("div", { class: `go${c === at() ? " on" : ""}` }, button(w.choose_one(w.names[c]), () => { chosen = c; other = false; location.hash = "services/hire"; }, c === at() ? "main" : ""))));
    pick.addEventListener("click", (e) => { const c = e.target.closest("[data-c]")?.dataset.c; if (c && c !== at()) { chosen = c; k.again(); } });
    return {
      wide: true,
      top: [crumb(w.step(1), word("downloads", w.later), make("a", { href: "#services/give", onclick: () => { other = true; } }, w.have_one)),
        small(w.who), make("p", { class: "first" }, w.who_why), pick],
      foot: [],
    };
  }

  function compare() {
    const table = make("table", { class: "compare" },
      make("thead", {}, make("tr", {}, make("td", {}), ...companies.map((c) => make("th", { scope: "col" }, drawing(c, "of-table"), w.names[c])))),
      make("tbody", {}, ...w.all.map(([name, ...cells]) => make("tr", {}, make("th", { scope: "row" }, name), ...cells.map(([main, more], i) => make("td", { "data-of": w.names[companies[i]] }, main, more ? make("small", {}, more) : null))))));
    return {
      wide: true,
      top: [crumb(w.step(1), word("choose", w.back_choose)), small(w.against), table,
        facts([w.recommend, w.paid, [w.from[0], w.from[1], make("p", {}, ...sources.flatMap((url, i) => [make("a", { href: url, target: "_blank", rel: "noreferrer" }, w.sources[i]), i < sources.length - 1 ? ", " : "."]))]]),
        buttons(link("choose", w.back_choose, "main"))],
      foot: [],
    };
  }

  // The one that is being connected, and without one, the one that is there.
  const at = () => chosen ?? (companies.includes(there) ? there : "proton");

  function hire() {
    const c = w.of[at()];
    return { top: [crumb(w.step(2), word("choose", t.back)), small(w.hire), make("p", { class: "first" }, w.hire_why), list(c.hire),
      buttons(site(links[at()][0], w.open_site(w.names[at()]), "main"), link("key", w.have_it))], foot: [facts(c.plans)] };
  }

  function key() {
    return { top: [crumb(w.step(3), word("hire", t.back)), small(w.bring), make("p", { class: "first" }, w.bring_why), list(w.of[at()].key),
      buttons(site(links[at()][1], w.open_page, "main"), link("give", w.have_file))], foot: [facts(w.on_the_way)] };
  }

  function give(s) {
    const company = other || there === "other" && !chosen ? "other" : at();
    const send = async () => {
      wrong = "";
      if (!text.value.trim()) return void text.focus();
      try {
        const number = company === "airvpn" || company === "other" ? Number(port.value) || null : null;
        if (number != null && !(Number.isInteger(number) && number > 0 && number < 65536)) {
          wrong = w.bad_port;
          return void k.again();
        }
        await k.sure(() => k.call("/api/downloads", { config: text.value, company, port: number }));
        // It is not kept in the page once it is given.
        text.value = "";
        sent = true;
        await k.refresh();
      } catch (e) {
        if (e.message === "again" || e.message === "enter") throw e;
        wrong = `${t[`e_${e.message}`] ?? t.e_failed}${exposed(s.downloads) ? ` ${w.still_open}` : ""}`;
        k.again();
      }
    };
    const use = button(w.use, send, "main");
    return { top: [crumb(other ? w.crumb : w.step(4), word(other ? "choose" : "key", t.back)), small(w.give), drop,
      make("label", { class: "field-of" }, w.paste, text),
      company === "airvpn" || company === "other" ? make("label", { class: "field-of" }, company === "airvpn" ? w.number : w.number_any, port) : null,
      wrong ? make("p", { class: "bad", role: "alert" }, wrong) : null,
      // Who downloads openly is not told that nothing starts.
      ...(working(s) ?? [...failed(s), buttons(use)])], foot: [facts(exposed(s.downloads) ? [...w.kept.slice(0, 2), [w.if_no, w.stays_open]] : w.kept)] };
  }

  // Another key starts from the company that is there, not from what was looked at before.
  const afresh = () => { chosen = null; other = false; };
  const other_key = () => make("a", { class: "button", href: "#services/give", onclick: afresh }, w.other_key);
  const take_off = () => make("p", { class: "fine" }, button(w.remove, remove, "plain"));

  // Turned off by the person: nothing is downloaded, and nothing here can be looked at.
  function off(s) {
    return { top: [crumb(w.crumb), small(w.off), make("p", { class: "first" }, w.off_why),
      buttons(button(w.turn_on, k.want({ do: "start", app: "qbittorrent" }), "main"))], foot: [] };
  }

  function covered(s, d) {
    const name = w.names[d.company] ?? w.a_vpn, problem = d.problem;
    if (broken(d)) {
      return { top: [crumb(w.crumb), big(w.stopped), make("p", { class: "first" }, w.problems[problem]?.(name) ?? w.problems.noanswer(name), " ", w.stopped_why[0], make("b", {}, w.stopped_why[1])),
        ...(working(s) ?? [...failed(s), buttons(button(w.try_now, ask("checkdownloads"), "main"), other_key()), take_off()])],
        foot: [facts(w.meanwhile(d.since ? k.ago(d.since) : null))] };
    }
    if (!d.protected) {
      return { top: [crumb(w.crumb), small(w.checking), make("p", { class: "first" }, w.checking_why),
        ...(working(s) ?? [...failed(s), buttons(button(w.try_now, ask("checkdownloads"), "main"), other_key()), take_off()])], foot: [] };
    }
    const address = (a) => make("span", { class: "num" }, a ?? "—");
    const app = k.apps.get("qbittorrent");
    return {
      top: [crumb(w.crumb), big(w.covered), make("p", { class: "first" }, make("b", {}, name), w.covered_why),
        ...(working(s) ?? [...failed(s), buttons(app ? make("a", { class: "button main", ...k.entry.way("qbittorrent") }, w.go_downloads) : null, link("choose", w.change)), take_off()])],
      foot: [facts([[w.they_see, address(d.outside), w.of_vpn(name)], [w.of_home, address(d.home), w.not_out], [w.if_falls, w.if_falls_why]]),
        make("p", { class: "fine" }, d.port ? w.port(d.port) : w.no_port, " ", w.searches)],
    };
  }

  return {
    scene(f) {
      const { s, sub } = f, d = s.downloads;
      there = d.company;
      // Once it is given, what comes is how it is now.
      if (sent && !s.busy && s.work?.order.do === "protect") {
        sent = false;
        if (s.work.state === "done") afresh();
        if (s.work.state === "done" && location.hash === "#services/give") location.hash = "services/downloads";
      }
      const said = sub === "choose" ? choose(s) : sub === "compare" ? compare() : sub === "hire" ? hire() : sub === "key" ? key() : sub === "give" ? give(s)
        : f.state("qbittorrent") === "off" ? off(s) : d.choice === "vpn" ? covered(s, d) : leak(s, d);
      return { top: [make("div", { class: said.wide ? "downs" : "half" }, ...said.top.filter(Boolean))], foot: said.foot };
    },
    hiring: () => (other ? "other" : at()),
    // Whether the ship has a place beside the words.
    boat: (sub) => sub !== "choose" && sub !== "compare",
  };
}
