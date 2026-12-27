// Gives the server its name (docs/specs/usb-install.md, R21 to R23). The address of this page brings, after the
// `#`, the language, the address of the server at home and the secret of its drawing. A browser never sends that
// part. The name and the key leave this phone encrypted with that secret, and only towards that address.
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

export async function seal(secret, name, key) {
  const once = crypto.getRandomValues(new Uint8Array(12));
  const with_ = await crypto.subtle.importKey('raw', decode(secret), 'AES-GCM', false, ['encrypt']);
  const how = { name: 'AES-GCM', iv: once, additionalData: new TextEncoder().encode('odiseus-name-1') };
  const clear = new TextEncoder().encode(JSON.stringify({ name, key }));
  const sealed = new Uint8Array(await crypto.subtle.encrypt(how, with_, clear));
  return encode(new Uint8Array([...once, ...sealed]));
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
    bad: ['Este dibujo ya no vale.', ['Dura 30 minutos y sirve una sola vez.', 'Mira la otra pantalla y apunta con la cámara al dibujo que hay ahora.']],
  },
  en: {
    hello: ['Let\'s give me a name.', ['That is how you will always find me, from any phone at home.']], begin: 'Start',
    enter: ['Open DuckDNS.', ['It is a free website that keeps my name.', 'Sign in with your Google account and come back here.']], open: 'Open DuckDNS', inside: 'I am in',
    name: ['What is my name?', ['Choose a short name, without spaces.']], also: 'Write it in DuckDNS too, and press **add domain**.', made: 'That\'s it', name_: 'Name',
    badName: 'Only letters, numbers and hyphens, without spaces or accents.',
    key: ['Paste the key.', ['DuckDNS calls it **token**. Copy it whole.']], secret: 'It is only for me: it leaves your phone encrypted.', done: 'Done', key_: 'Hold down and paste',
    badKey: 'That is not the key. It often happens when only part is copied: it has 36 letters and numbers, with hyphens.', back: 'Back',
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
    return what && Date.now() < what.end && read(`#${what.lang}/${what.address}/${what.secret}`) ? what : null;
  } catch { return null; }
}

function start() {
  const from = read(location.hash);
  // It does not stay in the history of the browser.
  history.replaceState(null, '', location.pathname);
  const now = from ? { ...from, step: 'hello', name: '', end: Date.now() + LIFE } : kept() ?? { step: 'bad' };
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
  const go = (step) => { now.step = step; keep(now); show(); };
  // A form, so that the keyboard of the phone can also go on.
  const form = (field, tail, after, said, act, back) => {
    const it = document.createElement('form');
    const wrong = part('p', '', { className: 'wrong', role: 'alert' });
    Object.assign(field, { autocapitalize: 'off', enterKeyHint: 'done', autocomplete: 'off', spellcheck: false });
    const box = part('label', '', { className: 'field' });
    box.append(field, tail);
    it.append(box, wrong, ...after, end(part('button', said), button(text.back, back, true)));
    it.onsubmit = async (event) => { event.preventDefault(); wrong.textContent = await act(field.value) ?? ''; };
    return it;
  };
  const steps = {
    bad: () => [],
    hello: () => [end(button(text.begin, () => go('enter')))],
    enter: () => [end(
      Object.assign(part('a', text.open), { href: 'https://www.duckdns.org/', target: '_blank', rel: 'noopener noreferrer', onclick: () => setTimeout(() => go('name'), 300) }),
      button(text.inside, () => go('name'), true),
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
      const sealed = await seal(now.secret, now.name, value.trim());
      keep(null);
      main.querySelector('input').value = '';
      location.replace(`http://${now.address}:8470/#${sealed}`);
    }, () => go('name'))],
  };
  function show() {
    if (now.end && Date.now() >= now.end) { now.step = 'bad'; keep(null); }
    const [title, said] = text[now.step];
    main.dataset.ship = now.step === 'bad' ? 'no' : '';
    main.replaceChildren(logo, part('h1', title, { tabIndex: -1 }), ...said.map((p) => part('p', p)), ...steps[now.step]());
    sea?.();
    main.querySelector('h1').focus();
  }
  keep(now.secret ? now : null);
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
