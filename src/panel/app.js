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
    e_busy: "Odiseus is already doing something. Wait for it to end.",
    all_good: "Everything is fine", some_bad: (n) => (n === 1 ? "One thing needs a look" : `${n} things need a look`),
    looking: "Looking at your server…", never: "I have not been able to look at your server yet",
    unsure: "I do not know how your server is now",
    look_failed: "The last look could not finish", looked: "Last look:", look: "Look again", details: "Details",
    server: "The server", caddy: "The entrance to the apps",
    kinds: {
      disk: ["the disk with your data is not connected", "Connect it and look again."],
      space: ["there is very little space left on the disk", "Delete something you do not need and look again."],
      update: ["an update was left halfway", "Run on the server the command under Details to finish it."],
      name: ["its name or its certificate needs attention", "Odiseus tries again by itself. If it stays so, see Details."],
      backup: ["a backup was cut and left the apps stopped", ""],
      port: ["another program uses a port that Odiseus needs", "Under Details you can see which one."],
      stopped: ["it is stopped", ""], silent: ["it is on, but it does not answer", ""],
      missing: ["a part of its setup is missing", ""], unfinished: ["its setup was not finished", ""],
      changed: ["somebody changed a setting outside Odiseus", ""],
      gone: ["something that Odiseus had set up was removed", ""],
      newer: ["this version of Odiseus has something to adjust", ""],
      unknown: ["it could not be checked", "See Details."],
    },
    see: "See Details for what to do.",
    repair: "Repair", repair_why: "It starts what is stopped and completes what is missing. It does not touch what you changed.",
    decide_first: "First decide what to do with what was changed. Then you can repair the rest.",
    restart: "Restart", keep: "Leave it as it is now", replace: "Put back what Odiseus had",
    keep_why: "If you leave it, Odiseus stops looking after that part.",
    replace_sure: "What was changed there is lost. Go on?", release: "Give it back to Odiseus",
    release_why: "It needs a part that is left to you.",
    yours: "Left to you", yours_why: "Odiseus does not check or repair these parts.",
    doing: { repair: "Repairing…", replace: "Putting it back…", restart: "Restarting…", keep: "Writing it down…", release: "Writing it down…", other: "Working…" },
    step: (s) => `Step ${s.at} of ${s.of}: ${s.about}`, close_ok: "You can close this page: it goes on.",
    work_done: "Done.", work_failed: "It could not finish. Below is what is still wrong.", work_failed_fine: "The last thing asked for could not finish, but nothing is wrong now.",
    states: { right: "Works", wrong: "Needs a look", waiting: "Waits for another part", manual: "Partly left to you" },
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
    e_busy: "Odiseus ya está haciendo algo. Espera a que termine.",
    all_good: "Todo va bien", some_bad: (n) => (n === 1 ? "Hay una cosa que mirar" : `Hay ${n} cosas que mirar`),
    looking: "Mirando tu servidor…", never: "Todavía no he podido mirar tu servidor",
    unsure: "Ahora mismo no sé cómo está tu servidor",
    look_failed: "La última revisión no pudo terminar", looked: "Última revisión:", look: "Volver a mirar", details: "Detalles",
    server: "El servidor", caddy: "La entrada a las aplicaciones",
    kinds: {
      disk: ["el disco con tus datos no está conectado", "Conéctalo y vuelve a mirar."],
      space: ["queda muy poco espacio en el disco", "Borra algo que no necesites y vuelve a mirar."],
      update: ["una actualización se quedó a medias", "Para terminarla, ejecuta en el servidor la orden que hay en Detalles."],
      name: ["su nombre o su certificado necesita atención", "Odiseus lo vuelve a intentar solo. Si sigue igual, mira Detalles."],
      backup: ["una copia de seguridad se cortó y dejó las aplicaciones paradas", ""],
      port: ["otro programa usa un puerto que Odiseus necesita", "En Detalles puedes ver cuál es."],
      stopped: ["está parada", ""], silent: ["está encendida, pero no responde", ""],
      missing: ["falta una parte de su configuración", ""], unfinished: ["su configuración no llegó a terminar", ""],
      changed: ["alguien cambió un ajuste fuera de Odiseus", ""],
      gone: ["alguien quitó algo que Odiseus había preparado", ""],
      newer: ["esta versión de Odiseus tiene algo que ajustar", ""],
      unknown: ["no se ha podido comprobar", "Mira Detalles."],
    },
    see: "En Detalles tienes qué hacer.",
    repair: "Reparar", repair_why: "Enciende lo que está parado y completa lo que falta. No toca lo que tú hayas cambiado.",
    decide_first: "Decide antes qué hacer con lo que se cambió. Después podrás reparar el resto.",
    restart: "Reiniciar", keep: "Dejarlo como está ahora", replace: "Volver a lo que puso Odiseus",
    keep_why: "Si lo dejas, Odiseus deja de cuidar esa parte.",
    replace_sure: "Se perderá lo que se cambió ahí. ¿Seguir?", release: "Devolvérselo a Odiseus",
    release_why: "Necesita una parte que está a tu cargo.",
    yours: "A tu cargo", yours_why: "Odiseus no comprueba ni repara estas partes.",
    doing: { repair: "Reparando…", replace: "Volviendo a ponerlo…", restart: "Reiniciando…", keep: "Apuntándolo…", release: "Apuntándolo…", other: "Trabajando…" },
    step: (s) => `Paso ${s.at} de ${s.of}: ${s.about}`, close_ok: "Puedes cerrar esta página: el trabajo sigue.",
    work_done: "Hecho.", work_failed: "No ha podido terminar. Debajo está lo que sigue mal.", work_failed_fine: "Lo último que se pidió no pudo terminar, pero ahora no hay nada mal.",
    states: { right: "Funciona", wrong: "Necesita atención", waiting: "Espera a otra parte", manual: "En parte a tu cargo" },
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

