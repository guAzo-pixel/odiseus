// The page of the panel. All text goes in as text, never as HTML.
const words = {
  en: {
    enter: "Enter", hello: "Your server",
    enter_why: "Use your fingerprint, face or PIN on a device you have added.",
    lost: "I don't have my device", code: "Recovery code", use_code: "Enter with the code",
    code_why: "One of the ten codes you saved. Each works once.", back: "Back",
    not_ready: "No device can enter yet",
    not_ready_why: "On the server, run the command below. It gives a link that adds this device.",
    lost_all: "If you have no codes either, run this on the server:",
    add_first: "Add this device",
    add_first_why: "From now on you enter with its fingerprint, face or PIN. There is no password.",
    name: "Name of the device", my_phone: "My phone", my_computer: "My computer",
    add: "Add", codes_title: "Save these codes now",
    codes_why: "If you lose your devices, a code lets you in. Keep them away from this device, for example on paper. They are not shown again.",
    copy: "Copy", copied: "Copied", saved: "I have saved them",
    apps: "Your apps", no_apps: "No apps yet.",
    devices: "Devices that can enter", added: "Added", used: "last used", remove: "Remove",
    remove_sure: "Remove this device? Its open sessions are closed.",
    add_here: "Add this device too", add_other: "Add another device",
    other_why: "Point the camera of the other device here, or open the link on it. It works once, for 15 minutes. Do not send it to anyone.", new_codes: "New recovery codes",
    codes_left: "Recovery codes left:", new_codes_sure: "The codes you have stop working. Go on?",
    leave: "Leave", leave_all: "Close all sessions", security: "Entry",
    again: "Confirm that it is you, then try again.",
    e_link: "This link was used or is too old. Make another one on the server.",
    e_code: "That code is not right, or it was used.",
    e_device: "This device could not enter. Try again.",
    e_last_device: "It is the only device that can enter. Add another one first.",
    e_cancel: "It was cancelled, or this device has no passkey for this server.",
    e_known: "This device was already added.",
    e_no_passkey: "This browser cannot use passkeys.",
    e_failed: "Odiseus failed. The reason is in the server's log.",
    e_net: "The server does not answer.",
  },
  es: {
    enter: "Entrar", hello: "Tu servidor",
    enter_why: "Usa tu huella, tu cara o tu PIN en un dispositivo que hayas añadido.",
    lost: "No tengo mi dispositivo", code: "Código de recuperación", use_code: "Entrar con el código",
    code_why: "Uno de los diez códigos que guardaste. Cada uno sirve una vez.", back: "Volver",
    not_ready: "Todavía no puede entrar ningún dispositivo",
    not_ready_why: "Ejecuta esta orden en el servidor. Te dará un enlace para añadir este dispositivo.",
    lost_all: "Si tampoco tienes códigos, ejecuta esto en el servidor:",
    add_first: "Añade este dispositivo",
    add_first_why: "Desde ahora entrarás con su huella, su cara o su PIN. No hay contraseña.",
    name: "Nombre del dispositivo", my_phone: "Mi móvil", my_computer: "Mi ordenador",
    add: "Añadir", codes_title: "Guarda ahora estos códigos",
    codes_why: "Si pierdes tus dispositivos, un código te deja entrar. Guárdalos fuera de este dispositivo, por ejemplo en papel. No se vuelven a mostrar.",
    copy: "Copiar", copied: "Copiados", saved: "Ya los he guardado",
    apps: "Tus aplicaciones", no_apps: "Todavía no hay aplicaciones.",
    devices: "Dispositivos que pueden entrar", added: "Añadido", used: "último uso", remove: "Quitar",
    remove_sure: "¿Quitar este dispositivo? Se cierran sus sesiones abiertas.",
    add_here: "Añadir este dispositivo", add_other: "Añadir otro dispositivo",
    other_why: "Apunta aquí con la cámara del otro dispositivo, o abre en él el enlace. Sirve una vez, durante 15 minutos. No se lo envíes a nadie.", new_codes: "Códigos de recuperación nuevos",
    codes_left: "Códigos de recuperación que quedan:", new_codes_sure: "Los códigos que tienes dejarán de servir. ¿Seguir?",
    leave: "Salir", leave_all: "Cerrar todas las sesiones", security: "Entrada",
    again: "Confirma que eres tú y vuelve a intentarlo.",
    e_link: "Este enlace ya se usó o es demasiado antiguo. Crea otro en el servidor.",
    e_code: "Ese código no es correcto o ya se usó.",
    e_device: "Este dispositivo no ha podido entrar. Vuelve a intentarlo.",
    e_last_device: "Es el único dispositivo que puede entrar. Añade antes otro.",
    e_cancel: "Se canceló, o este dispositivo no tiene una llave para este servidor.",
    e_known: "Este dispositivo ya estaba añadido.",
    e_no_passkey: "Este navegador no puede usar llaves de acceso.",
    e_failed: "Odiseus ha fallado. El motivo está en el registro del servidor.",
    e_net: "El servidor no responde.",
  },
};
const lang = navigator.language.startsWith("es") ? "es" : "en";
const t = words[lang];
document.documentElement.lang = lang;
const main = document.getElementById("main");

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
const show = (...parts) => main.replaceChildren(...parts.filter(Boolean));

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

async function addDevice(name, link) {
  const { id, question } = await call("/api/device/start", { name, link });
  return call("/api/device/finish", { id, answer: await passkey("create", question.publicKey) });
}

