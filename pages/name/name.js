// Gives the server its name (docs/specs/usb-install.md, R21 to R23, and start-on-a-computer.md, R2 to R6). From a
// drawing, the address of this page brings, after the `#`, the language, the address of the server at home and the
// secret of the drawing; a browser never sends that part. From a computer, a person writes the code of 20 signs of
// the screen, which says the address and makes the secret. The name and the key leave this browser encrypted, and
// only towards that address.
const encode = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const decode = (text) => Uint8Array.from(atob(text.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));

// Only an address of a home: the key must never go to the internet.
function atHome(address) {
  const parts = address.split('.');
  if (parts.length !== 4 || !parts.every((p) => /^(0|[1-9]\d{0,2})$/.test(p) && Number(p) < 256)) return false;
  const [a, b] = parts.map(Number);
  return a === 10 || (a === 172 && b >= 16 && b < 32) || (a === 192 && b === 168);
}

export function read(hash) {
  const [lang, address, secret, more] = hash.replace(/^#/, '').split('/');
  if (more !== undefined || !['es', 'en'].includes(lang) || !atHome(address ?? '')) return null;
  return /^[\w-]{43}$/.test(secret ?? '') ? { lang, address, secret } : null;
}

// `what`: so that a text of a drawing is never taken for one of a code.
export async function sealWith(bytes, what, name, key) {
  const once = crypto.getRandomValues(new Uint8Array(12));
  const with_ = await crypto.subtle.importKey('raw', bytes, 'AES-GCM', false, ['encrypt']);
  const how = { name: 'AES-GCM', iv: once, additionalData: new TextEncoder().encode(what) };
  const clear = new TextEncoder().encode(JSON.stringify({ name, key }));
  const sealed = new Uint8Array(await crypto.subtle.encrypt(how, with_, clear));
  return encode(new Uint8Array([...once, ...sealed]));
}
export const seal = (secret, name, key) => sealWith(decode(secret), 'odiseus-name-1', name, key);

// The code of 20 signs (R3 and R4). It is 100 bits: 26 say the address of the server at home, and 74 are random.
// `src/code.rs` writes it, and both make the same key from the random bits.
const SIGNS = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
export const LONG = 20;

// As people write it: capitals and spaces do not matter, and what looks like another sign is read as it.
export const tidy = (text) => text.toUpperCase().replace(/[\s-]/g, '').replace(/O/g, '0').replace(/[IL]/g, '1');
export const grouped = (text) => tidy(text).match(/.{1,4}/g)?.join(' ') ?? '';

// `null` if it is not a code, or its address is not of a home: the key must never go to the internet.
export function readCode(code) {
  const signs = tidy(code);
  if (signs.length !== LONG || [...signs].some((s) => !SIGNS.includes(s))) return null;
  const all = [...signs].reduce((n, s) => n * 32n + BigInt(SIGNS.indexOf(s)), 0n);
  const random = all & ((1n << 74n) - 1n), place = Number(all >> 74n), kind = place >>> 24, rest = place & 0xffffff;
  const [b, c, d] = [rest >>> 16, (rest >>> 8) & 255, rest & 255];
  let address = null;
  if (kind === 0 && b === 0) address = `192.168.${c}.${d}`;
  else if (kind === 1 && b < 16) address = `172.${16 + b}.${c}.${d}`;
  else if (kind === 2) address = `10.${b}.${c}.${d}`;
  return address && { address, random };
}

// It takes a moment on purpose: whoever records the network at home cannot try codes.
export async function keyOf({ address, random }) {
  const bytes = Uint8Array.from({ length: 10 }, (_, i) => Number((random >> BigInt(8 * (9 - i))) & 255n));
  const salt = new Uint8Array([...new TextEncoder().encode('odiseus-code-1'), ...address.split('.').map(Number)]);
  const from = await crypto.subtle.importKey('raw', bytes, 'PBKDF2', false, ['deriveBits']);
  return new Uint8Array(await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: 600000 }, from, 256));
}

