// The page of the look of the player (spec: player-look). The server builds the theme: this only
// sends which of the choices, and shows it on the sample. All text goes in as text, never as HTML.
{
const $ = (i) => document.getElementById(i);
const lang = (navigator.languages?.[0] ?? navigator.language ?? "en").startsWith("es") ? "es" : "en";
const T = {
  es: {
    page: "Aspecto del reproductor", title: "Tu cine, en el mar de Odiseus.", options: "Opciones del tema", preview: "Cómo queda", device: "Aparato", screen: "Pantalla",
    samples: "Pantallas reales de Jellyfin 12.2, con el mar en movimiento. Las películas son inventadas.",
    ready: "Conjuntos listos", name: "Nombre de tu cine", default_name: "Cine en casa.",
    save: "Guardar", as_it_came: "Como venía", building: "Preparando los dibujos…", saving_now: "Guardando…", saved: "Guardado. Recarga Jellyfin para verlo.",
    removed: "Jellyfin vuelve a estar como estaba.", other: "Jellyfin ya tiene un aspecto que no ha puesto Odiseus, en «Código CSS personalizado». ¿Lo cambio? Con «Como venía» volverá lo que había antes de Odiseus.",
    emptied: "Alguien ha vaciado el «Código CSS personalizado» de Jellyfin desde que Odiseus puso su aspecto. ¿Sigo?",
    other_remove: "Lo que hay ahora en Jellyfin no lo ha puesto Odiseus. ¿Lo quito y dejo lo que había antes de Odiseus? Me quedo una copia en el servidor.", busy: "Se está guardando otra vez. Prueba en un momento.",
    theirs: "Lo que hay en Jellyfin", change: "Sí, cambiarlo", leave: "No, dejarlo", password: "Jellyfin no acepta la contraseña que guarda Odiseus. No he cambiado nada.",
    away: "Jellyfin no responde. No he cambiado nada.", none: "Todavía no está instalado el reproductor.", broken: "No ha salido bien. Vuelve a intentarlo.",
    bad_name: "El nombre admite letras, números, espacios y puntuación sencilla, hasta 24.",
    seen_where: "Dónde se ve", pc: "PC", pc_text: "En cualquier navegador y en la aplicación de escritorio de Jellyfin.",
    phone: "Móvil", phone_text: "En el navegador y en las aplicaciones de Jellyfin para iPhone y Android.",
    tv: "Tele", tv_text: "En la aplicación de Jellyfin de las teles LG y Samsung. No en Android TV, Google TV, Fire TV, Apple TV ni Roku: sus aplicaciones tienen su propio aspecto y no admiten temas.",
    saving: "Al guardar", saving_text: "El aspecto cambia para toda la casa. No cambia tus películas ni tus cuentas.",
    reload: "Vuelve al inicio de Jellyfin y recarga la página. En la tele y en el móvil, cierra la aplicación y ábrela otra vez.", back: "Volver al panel",
    enter: "Entrar", enter_why: "Para cambiar el aspecto hay que entrar. Lo puede hacer quien administra el servidor.",
    views: { pc: "PC", movil: "Móvil", tele: "Tele" }, routes: { inicio: "Inicio", peli: "Película", pelis: "Catálogo", ver: "Reproductor", entrada: "Entrada" },
    sets: ["Odisea", "Papel", "Noche de Olimpo", "Fácil de leer"],
  },
  en: {
    page: "Look of the player", title: "Your cinema, on the sea of Odiseus.", options: "Theme options", preview: "How it looks", device: "Device", screen: "Screen",
    samples: "Real Jellyfin 12.2 screens (in Spanish), with the sea moving. The films are invented.",
    ready: "Ready-made sets", name: "Name of your cinema", default_name: "Home cinema.",
    save: "Save", as_it_came: "As it came", building: "Preparing the drawings…", saving_now: "Saving…", saved: "Saved. Reload Jellyfin to see it.",
    removed: "Jellyfin is as it was.", other: "Jellyfin already has a look that Odiseus did not put there, in “Custom CSS code”. Change it? “As it came” brings back what was there before Odiseus.",
    emptied: "Somebody emptied Jellyfin's “Custom CSS code” since Odiseus put its look there. Go on?",
    other_remove: "What is in Jellyfin now was not put there by Odiseus. Take it out and leave what was there before Odiseus? A copy is kept on the server.", busy: "It is being saved right now. Try in a moment.",
    theirs: "What is in Jellyfin", change: "Yes, change it", leave: "No, leave it", password: "Jellyfin does not accept the password that Odiseus keeps. Nothing was changed.",
    away: "Jellyfin does not answer. Nothing was changed.", none: "The player is not installed yet.", broken: "That did not work. Try again.",
    bad_name: "The name can have letters, numbers, spaces and simple punctuation, up to 24.",
    seen_where: "Where it is seen", pc: "Computer", pc_text: "In any browser and in the Jellyfin desktop app.",
    phone: "Phone", phone_text: "In the browser and in the Jellyfin apps for iPhone and Android.",
    tv: "Television", tv_text: "In the Jellyfin app of LG and Samsung televisions. Not on Android TV, Google TV, Fire TV, Apple TV or Roku: their apps have their own look and take no themes.",
    saving: "When you save", saving_text: "The look changes for the whole home. Your films and accounts do not change.",
    reload: "Go back to the start of Jellyfin and reload the page. On the television and the phone, close the app and open it again.", back: "Back to the panel",
    enter: "Enter", enter_why: "Entering is needed to change the look. Whoever manages the server can do it.",
    views: { pc: "Computer", movil: "Phone", tele: "TV" }, routes: { inicio: "Start", peli: "Film", pelis: "Catalogue", ver: "Player", entrada: "Sign in" },
    sets: ["Odyssey", "Paper", "Night of Olympus", "Easy to read"],
  },
}[lang];
document.documentElement.lang = lang;
document.title = `${T.page} · Odiseus`;
for (const e of document.querySelectorAll("[data-t]")) e.textContent = T[e.dataset.t];
for (const e of document.querySelectorAll("[data-al]")) e.setAttribute(e.tagName === "IFRAME" ? "title" : "aria-label", T[e.dataset.al]);

const BASE = { ground: "black", sea: "odyssey", hull: "red", sail: "eye", corners: "soft", letters: "normal", contrast: "normal", motion: "device", drawings: "yes", name: "" };
const word = (es, en) => (lang === "es" ? es : en);
const GROUPS = [
  ["ground", word("Fondo", "Background"), { black: word("Negro", "Black"), blue: word("Azul noche", "Night blue"), wine: word("Vino", "Wine"), paper: word("Papel", "Paper") }, { black: "#07080c", blue: "#0a1238", wine: "#210a1b", paper: "#f1efe6" }],
  ["sea", word("Colores del dibujo", "Colours of the drawing"), { odyssey: word("Odisea", "Odyssey"), olympus: word("Olimpo", "Olympus"), cyclops: word("Cíclope", "Cyclops"), ithaca: word("Ítaca", "Ithaca") }, { odyssey: "#2f63ff", olympus: "#7f45f0", cyclops: "#14a877", ithaca: "#e0701e" }],
  ["hull", word("Pintura del casco", "Paint of the hull"), { red: word("Rojo", "Red"), blue: word("Azul", "Blue"), olive: word("Oliva", "Olive"), gold: word("Oro", "Gold") }],
  ["sail", word("Dibujo de la vela", "Drawing on the sail"), { eye: word("Ojo", "Eye"), sun: word("Sol", "Sun"), waves: word("Olas", "Waves"), stripes: word("Rayas", "Stripes"), letter: word("Inicial", "Initial"), plain: word("Lisa", "Plain") }],
  ["drawings", word("Barco y mar", "Ship and sea"), { yes: word("Sí", "Yes"), no: "No" }],
  ["corners", word("Esquinas", "Corners"), { soft: word("Redondeadas", "Rounded"), round: word("Muy redondas", "Very round"), square: word("Rectas", "Square") }],
  ["letters", word("Tamaño de la letra", "Size of the letters"), { normal: word("Normal", "Normal"), large: word("Grande", "Large") }],
  ["contrast", word("Contraste", "Contrast"), { normal: "Normal", high: word("Alto", "High") }],
  ["motion", word("Movimiento", "Movement"), { device: word("Como en el dispositivo", "As the device"), calm: word("Tranquilo", "Calm"), still: word("Quieto", "Still"), lively: word("Vivo", "Lively") }],
];
const SETS = [{}, { ground: "paper", sail: "waves" }, { ground: "blue", sea: "olympus", hull: "gold", sail: "sun" }, { letters: "large", contrast: "high", motion: "still" }];
// The colours of the page follow the ground that is chosen.
const GROUND = {
  black: { f: "#07080c", c: "#11131b", o: "#1c2030", l: "#2a3042", t: "#f4f4ee", s: "#aeb6ca" }, blue: { f: "#0a1238", c: "#131d4c", o: "#1b2a63", l: "#2c3a78", t: "#f4f4ee", s: "#b4bddb" },
  wine: { f: "#210a1b", c: "#321329", o: "#451a3a", l: "#56304b", t: "#f4f4ee", s: "#c9b6c3" }, paper: { f: "#f1efe6", c: "#fbfaf4", o: "#dcdfe8", l: "#c4c4bd", t: "#12162a", s: "#4b5268" },
};
const INK = { odyssey: "#1f45e0", olympus: "#5a2bc9", cyclops: "#0b6a50", ithaca: "#8a3d10" };
const SIZE = { pc: [1366, 768], movil: [390, 844], tele: [1920, 1080] };

const o = { ...BASE };
const v = { aparato: innerWidth < 700 ? "movil" : "pc", ruta: "inicio" };
let css = "", n = 0, turn = 0, wait = 0, again = null;

const make = (tag, props = {}, ...children) => {
  const e = document.createElement(tag);
  for (const [k, x] of Object.entries(props)) e.setAttribute(k, x);
  e.append(...children);
  return e;
};
const radios = (name, all, colours) => Object.entries(all).map(([k, text]) => {
  const span = make("span");
  if (colours) { const i = make("i"); i.style.background = colours[k]; span.append(i); }
  span.append(text);
  return make("label", {}, make("input", { type: "radio", name, id: `${name}-${k}`, value: k }), span);
});
const set = (legend, parts) => make("fieldset", {}, make("legend", {}, legend), make("div", { class: "op" }, ...parts));

const name = make("input", { type: "text", id: "nombre", maxlength: "24", placeholder: T.default_name });
$("mandos").append(
  set(T.ready, radios("ready", Object.fromEntries(T.sets.map((t, i) => [i, t])))),
  make("fieldset", {}, make("label", { class: "et", for: "nombre" }, T.name), name),
  ...GROUPS.map(([k, legend, all, colours]) => set(legend, radios(k, all, colours))),
);
$("aparato").append(...radios("aparato", T.views));
$("ruta").append(...radios("ruta", T.routes));

const mark = (group, value) => { for (const r of document.getElementsByName(group)) r.checked = r.value === value; };
const say = (text) => { $("nota").textContent = text; };
const call = async (path, body) => {
  const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  if (r.status === 401) { out(); throw new Error("enter"); }
  if (!r.ok) throw new Error(String(r.status));
  return r.json();
};
const out = () => { $("entrar").hidden = false; for (const i of ["opciones", "vista", "abajo"]) $(i).hidden = true; };
const fit = () => {
  const [w, h] = SIZE[v.aparato], wide = $("caja").parentNode.clientWidth, high = Math.max(420, innerHeight - 236), k = Math.min(wide / w, high / h);
  $("caja").style.width = `${w * k}px`; $("caja").style.height = `${h * k}px`;
  const m = $("marco"); m.style.width = `${w}px`; m.style.height = `${h}px`; m.style.transform = `scale(${k})`;
};
const send = () => $("marco").contentWindow.postMessage({ css, n: ++n }, location.origin);
const paint = async () => {
  const mine = ++turn;
  for (const [k] of GROUPS) mark(k, o[k]);
  const same = SETS.findIndex((s) => { const q = { ...BASE, ...s }; return Object.keys(BASE).every((k) => k === "name" || q[k] === o[k]); });
  mark("ready", String(same));
  const g = GROUND[o.ground], paper = o.ground === "paper", r = document.documentElement.style;
  for (const k in g) r.setProperty(`--${k}`, g[k]);
  r.setProperty("--p", paper ? INK[o.sea] : "#ffd83d"); r.setProperty("--pt", paper ? "#fff" : "#07080c"); r.colorScheme = paper ? "light" : "dark";
  $("logo").src = `/look/logo-${paper ? "p" : "n"}.svg`;
  say(T.building); $("guardar").disabled = true;
  try {
    const got = await call("/api/player/preview", { choices: o, lang });
    if (mine !== turn) return;
    if (got.trouble) return say(T.bad_name);
    css = got.css; say(""); $("guardar").disabled = false; send();
  } catch (e) { if (mine === turn && e.message !== "enter") say(T.broken); }
};
const open_sample = () => { mark("aparato", v.aparato); mark("ruta", v.ruta); fit(); $("marco").src = `/look/sample/${v.aparato}-${v.ruta}.html`; };

// A yes is for one text and one thing asked: only its own button sends it.
const act = async (path, body, done, replace = null) => {
  again = null;
  $("otro").hidden = true; say(T.saving_now);
  $("guardar").disabled = $("quitar").disabled = true;
  try {
    const got = await call(path, { ...body, replace });
    if (got.trouble === "other") {
      again = () => act(path, body, done, got.hash);
      $("suyo").value = got.text;
      $("pregunta").textContent = got.text ? (path.endsWith("remove") ? T.other_remove : T.other) : T.emptied;
      $("suyo").hidden = !got.text;
      $("otro").hidden = false; say("");
      $("otro").scrollIntoView({ block: "nearest" });
    } else say(got.trouble ? T[got.trouble] ?? T.broken : done);
  } catch (e) { if (e.message !== "enter") say(T.broken); }
  $("guardar").disabled = $("quitar").disabled = false;
};
$("guardar").addEventListener("click", () => act("/api/player/save", { choices: { ...o }, lang }, T.saved));
$("quitar").addEventListener("click", () => act("/api/player/remove", {}, T.removed));
$("cambiar").addEventListener("click", () => again?.());
$("dejar").addEventListener("click", () => { again = null; $("otro").hidden = true; });

addEventListener("message", (e) => { if (e.source === $("marco").contentWindow && e.data?.lista) send(); });
$("mandos").addEventListener("submit", (e) => e.preventDefault());
$("mandos").addEventListener("change", (e) => {
  const { name: group, value } = e.target;
  if (group === "ready") Object.assign(o, BASE, SETS[value], { name: o.name });
  else if (group) o[group] = value;
  else return;
  paint();
});
name.addEventListener("input", () => { o.name = name.value; clearTimeout(wait); wait = setTimeout(paint, 400); });
for (const group of ["aparato", "ruta"]) $(group).addEventListener("change", (e) => { v[group] = e.target.value; open_sample(); });

(async () => {
  let got;
  try { got = await call("/api/player", {}); } catch (e) { if (e.message !== "enter") { $("opciones").hidden = false; say(T.broken); } return; }
  for (const i of ["opciones", "vista", "abajo"]) $(i).hidden = false;
  if (got.choices) Object.assign(o, got.choices);
  name.value = o.name;
  new ResizeObserver(fit).observe($("caja").parentNode); addEventListener("resize", fit);
  open_sample();
  await paint();
  if (got.trouble) say(T[got.trouble] ?? T.broken);
})();
}