// A button that works once at a time and says what went wrong next to it.
function button(label, action, kind = "") {
  const b = make("button", { type: "button", class: kind }, label);
  b.addEventListener("click", () => run(b, action));
  return b;
}
async function run(b, action) {
  b.parentElement.querySelector(".bad")?.remove();
  b.disabled = true;
  try {
    await action();
  } catch (e) {
    if (!(e instanceof Refused)) console.error(e);
    const why = e instanceof Refused ? e.message : "failed";
    if (why === "enter") return start();
    const says = make("p", { class: "bad", role: "alert" }, why === "again" ? t.again : t[`e_${why}`] ?? t.e_failed);
    b.after(says);
    if (why === "again") says.after(button(t.enter, async () => { await enter(); await start(); }));
  } finally {
    b.disabled = false;
  }
}

const guessName = () => (/Android|iPhone|iPad|Mobile/.test(navigator.userAgent) ? t.my_phone : t.my_computer);
const day = (s) => new Date(s * 1000).toLocaleDateString(lang, { dateStyle: "medium" });
const command = () => make("p", {}, make("code", {}, "sudo odiseus panel link"));

function addPage(link) {
  const name = make("input", { value: guessName(), maxlength: 40, autocomplete: "off" });
  show(make("section", {},
    make("h1", {}, t.add_first), make("p", {}, t.add_first_why),
    make("label", {}, t.name, name),
    button(t.add, async () => {
      const { codes } = await addDevice(name.value, link);
      return codes ? codesPage(codes) : start();
    }, "main")));
}

function codesPage(codes) {
  const copy = button(t.copy, async () => {
    await navigator.clipboard.writeText(codes.join("\n"));
    copy.textContent = t.copied;
  });
  show(make("section", {},
    make("h1", {}, t.codes_title), make("p", {}, t.codes_why),
    make("ul", { class: "codes" }, ...codes.map((c) => make("li", {}, c))),
    make("p", {}, copy), button(t.saved, start, "main")));
}

function otherPage({ link, width, dark }) {
  // Black on white with a margin in any theme, or cameras do not read it.
  const size = 6, edge = 4, side = (width + 2 * edge) * size;
  const picture = make("canvas", { width: side, height: side, class: "qr", role: "img", "aria-label": "QR" });
  const ink = picture.getContext("2d");
  ink.fillStyle = "#fff";
  ink.fillRect(0, 0, side, side);
  ink.fillStyle = "#000";
  [...dark].forEach((d, i) => {
    if (d === "1") ink.fillRect((i % width + edge) * size, (Math.floor(i / width) + edge) * size, size, size);
  });
  show(make("section", {}, make("h1", {}, t.add_other), make("p", {}, t.other_why), picture,
    make("p", { class: "soft link" }, link)), make("p", {}, button(t.back, start)));
}

function enterPage() {
  show(make("section", {},
    make("h1", {}, t.hello), make("p", {}, t.enter_why),
    button(t.enter, async () => { await enter(); await start(); }, "main")),
  make("p", {}, button(t.lost, lostPage)));
}

function lostPage() {
  const code = make("input", { autocomplete: "off", autocapitalize: "characters", spellcheck: "false" });
  const go = button(t.use_code, async () => { await call("/api/enter/code", { code: code.value }); await start(); }, "main");
  code.addEventListener("keydown", (e) => { if (e.key === "Enter") go.click(); });
  show(make("section", {}, make("label", {}, t.code, code), make("p", { class: "soft" }, t.code_why), go),
    make("section", {}, make("p", {}, t.lost_all), command()),
    make("p", {}, button(t.back, enterPage)));
}

function home(s) {
  const device = (d) => make("li", { class: "row" },
    make("span", {}, d.name, make("br"), make("span", { class: "soft" }, `${t.added} ${day(d.added)}, ${t.used} ${day(d.used)}`)),
    button(t.remove, async () => {
      if (!confirm(t.remove_sure)) return;
      await call("/api/device/remove", { id: d.id });
      await start();
    }));
  show(
    make("section", {}, make("h1", {}, t.apps), s.apps.length
      ? make("div", { class: "apps" }, ...s.apps.map((a) => make("a", { class: "app", href: a.url }, a.name)))
      : make("p", {}, t.no_apps)),
    make("section", {}, make("h2", {}, t.devices), make("ul", {}, ...s.devices.map(device)),
      make("div", { class: "buttons" },
        button(t.add_other, async () => otherPage(await call("/api/device/link", {}))),
        button(t.add_here, async () => { await addDevice(guessName()); await start(); })),
      make("p", { class: s.codes < 3 ? "bad" : "soft" }, `${t.codes_left} ${s.codes}`),
      make("p", {}, button(t.new_codes, async () => {
        if (confirm(t.new_codes_sure)) codesPage((await call("/api/codes", {})).codes);
      })),
      make("div", { class: "buttons" },
        button(t.leave, async () => { await call("/api/leave", { all: false }); await start(); }),
        button(t.leave_all, async () => { await call("/api/leave", { all: true }); await start(); }))),
    make("p", { class: "soft" }, `Odiseus ${s.version}`));
}

async function start() {
  const link = new URLSearchParams(location.hash.slice(1)).get("link");
  if (link) {
    // Out of the address bar and of the history.
    history.replaceState(null, "", "/");
    return addPage(link);
  }
  try {
    const s = await call("/api/look");
    if (s.entered) home(s);
    else if (s.ready) enterPage();
    else show(make("section", {}, make("h1", {}, t.not_ready), make("p", {}, t.not_ready_why), command()));
  } catch (e) {
    show(make("section", {}, make("p", { class: "bad", role: "alert" }, t[`e_${e.message}`] ?? t.e_failed)));
  }
}
addEventListener("hashchange", start);
start();
