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

const words = {
  es: ['Vamos a ponerme un nombre.', 'Créalo en duckdns.org y escríbelo aquí, con su clave. Allí la llaman token.', 'Nombre', 'Clave', 'Listo',
    'Este dibujo no me sirve.', 'Apunta otra vez con la cámara al que hay en la pantalla del servidor.'],
  en: ['Let\'s give me a name.', 'Make it at duckdns.org and write it here, with its key. They call it token.', 'Name', 'Key', 'Done',
    'I can\'t use this drawing.', 'Point the camera again at the one on the screen of the server.'],
};

function start() {
  const from = read(location.hash);
  // It does not stay in the history of the browser.
  history.replaceState(null, '', location.pathname);
  const lang = from?.lang ?? (navigator.language.startsWith('es') ? 'es' : 'en');
  document.documentElement.lang = lang;
  const [title, text, name, key, done, bad, again] = words[lang];
  const form = document.querySelector('form');
  document.querySelector('h1').textContent = from ? title : bad;
  document.querySelector('p').textContent = from ? text : again;
  form.hidden = !from;
  form.querySelectorAll('span').forEach((span, i) => { span.textContent = [name, key][i]; });
  form.querySelector('button').textContent = done;
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const [first, second] = form.querySelectorAll('input');
    const sealed = await seal(from.secret, first.value.trim().toLowerCase(), second.value.trim());
    second.value = '';
    location.replace(`http://${from.address}:8470/#${sealed}`);
  });
}
if (globalThis.document) start();
