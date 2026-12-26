// How the panel looks in this browser. It is kept here and never sent.
const key = "odiseus-look";
// Every choice, the first one being how it comes, unless `comes` says another. The short code gives what is out of Home and then
// the place of each one, in this order:
// what is new goes at the end, and nothing changes its place once it is in a public version.
export const allowed = {
  style: ["modern", "classic"], light: ["dark", "light", "auto"], ground: ["black", "blue", "wine", "paper"],
  tone: ["odyssey", "olympus", "cyclops", "ithaca"], hull: ["red", "blue", "olive", "gold"],
  sail: ["eye", "sun", "waves", "stripes", "letter", "plain"], edges: ["soft", "round", "straight"],
  size: ["normal", "large"], contrast: ["normal", "high"], motion: ["auto", "calm", "still", "lively"], labels: ["yes", "no"],
};
const comes = { edges: "round" };
// What can be taken out of Home. What needs a look is not here: it is always seen.
export const parts = ["services", "copy", "away"];
export const sets = {
  odyssey: {}, paper: { ground: "paper", light: "light", sail: "waves" },
  olympus: { ground: "wine", light: "dark", tone: "olympus", hull: "gold", sail: "sun" },
  easy: { size: "large", contrast: "high", motion: "calm" },
};
export const longest = 18;

// What is damaged or unknown is left out.
export function read(text) {
  let kept;
  try { kept = JSON.parse(text); } catch { /* the first one */ }
  if (!kept || typeof kept !== "object") kept = {};
  const own = Object.entries(allowed).map(([name, all]) => [name, all.includes(kept[name]) ? kept[name] : comes[name] ?? all[0]]);
  const server = typeof kept.server === "string" ? [...kept.server.replace(/[\p{C}\p{Z}]+/gu, " ").trimStart()].slice(0, longest).join("") : "";
  return { ...Object.fromEntries(own), server, hide: parts.filter((p) => Array.isArray(kept.hide) && kept.hide.includes(p)) };
}
// The name of the server stays out: it is not part of the look.
export const code = () => `ODI-${parts.reduce((n, p, i) => n + (look.hide.includes(p) ? 1 << i : 0), 0)}${Object.entries(allowed).map(([name, all]) => all.indexOf(look[name])).join("")}`;
// What this panel does not know, as a color of a later one, is left as it is.
export function decode(text) {
  const digits = /^\s*ODI-(\d{12,40})\s*$/i.exec(text)?.[1];
  if (!digits || +digits[0] >= 1 << parts.length) return null;
  const names = Object.keys(allowed), hide = +digits[0];
  return { ...Object.fromEntries(names.map((name, i) => [name, allowed[name][+digits[i + 1]]]).filter(([, value]) => value)), hide: parts.filter((_, i) => hide >> i & 1) };
}

// Movement: who chose some in this browser gets it, also where the system asks for less.
export const less = matchMedia("(prefers-reduced-motion: reduce)");
export const rests = (now) => now.motion === "still" || (now.motion === "auto" && less.matches);
// A ready set is not that choice: it never brings movement where the system asks for less.
export const suits = (set) => (set.motion === "calm" && less.matches ? { ...set, motion: "auto" } : set);

const stored = () => { try { return localStorage.getItem(key); } catch { return null; } };
// It came with other corners before, and they were kept without being chosen.
const since = (text) => (text?.includes('"rounder"') ? text : text?.replace('"edges":"soft",', ""));
export let look = read(since(stored()));
let told = false, tell = () => {};
export const chosen = () => told || stored() != null;
// Who draws is told of every change.
export const follow = (f) => { tell = f; f(look); };
function wear() {
  const on = document.documentElement.dataset;
  for (const name of Object.keys(allowed)) on[name] = look[name];
  on.hide = look.hide.join(" ");
  on.rests = rests(look) ? "yes" : "no";
  tell(look);
}
export function change(what) {
  look = read(JSON.stringify({ ...look, ...what }));
  told = true;
  // Without a place to keep it, it lasts until the page is closed.
  try { localStorage.setItem(key, JSON.stringify({ ...look, rounder: 1 })); } catch { /* private window */ }
  wear();
}
less.addEventListener("change", wear);
wear();