// What people write or paste: `Marea.duckdns.org` is also right.
export const cleanName = (text) => text.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/\.duckdns\.org\/?$/, '');
export const isName = (text) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(text);
export const isKey = (text) => /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(text.trim());

const words = {
  es: {
    hello: ['Vamos a ponerme un nombre.', ['Así me encuentras siempre, desde cualquier móvil de casa.']], begin: 'Empezar',
    enter: ['Abre DuckDNS.', ['Es una web gratuita que guarda mi nombre.', 'Entra con tu cuenta de Google y vuelve aquí.']], open: 'Abrir DuckDNS', inside: 'Ya he entrado',
    name: ['¿Cómo me llamo?', ['Elige un nombre corto, sin espacios.']], also: 'Escríbelo también en DuckDNS y pulsa **add domain**.', made: 'Ya está', name_: 'Nombre',
    badName: 'Solo letras, números y guiones, sin espacios ni acentos.',
    key: ['Pega la clave.', ['En DuckDNS la llaman **token**. Cópiala entera.']], secret: 'Es solo para mí: sale de tu móvil cifrada.', done: 'Listo', key_: 'Mantén pulsado y pega',
    badKey: 'La clave no es esa. Suele pasar si se copia a medias: son 36 letras y números, con guiones.', back: 'Volver',
    code: ['Escribe el código.', ['Está en la pantalla del servidor. Da igual con espacios o sin ellos.']], codeName: 'Código', next: 'Seguir', noCode: 'No veo ningún código', changeCode: 'Cambiar el código', drawing: 'Si allí ves un dibujo, apunta a él con la cámara.', badCode: 'Ese código no es correcto. Míralo otra vez.',
    nocode: ['¿No ves el código?', ['La pantalla del servidor enseña un código mientras no tiene nombre.', 'Si enseña un dibujo, apunta a él con la cámara del móvil.']],
    all: ['Ponme un nombre.', []], first: '**Abre DuckDNS**, entra con tu cuenta y crea un nombre corto.', second: '**Cópialo aquí**, con su clave. Allí la llaman **token**.', keyName: 'Clave', pasted: 'Pégala entera', ready: 'Ya está',
    secretPc: 'La clave es solo para mí: sale de aquí cifrada.', again: { 'no-name': 'No encuentro ese nombre. Mira que esté igual en DuckDNS.', 'no-key': 'La clave no es esa. Pégala otra vez.', 'no-internet': 'No llego a internet. Mira que el router funcione y prueba otra vez.', old: 'Ese código ya no vale. Escribe el que hay ahora en la pantalla.' },
    bad: ['Este dibujo ya no vale.', ['Dura 30 minutos y sirve una sola vez.', 'Mira la otra pantalla y apunta con la cámara al dibujo que hay ahora.']],
  },
  en: {
    hello: ['Let\'s give me a name.', ['That is how you will always find me, from any phone at home.']], begin: 'Start',
    enter: ['Open DuckDNS.', ['It is a free website that keeps my name.', 'Sign in with your Google account and come back here.']], open: 'Open DuckDNS', inside: 'I am in',
    name: ['What is my name?', ['Choose a short name, without spaces.']], also: 'Write it in DuckDNS too, and press **add domain**.', made: 'That\'s it', name_: 'Name',
    badName: 'Only letters, numbers and hyphens, without spaces or accents.',
    key: ['Paste the key.', ['DuckDNS calls it **token**. Copy it whole.']], secret: 'It is only for me: it leaves your phone encrypted.', done: 'Done', key_: 'Hold down and paste',
    badKey: 'That is not the key. It often happens when only part is copied: it has 36 letters and numbers, with hyphens.', back: 'Back',
    code: ['Write the code.', ['It is on the screen of the server. With or without spaces.']], codeName: 'Code', next: 'Continue', noCode: 'I see no code', changeCode: 'Change the code', drawing: 'If you see a drawing there, point the camera at it.', badCode: 'That is not the code. Look at it again.',
    nocode: ['No code to see?', ['The screen of the server shows a code while it has no name.', 'If it shows a drawing, point the camera of your phone at it.']],
    all: ['Give me a name.', []], first: '**Open DuckDNS**, sign in with your account and make a short name.', second: '**Copy it here**, with its key. They call it **token**.', keyName: 'Key', pasted: 'Paste it whole', ready: 'That\'s it',
    secretPc: 'The key is only for me: it leaves here encrypted.', again: { 'no-name': 'I can\'t find that name. Check that it is the same in DuckDNS.', 'no-key': 'That is not the key. Paste it again.', 'no-internet': 'I can\'t reach the internet. Check that the router works and try again.', old: 'That code no longer works. Write the one on the screen now.' },
    bad: ['This drawing no longer works.', ['It lasts 30 minutes and works once.', 'Look at the other screen and point the camera at the drawing it has now.']],
  },
};

