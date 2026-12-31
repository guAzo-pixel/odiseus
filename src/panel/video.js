// Downloading a video: paste the address, see what it is, keep it (spec: video-download).
import { lang, t } from "/words.js";

export const screen = "video";

export function video(k) {
  const { make, button } = k, w = t.video;
  // What the server says, what the address had, and why it did not work.
  let is = null, found = null, why = "", sound = false, busy = false, timer = 0;
  // Kept between draws, so that what is being written stays.
  const url = make("input", { type: "url", placeholder: "https://…", "aria-label": w.address, autocomplete: "off" });
  const here = () => location.hash === `#services/${screen}`;

  async function ask() {
    clearTimeout(timer);
    let said;
    try { said = await k.call("/api/video"); } catch { return; }
    const other = JSON.stringify(said) !== JSON.stringify(is);
    is = said;
    if (other) k.again();
    if (here() && is.job?.state === "running") timer = setTimeout(ask, 1000);
  }
  // Every answer of the server comes here: what did not work is said.
  async function send(path, body) {
    busy = true; why = ""; k.again();
    try {
      const said = await k.call(path, body);
      why = said.error ?? "";
      found = said.found ?? found;
    } catch (e) { why = e.message === "busy" ? "busy" : "net"; }
    busy = false;
    await ask();
    k.again();
  }
  const look = (again) => { found = null; sound = false; if (url.value.trim()) send("/api/video/look", { url: url.value.trim(), again }); };
  url.addEventListener("keydown", (e) => e.key === "Enter" && look(false));
  const clear = () => { found = null; why = ""; url.value = ""; };
  // One more: the last one is left behind on this page.
  let left = 0;
  const another = () => { left = is.job.ended; clear(); k.again(); };

  const mb = (n) => (n ? w.about(k.size(n)) : w.unknown);
  function scene() {
    const h = (text, kind = "s") => make("h1", { class: kind }, text), p = (...all) => make("p", { class: "first" }, ...all);
    const buttons = (...all) => make("div", { class: "buttons" }, ...all.filter(Boolean));
    const facts = (all) => make("div", { class: "facts" }, ...all.map(([name, text]) => make("div", {}, make("h2", {}, name), make("p", {}, text))));
    const page = (foot, ...all) => ({ top: [make("div", { class: "crumb" }, make("span", {}, w.title)), make("div", { class: "half aside" }, ...all)], foot: foot ? [facts(foot)] : [] });
    if (!is) return page(null, h(w.title), make("progress"));
    if (!is.added) return page(null, h(w.title), p(w.what), p(w.permission), k.busy() ? make("progress") : buttons(button(w.add, k.want({ do: "videoadd" }), "main")));
    const j = is.job, piece = make("details", {}, make("summary", {}, w.details), make("p", {}, w.version(is.engine.version, new Date(is.engine.since * 1000).toLocaleDateString(lang)), is.engine.problem ? ` ${w.old[is.engine.problem]}` : ""), button(w.remove, () => confirm(w.remove_sure) && k.want({ do: "videoremove" })(), "plain"));
    const where = [w.where, is.files ? w.in_files : w.on_device];
    if (busy) return page(null, h(w.looking), make("progress"));
    if (j?.state === "running") return page([w.leave, where, w.cut], h(j.title), j.percent ? make("p", { class: "load" }, `${j.percent} %`) : null, j.percent ? make("progress", { max: 100, value: j.percent }) : make("progress"), buttons(button(w.stop, () => send("/api/video/stop", {}))));
    const failed = why || (j?.state === "failed" && j.ended !== left ? j.problem : "");
    if (failed) {
      const again = () => (url.value.trim() ? look(true) : (clear(), another()));
      return page([w.button, w.account], h(w.not, ""), p(w.why[failed] ?? w.why.unsupported, " ", make("b", {}, j?.here ? "" : w.nothing)), buttons(j?.here ? make("a", { class: "button main", href: "/api/video/file", download: j.name }, w.save) : null, ["unsupported", "engine", "novideo"].includes(failed) && url.value ? button(w.fix, again, "main") : null, button(w.other, () => { clear(); left = j?.ended ?? 0; k.again(); })));
    }
    if (j?.state === "done" && j.ended !== left) {
      const see = make("a", { class: "button main", href: j.here ? "/api/video/file" : "#files", ...(j.here ? { download: j.name } : {}) }, j.here ? w.save : w.see);
      return page([w.leave, [w.where, j.here ? w.on_device : w.in_files]], h(j.title), p(make("b", {}, w.got), j.here ? w.got_here : w.got_files), buttons(see, button(w.another, another)));
    }
    if (found) {
      const bytes = sound ? found.sound : found.video, short = bytes * 2 + is.reserve - found.free;
      const kind = (s, name, n) => button([name, ", ", mb(n)].join(""), () => { sound = s; k.again(); }, sound === s ? "main" : "");
      const time = found.seconds ? w.lasts(Math.floor(found.seconds / 60), found.seconds % 60) : "";
      return page([where, [w.free, short > 0 ? w.short(k.size(short)) : w.fits(k.size(found.free))], w.leave], h(w.this_one), p(make("b", {}, found.title), make("br"), time), buttons(kind(false, w.video, found.video), kind(true, w.sound, found.sound)), buttons(short > 0 ? null : button(w.keep, () => send("/api/video/get", { url: found.url, sound }), "main"), button(w.not_it, () => { clear(); k.again(); })));
    }
    return page([w.what_keep, w.not_do, where], make("h1", {}, w.paste[0], make("br"), w.paste[1]), p(w.one), url, buttons(button(w.look, () => look(false), "main")), piece);
  }

  // The island that goes up as it arrives.
  const islands = () => {
    const j = is?.job, up = j?.state === "running" ? j.percent / 100 : j?.state === "done" ? 1 : found ? 0.15 : 0;
    const isle = (id, x, span, high, sign = "video") => ({ id, name: "", sign, still: true, x, near: x - 0.14, span, high, uses: [] });
    return [isle("video", 0.62, 0.3, 0.62), ...(up ? [isle("clip", 0.86, 0.21, 0.2 + 0.6 * up, "none")] : [])];
  };
  const link = () => make("a", { class: "button", href: `#services/${screen}` }, w.title);

  return { ask, scene, islands, link };
}