const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);
const nameOf = (about) => (about === "host" ? t.server : about === "caddy" ? t.caddy : capital(about));

// How the server is. It draws itself again while something is being done.
function status(apps) {
  const box = make("section", { class: "status" });
  let drawn = "", clock, seen = false, tired = false;
  const want = (order) => async () => { await call("/api/do", order); seen = order.do !== "look"; tired = false; await refresh(); };

  const matter = (m) => {
    const [what, hint] = t.kinds[m.kind] ?? t.kinds.unknown;
    const a = m.action, buttons = [];
    let note = hint;
    if (a.do === "restart") buttons.push(button(t.restart, want({ do: "restart", app: a.app })));
    else if (a.do === "release") {
      note = t.release_why;
      buttons.push(button(t.release, want({ do: "release", id: a.id })));
    } else if (a.do === "decide") {
      note = t.keep_why;
      if (a.replace) buttons.push(button(t.replace, async () => {
        if (confirm(`${a.id}\n\n${t.replace_sure}`)) await want({ do: "replace", id: a.id, seen: a.seen })();
      }));
      buttons.push(button(t.keep, want({ do: "keep", id: a.id })));
    } else if (a.do === "words" && !hint) note = t.see;
    return make("li", { class: "matter" }, make("p", {}, make("b", {}, nameOf(m.about)), `: ${what}.`),
      a.id ? make("p", { class: "soft" }, make("code", {}, a.id)) : null,
      note ? make("p", { class: "soft" }, note) : null,
      buttons.length ? make("div", { class: "buttons" }, ...buttons) : null);
  };

  function draw(s) {
    // After a look that failed, the one before says nothing about now.
    const r = s.look_failed == null && !(s.old && !s.busy) ? s.report : null, parts = [];
    if (s.busy) {
      const step = s.looking ? null : s.work?.step;
      parts.push(make("h1", {}, s.looking ? t.looking : t.doing[s.work?.order.do] ?? t.doing.other));
      parts.push(step ? make("progress", { max: step.of, value: step.at }) : make("progress"));
      if (step) parts.push(make("p", {}, t.step({ ...step, about: nameOf(step.about) })));
      if (!s.looking) parts.push(make("p", { class: "soft" }, t.close_ok));
    } else {
      const bad = r?.matters ?? [];
      parts.push(make("h1", { class: !r || bad.length ? "warn" : "good" }, !r ? (s.looked ? t.unsure : t.never) : bad.length ? t.some_bad(bad.length) : t.all_good));
      if (s.work && (seen || (s.work.recent && s.work.state !== "done"))) parts.push(make("p", { class: s.work.state === "done" ? "soft" : "bad" }, s.work.state === "done" ? t.work_done : bad.length || !r ? t.work_failed : t.work_failed_fine));
      if (s.look_failed != null) parts.push(make("p", { class: "bad" }, t.look_failed));
      parts.push(make("ul", {}, ...bad.map(matter)));
      if (bad.some((m) => m.action.do === "repair")) {
        if (bad.some((m) => m.action.do === "decide")) parts.push(make("p", {}, t.decide_first));
        else parts.push(make("div", {}, button(t.repair, want({ do: "repair" }), "main"), make("p", { class: "soft" }, t.repair_why)));
      }
      if (r?.manual.length) parts.push(make("h2", {}, t.yours), make("p", { class: "soft" }, t.yours_why),
        make("ul", {}, ...r.manual.map((id) => make("li", { class: "row" }, make("span", {}, id), button(t.release, want({ do: "release", id }))))));
      const when = s.looked && new Date(s.looked * 1000).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });
      parts.push(make("div", { class: "buttons" }, button(t.look, want({ do: "look" }))));
      if (when) parts.push(make("p", { class: "soft" }, `${t.looked} ${when}`));
      // As in the terminal, with its own titles.
      const list = (title, lines) => (lines?.length ? [title, ...lines.map((l) => `  ${l}`), ""] : []);
      const said = [
        ...(s.look_failed != null ? [s.look_failed] : []),
        ...(s.work && s.work.state !== "done" && (seen || s.work.recent) ? [s.work.said] : []),
        ...(bad.length ? [...list("Checked:", r.checked), ...list("Probable cause (a guess, not checked):", r.guesses), ...list("What to do:", r.to_do)] : []),
      ].join("\n").trim();
      if (said) parts.push(make("details", {}, make("summary", {}, t.details), make("pre", {}, said)));
    }
    box.replaceChildren(...parts);
    const states = new Map(r?.apps ?? []);
    for (const [name, app] of apps) {
      const state = states.get(name);
      if (!state) {
        app.className = "app";
        app.querySelector("small").textContent = "";
        continue;
      }
      app.className = `app ${state}`;
      app.querySelector("small").textContent = t.states[state];
    }
  }

  async function refresh() {
    clearTimeout(clock);
    let s;
    try {
      s = await call("/api/state");
      if (s.old && !tired) {
        // Once: if it cannot even begin, a person has to ask again.
        tired = true;
        await call("/api/do", { do: "look" }).then(() => { tired = false; }, (e) => { if (e.message === "enter") throw e; });
        s = await call("/api/state");
      }
    } catch (e) {
      if (e.message === "enter") return start();
      s = null;
    }
    if (!box.isConnected && drawn) return;
    if (s?.busy && !s.looking) seen = true;
    const now = JSON.stringify(s);
    if (now !== drawn) {
      drawn = now;
      if (s) draw(s);
      else box.replaceChildren(make("p", { class: "bad", role: "alert" }, t.e_net), button(t.look, refresh));
    }
    if (!s || s.busy) clock = setTimeout(refresh, s ? 1000 : 5000);
  }
  return { box, refresh };
}

function home(s) {
  const apps = new Map(s.apps.map((a) => [a.name, make("a", { class: "app", href: a.url }, make("span", {}, a.name), make("small"))]));
  const how = status(apps);
  const device = (d) => make("li", { class: "row" },
    make("span", {}, d.name, make("br"), make("span", { class: "soft" }, `${t.added} ${day(d.added)}, ${t.used} ${day(d.used)}`)),
    button(t.remove, async () => {
      if (!confirm(t.remove_sure)) return;
      await call("/api/device/remove", { id: d.id });
      await start();
    }));
  show(
    how.box,
    make("section", {}, make("h2", {}, t.apps), s.apps.length
      ? make("div", { class: "apps" }, ...apps.values())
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
  how.refresh();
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