const LIFE = 30 * 60 * 1000;
// A phone can forget this page while DuckDNS is open. It is kept only in this tab, and never the key.
function keep(what) {
  try {
    if (what) sessionStorage.setItem('odiseus', JSON.stringify(what));
    else sessionStorage.removeItem('odiseus');
  } catch { /* Without it, there is another drawing. */ }
}
function kept() {
  try {
    const what = JSON.parse(sessionStorage.getItem('odiseus'));
    const good = what?.code !== undefined ? readCode(what.code) : read(`#${what?.lang}/${what?.address}/${what?.secret}`);
    return what && Date.now() < what.end && good ? what : null;
  } catch { return null; }
}

export const onComputer = ({ userAgent = '', maxTouchPoints = 0 }) => !/Android|iPhone|iPad|iPod|Mobile/.test(userAgent) && !(/Macintosh/.test(userAgent) && maxTouchPoints > 1);

// What to show when the page is opened: the drawing of a phone, the code of a computer, or what was left.
export function opened(hash, saved) {
  const from = read(hash);
  if (from) return { ...from, step: 'hello', name: '', end: Date.now() + LIFE };
  // The server at home sends back who wrote a name or a key that is not right.
  const back = /^#back\/(no-name|no-key|no-internet|old)$/.exec(hash)?.[1];
  if (back) {
    if (!saved?.code) return { step: 'code', again: 'old' };
    return back === 'old' ? { lang: saved.lang, step: 'code', again: back } : { ...saved, again: back };
  }
  // A drawing that cannot be read.
  if (!/^(#(es|en)?)?$/.test(hash)) return saved ?? { step: 'bad' };
  // A code with a wrong sign can still be a code, of another address: it is shown again, to correct it.
  if (saved?.code) return { ...saved, step: 'code', again: undefined };
  return saved ?? { step: 'code', lang: /^#(es|en)$/.exec(hash)?.[1] };
}

// The code in groups, with the cursor after the same sign as before.
export function regrouped(value, cursor) {
  const text = grouped(value), before = tidy(value.slice(0, cursor)).length;
  return { text, cursor: Math.min(text.length, before && before + Math.floor((before - 1) / 4)) };
}

function start() {
  const hash = location.hash, computer = onComputer(navigator);
  // It does not stay in the history of the browser.
  history.replaceState(null, '', location.pathname);
  const now = opened(hash, kept());
  // A computer has room for the name and the key at once.
  const asks = () => (computer ? 'all' : 'key');
  // On a phone each thing has its screen: a name that is not found is written again.
  if (now.again && now.step !== 'code') now.step = !computer && now.again === 'no-name' ? 'name' : asks();
  const lang = now.lang ?? (navigator.language.startsWith('es') ? 'es' : 'en');
  const text = words[lang];
  document.documentElement.lang = lang;
  const main = document.querySelector('main'), logo = Object.assign(new Image(), { src: 'odiseus.svg', alt: 'Odiseus', className: 'name' });
  let sea;

  // `**` stands out. Nothing that is written here is ever read as HTML.
  const part = (tag, said, more = {}) => {
    const it = Object.assign(document.createElement(tag), more);
    said.split('**').forEach((piece, i) => it.append(i % 2 ? Object.assign(document.createElement('b'), { textContent: piece }) : piece));
    return it;
  };
  const button = (said, act, second) => part('button', said, { type: 'button', className: second ? 'second' : '', onclick: act });
  const end = (...buttons) => { const it = part('div', '', { className: 'end' }); it.append(...buttons); return it; };
  const go = (step) => { now.step = step; now.again = undefined; keep(now.secret || now.code ? now : null); show(); };
  // The ship comes out of the water with each sign of the code (R16).
  const risen = (part_) => { main.dataset.rise = part_; sea?.(); };
  const send = async (name, key_) => {
    let to;
    if (now.code) {
      const from = readCode(now.code);
      to = `http://${from.address}:8470/#c.${await sealWith(await keyOf(from), 'odiseus-code-1', name, key_)}`;
      // The code and the name stay here, to write the key again if it is not right; the key is never kept.
      keep(now);
    } else {
      to = `http://${now.address}:8470/#${await seal(now.secret, name, key_)}`;
      keep(null);
    }
    for (const field of main.querySelectorAll('input')) field.value = '';
    location.replace(to);
  };
  const input = (more) => Object.assign(document.createElement('input'), { autocapitalize: 'off', autocomplete: 'off', spellcheck: false, ...more });
  const field = (it, tail = '') => { const box = part('label', '', { className: 'field' }); box.append(it, tail); return box; };
  const wrongly = () => part('p', now.again ? text.again[now.again] : '', { className: 'wrong', role: 'alert' });
  const link = (second) => Object.assign(part('a', text.open), { href: 'https://www.duckdns.org/', target: '_blank', rel: 'noopener noreferrer', className: second ? 'second' : '' });
  // A form, so that the keyboard of the phone can also go on.
  const form = (entry, tail, after, said, act, back) => {
    const it = document.createElement('form');
    const wrong = wrongly();
    Object.assign(entry, { autocapitalize: 'off', enterKeyHint: 'done', autocomplete: 'off', spellcheck: false });
    it.append(field(entry, tail), wrong, ...after, end(part('button', said), button(text.back, back, true)));
    it.onsubmit = async (event) => { event.preventDefault(); wrong.textContent = await act(entry.value) ?? ''; };
    return it;
  };
  // The code can always be corrected.
  const other = () => button(text.changeCode, () => go('code'), true);
  const steps = {
    bad: () => [],
    code: () => {
      const it = document.createElement('form'), wrong = wrongly();
      const entry = input({ className: 'code', ariaLabel: text.codeName, maxLength: 40, enterKeyHint: 'go', placeholder: '···· ···· ···· ···· ····', value: grouped(now.code ?? '') });
      const next = part('button', text.next, { disabled: true });
      const look = () => {
        const signs = tidy(entry.value).length;
        next.disabled = !readCode(entry.value);
        wrong.textContent = signs >= LONG && next.disabled ? text.badCode : now.again ? text.again[now.again] : '';
        return Math.min(1, signs / LONG);
      };
      entry.oninput = () => {
        const { text: written, cursor } = regrouped(entry.value, entry.selectionStart);
        entry.value = written;
        entry.setSelectionRange(cursor, cursor);
        now.again = undefined;
        risen(look());
      };
      main.dataset.rise = look();
      it.append(field(entry), wrong, end(next, button(text.noCode, () => go('nocode'), true)));
      it.onsubmit = (event) => {
        event.preventDefault();
        if (!readCode(entry.value)) return;
        Object.assign(now, { code: tidy(entry.value), name: now.name ?? '', end: Date.now() + LIFE });
        go(computer ? 'all' : 'enter');
      };
      return [it];
    },
    nocode: () => [end(button(text.back, () => go('code')))],
    hello: () => [end(button(text.begin, () => go(computer ? 'all' : 'enter')))],
    all: () => {
      const it = document.createElement('form'), wrong = wrongly();
      const name = input({ value: now.name, ariaLabel: text.name_, maxLength: 80 });
      const key_ = input({ placeholder: text.pasted, ariaLabel: text.keyName, maxLength: 80 });
      const steps_ = document.createElement('ol');
      steps_.append(...[text.first, text.second].map((said) => { const li = document.createElement('li'); li.append(part('div', said)); return li; }));
      it.append(steps_, part('p', text.name_, { className: 'label' }), field(name, '.duckdns.org'), part('p', text.keyName, { className: 'label' }), field(key_), wrong, part('p', text.secretPc),
        end(link(false), part('button', text.ready, { className: 'second' })));
      it.onsubmit = async (event) => {
        event.preventDefault();
        const chosen = cleanName(name.value);
        if (!isName(chosen)) return void (wrong.textContent = text.badName);
        if (!isKey(key_.value)) return void (wrong.textContent = text.badKey);
        if (Date.now() >= now.end) return void show();
        now.name = chosen;
        await send(chosen, key_.value.trim());
      };
      if (now.code) it.querySelector('.end').append(other());
      return [it];
    },
    enter: () => [end(
      Object.assign(part('a', text.open), { href: 'https://www.duckdns.org/', target: '_blank', rel: 'noopener noreferrer', onclick: () => setTimeout(() => go('name'), 300) }),
      button(text.inside, () => go('name'), true),
      ...(now.code ? [other()] : []),
    )],
    name: () => [form(Object.assign(document.createElement('input'), { value: now.name, ariaLabel: text.name_, maxLength: 80 }), '.duckdns.org', [part('p', text.also)], text.made, (value) => {
      const name = cleanName(value);
      if (!isName(name)) return text.badName;
      now.name = name;
      go('key');
    }, () => go('enter'))],
    key: () => [form(Object.assign(document.createElement('input'), { placeholder: text.key_, ariaLabel: text.key[0], maxLength: 80 }), '', [part('p', text.secret)], text.done, async (value) => {
      if (!isKey(value)) return text.badKey;
      if (Date.now() >= now.end) return void show();
      await send(now.name, value.trim());
    }, () => go('name'))],
  };
  function show() {
    // A code that ended is written again; a drawing is pointed at again.
    if (now.end && Date.now() >= now.end) {
      Object.assign(now, now.code ? { step: 'code', code: undefined, again: 'old', end: undefined } : { step: 'bad' });
      keep(null);
    }
    const [title, said] = text[now.step];
    main.dataset.ship = now.step === 'bad' ? 'no' : '';
    main.dataset.rise = 1;
    // A phone may also be in front of a drawing, of a server that has no code.
    const more = now.step === 'code' && !computer ? [text.drawing] : [];
    main.replaceChildren(logo, part('h1', title, { tabIndex: -1 }), ...[...said, ...more].map((p) => part('p', p)), ...steps[now.step]());
    sea?.();
    // Where something is written at once, the keyboard is there.
    (main.querySelector('input.code') ?? main.querySelector('h1')).focus();
  }
  if (computer) main.dataset.computer = '';
  keep(now.secret || now.code ? now : null);
  show();
  if (now.end) setTimeout(show, now.end - Date.now());
  // Last, and only if it arrives: without its drawing, the page works the same.
  import('./scene.js').then(({ under }) => { sea = under(main); }).catch(() => {});
}
if (globalThis.document) {
  // Another drawing opened in the same tab.
  addEventListener('hashchange', () => location.reload());
  start();
}
