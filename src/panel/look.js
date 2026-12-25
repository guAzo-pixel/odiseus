// How the panel looks in this browser. It is kept here and never sent.
const key = "odiseus-look", first = { style: "modern", light: "auto" };
const allowed = { style: ["modern", "classic"], light: ["auto", "light", "dark"] };

// What is damaged or unknown is left out.
export function read(text) {
  let kept;
  try { kept = JSON.parse(text); } catch { /* the first one */ }
  const own = (name) => (kept && typeof kept === "object" && allowed[name].includes(kept[name]) ? kept[name] : first[name]);
  return Object.fromEntries(Object.keys(first).map((name) => [name, own(name)]));
}
const stored = () => { try { return localStorage.getItem(key); } catch { return null; } };
export let look = read(stored());
let told = false;
export const chosen = () => told || stored() != null;
const wear = () => { document.documentElement.dataset.style = look.style; document.documentElement.dataset.light = look.light; };
export function change(what) {
  look = read(JSON.stringify({ ...look, ...what }));
  told = true;
  // Without a place to keep it, it lasts until the page is closed.
  try { localStorage.setItem(key, JSON.stringify(look)); } catch { /* private window */ }
  wear();
}
wear();
