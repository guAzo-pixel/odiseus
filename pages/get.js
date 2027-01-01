// The page where Odiseus is downloaded (docs/specs/usb-install.md, P9 and P10). What changes with each release
// is only in release.json: its version, and the SHA-256 of its two files. Without a version there is no download.
const home = 'https://github.com/guAzo-pixel/odiseus';
const files = { windows: 'Odiseus.exe', image: 'odiseus-usb.img' };

export function ready(release) {
  return /^\d+\.\d+\.\d+$/.test(release?.version ?? '') && Object.keys(files).every((k) => /^[0-9a-f]{64}$/.test(release[k] ?? ''));
}
export const link = (release, which) => `${home}/releases/download/v${release.version}/${files[which]}`;

export function device({ userAgent = '', maxTouchPoints = 0 }) {
  if (/Android|iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1)) return 'phone';
  return /Macintosh/.test(userAgent) ? 'mac' : 'windows';
}

// Servers before 0.9.0 show only a drawing: there is no code to write (docs/specs/start-on-a-computer.md, R2).
export const hasCode = (release) => { const [major, minor] = release.version.split('.').map(Number); return major > 0 || minor >= 9; };

const names = ['hello', 'warning', 'open', 'help', 'sha', 'take', 'image', 'flash', 'start'];
// `#es/warning`: the language and the step.
export function read(hash, language) {
  const [lang, step] = hash.replace(/^#/, '').split('/');
  return { lang: Object.hasOwn(words, lang) ? lang : /^es\b/i.test(language) ? 'es' : 'en', step: names.includes(step) ? step : 'hello' };
}

// `**` stands out. A step is: title, sentences, steps in order.
export const words = {
  es: {
    other: 'English', installed: 'Ya lo he instalado',
    hello: ['Hola. Soy Odiseus.', ['Convierto un ordenador en la casa de tus fotos, tus películas y tus archivos.', 'Solo hace falta un **USB de 2 GB o más**. Lo que tenga se borrará.']],
    only: 'Versión {version}, para Windows 10 y 11. **Descárgame solo desde aquí.**',
    phone: 'Un USB no se prepara desde el móvil. **Abre esta página en un ordenador** con Windows o Mac.',
    windows: 'Descargar para Windows', mac: 'Tengo un Mac', macFirst: 'Empezar en este Mac', windowsSecond: 'Tengo Windows', send: 'Enviarme la página', see: 'Ver cómo se hace',
    soon: ['Todavía no he zarpado.', ['Aquí podrás descargarme muy pronto. Solo hará falta un USB.']], project: 'Ver el proyecto',
    lost: ['No encuentro mi descarga.', ['Puede ser tu internet. Prueba otra vez, o búscame en mi página de GitHub.']], again: 'Probar otra vez',
    warning: ['Windows te va a avisar.', ['Sale una ventana azul porque soy nuevo y todavía no llevo firma. No es que haya encontrado algo malo: es que **aún no me conoce**.'],
      ['Abre **Odiseus.exe**, en tus descargas.', 'Pulsa **Más información** y luego **Ejecutar de todas formas**.', 'Windows pide permiso para hacer cambios. Di que **Sí**: hace falta para grabar el USB.']],
    draw: ['Windows protegió su PC', 'Más información', 'No ejecutar', 'Ejecutar de todas formas'],
    opened: 'Ya se ha abierto', stuck: 'No me deja', check: 'Comprobar la descarga',
    open: ['Sigue en mi ventana.', ['Ahí te lo cuento todo, paso a paso. Esta página ya la puedes cerrar.']],
    help: ['No quites ninguna protección.', ['Si tu navegador ha parado la descarga, búscala en su lista y elige conservarla.', 'Si Windows no te enseña **Ejecutar de todas formas**, ese ordenador solo admite programas con firma. Déjalo así: usa otro ordenador, o prepara el USB con otro programa gratuito.']],
    etcher: 'Usar el otro programa',
    sha: ['Comprueba que soy yo.', ['No es obligatorio. Cada archivo tiene una huella, que se llama SHA-256. La de **{file}** tiene que ser igual que esta:']],
    terminal: 'Para ver la del tuyo, abre Terminal en la carpeta de tus descargas y escribe:',
    shaNo: 'Si no es igual, borra el archivo y descárgalo otra vez desde aquí.', back: 'Volver',
    take: ['Descarga dos cosas.', ['**Lo que va dentro del USB**, y **balenaEtcher**, el programa gratuito que lo graba.', 'Son archivos distintos: el mío, solo desde esta página; el suyo, solo desde la suya.']],
    mine: 'Descargar mi archivo', etcherPage: 'Abrir balenaEtcher', have: 'Ya tengo los dos',
    flash: ['Graba el USB.', [],
      ['Enchufa el USB y abre **balenaEtcher**.', 'Pulsa **Flash from file** y elige **odiseus-usb.img**.', 'Pulsa **Select target** y marca tu USB. Mira bien el nombre y el tamaño: **se borrará todo lo que tenga**.', 'Pulsa **Flash!** y espera. Te pedirá permiso, o la contraseña de tu ordenador.', 'Si el Mac dice que no puede leer el disco, elige **Expulsar**. Nunca **Inicializar**.']],
    flashed: 'Ya está grabado',
    start: ['Llévale el USB.', ['Con el otro ordenador apagado, ponle el USB y el cable de internet. Enciéndelo y pulsa enseguida, muchas veces, su tecla:']],
    keys: [['HP', '**Esc** y luego **F9**'], ['Dell, Lenovo, Acer, Toshiba', '**F12**'], ['Asus', '**F8**, o **Esc** si es un portátil'], ['MSI', '**F11**'], ['Otra', '**F12**, F11, F9, F8 o Esc']],
    list: 'Saldrá una lista. Elige la línea que diga **USB**. Allí sigo yo.', done: 'Hecho',
  },
  en: {
    other: 'Español', installed: 'I have already installed it',
    hello: ['Hello. I am Odiseus.', ['I turn a computer into the home of your photos, your films and your files.', 'All it takes is a **USB stick of 2 GB or more**. What is on it will be erased.']],
    only: 'Version {version}, for Windows 10 and 11. **Download me only from here.**',
    phone: 'A stick cannot be prepared from a phone. **Open this page on a computer** with Windows or a Mac.',
    windows: 'Download for Windows', mac: 'I have a Mac', macFirst: 'Start on this Mac', windowsSecond: 'I have Windows', send: 'Send me the page', see: 'See how it is done',
    soon: ['I have not set sail yet.', ['You will be able to download me here very soon. All it will take is a USB stick.']], project: 'See the project',
    lost: ['I cannot find my download.', ['It may be your internet. Try again, or look for me on my GitHub page.']], again: 'Try again',
    warning: ['Windows will warn you.', ['A blue window comes up because I am new and not signed yet. It has not found anything bad: it just **does not know me yet**.'],
      ['Open **Odiseus.exe**, in your downloads.', 'Press **More info** and then **Run anyway**.', 'Windows asks for permission to make changes. Say **Yes**: it is needed to write the stick.']],
    draw: ['Windows protected your PC', 'More info', 'Don\'t run', 'Run anyway'],
    opened: 'It has opened', stuck: 'It won\'t let me', check: 'Check the download',
    open: ['Go on in my window.', ['I explain everything there, step by step. You can close this page now.']],
    help: ['Do not turn off any protection.', ['If your browser stopped the download, find it in its list and choose to keep it.', 'If Windows does not show **Run anyway**, that computer only takes signed programs. Leave it like that: use another computer, or prepare the stick with another free program.']],
    etcher: 'Use the other program',
    sha: ['Check that it is me.', ['You do not have to. Each file has a fingerprint, called SHA-256. The one of **{file}** must be the same as this:']],
    terminal: 'To see the one of yours, open Terminal in the folder of your downloads and type:',
    shaNo: 'If it is not the same, delete the file and download it again from here.', back: 'Back',
    take: ['Download two things.', ['**What goes inside the stick**, and **balenaEtcher**, the free program that writes it.', 'They are different files: mine, only from this page; theirs, only from theirs.']],
    mine: 'Download my file', etcherPage: 'Open balenaEtcher', have: 'I have both',
    flash: ['Write the stick.', [],
      ['Plug in the stick and open **balenaEtcher**.', 'Press **Flash from file** and choose **odiseus-usb.img**.', 'Press **Select target** and tick your stick. Look well at its name and size: **everything on it will be erased**.', 'Press **Flash!** and wait. It will ask for permission, or for the password of your computer.', 'If the Mac says that it cannot read the disk, choose **Eject**. Never **Initialize**.']],
    flashed: 'It is written',
    start: ['Take the stick to it.', ['With the other computer off, put in the stick and the internet cable. Turn it on and press its key at once, many times:']],
    keys: [['HP', '**Esc** and then **F9**'], ['Dell, Lenovo, Acer, Toshiba', '**F12**'], ['Asus', '**F8**, or **Esc** if it is a laptop'], ['MSI', '**F11**'], ['Another', '**F12**, F11, F9, F8 or Esc']],
    list: 'A list will come up. Choose the line that says **USB**. I go on from there.', done: 'Done',
  },
};

// The steps with more to read than room for the ship.
const long = ['warning', 'flash', 'start'];

async function start() {
  const main = document.querySelector('main'), on = device(navigator);
  const release = await fetch('release.json', { cache: 'no-cache' }).then((r) => r.json()).catch(() => null);
  let sea, now;

  // Nothing that is written here is ever read as HTML.
  const part = (tag, said, more = {}) => {
    const it = Object.assign(document.createElement(tag), more);
    said.split('**').forEach((piece, i) => it.append(i % 2 ? Object.assign(document.createElement('b'), { textContent: piece }) : piece));
    return it;
  };
  const box = (tag, className, ...inside) => { const it = Object.assign(document.createElement(tag), { className }); it.append(...inside); return it; };
  const out = (said, href, more) => Object.assign(document.createElement('a'), { textContent: said, href, target: '_blank', rel: 'noopener noreferrer', ...more });
  const go = (step) => { location.hash = `${now.lang}/${step}`; };
  const button = (said, step, second = true) => part('button', said, { type: 'button', className: second ? 'second' : '', onclick: typeof step === 'string' ? () => go(step) : step });
  // It downloads without leaving the page, and then goes on.
  const download = (said, which, step, second = false) => Object.assign(document.createElement('a'), {
    textContent: said, href: link(release, which), className: second ? 'second' : '', onclick: () => { if (step) setTimeout(() => go(step), 400); },
  });

  // Who has installed goes on to give the server its name.
  const named = () => hasCode(release) && Object.assign(document.createElement('a'), { textContent: words[now.lang].installed, href: `name/#${now.lang}`, className: 'second' });

  function window_(text) {
    const [title, more, no, yes] = text.draw, line = (said, name = '') => box('span', name, said);
    const it = box('div', 'warning', box('div', '', box('strong', '', title), line(more, 'here'), line(no, 'off')), box('div', '', box('strong', '', title), line('Odiseus.exe'), line(yes, 'off here')));
    it.setAttribute('aria-hidden', 'true');
    return it;
  }

  const print = (t, which) => [[
    part('code', release[which]), part('p', t.terminal, { className: 'small' }),
    part('code', on === 'mac' ? `shasum -a 256 ${files[which]}` : `certutil -hashfile ${files[which]} SHA256`), part('p', t.shaNo, { className: 'small' }),
  ], [button(t.back, which === 'windows' ? 'warning' : 'take')]];

  // What comes after the sentences of each step, and its buttons.
  const steps = {
    soon: () => [[], [out(words[now.lang].project, home, { className: 'second' })]],
    lost: (t) => [[], [button(t.again, () => location.reload(), false), out(t.project, `${home}/releases`, { className: 'second' })]],
    hello: (t) => {
      if (on === 'phone') {
        const send = navigator.share && button(t.send, () => navigator.share({ title: 'Odiseus', url: location.href.split('#')[0] }).catch(() => {}), false);
        return [[part('p', t.phone, { className: 'small' })], [send, button(t.see, 'warning'), named()].filter(Boolean)];
      }
      const only = part('p', t.only.replace('{version}', release.version), { className: 'small' });
      return [[only], [...(on === 'mac' ? [button(t.macFirst, 'take', false), download(t.windowsSecond, 'windows', 'warning', true)] : [download(t.windows, 'windows', 'warning'), button(t.mac, 'take')]), named()].filter(Boolean)];
    },
    warning: (t) => [[window_(t)], [button(t.opened, 'open', false), button(t.stuck, 'help'), button(t.check, 'sha')]],
    open: (t) => [[], [button(t.back, 'warning')]],
    help: (t) => [[], [button(t.etcher, 'take', false), button(t.back, 'warning')]],
    sha: (t) => print(t, 'windows'),
    image: (t) => print(t, 'image'),
    take: (t) => [[], [download(t.mine, 'image'), out(t.etcherPage, 'https://etcher.balena.io/', { className: 'second' }), button(t.have, 'flash'), button(t.check, 'image')]],
    flash: (t) => [[], [button(t.flashed, 'start', false), button(t.back, 'take')]],
    start: (t) => [[box('dl', '', ...t.keys.flatMap(([who, key]) => [part('dt', who), part('dd', key)])), part('p', t.list)], [button(t.back, 'flash')]],
  };

  function show(first) {
    now = read(location.hash, navigator.language);
    const text = words[now.lang];
    let { step } = now;
    // Before the first release, and when its file does not arrive.
    if (!release) step = 'lost';
    else if (!ready(release)) step = 'soon';
    const [title, said, order] = text[step === 'image' ? 'sha' : step], [more, buttons] = steps[step](text);
    document.documentElement.lang = now.lang;
    main.toggleAttribute('data-long', long.includes(step));
    main.dataset.ship = ['lost', 'soon', 'help', 'warning'].includes(step) ? 'no' : '';
    const other = now.lang === 'es' ? 'en' : 'es';
    const top = box('div', 'top', Object.assign(new Image(), { src: 'name/odiseus.svg', alt: 'Odiseus', className: 'name' }),
      part('button', text.other, { type: 'button', className: 'second', lang: other, onclick: () => { location.replace(`#${other}/${now.step}`); } }));
    main.replaceChildren(top, part('h1', title, { tabIndex: -1 }), ...said.map((p) => part('p', p.replace('{file}', files[step === 'image' ? 'image' : 'windows']))), ...(order ? [box('ol', '', ...order.map((p) => box('li', '', part('div', p))))] : []), ...more, box('div', 'end', ...buttons));
    scrollTo(0, 0);
    sea?.();
    if (!first) main.querySelector('h1').focus();
  }
  addEventListener('hashchange', () => show());
  show(true);
  // Last, and only if it arrives: without its drawing, the page works the same.
  import('./name/scene.js').then(({ scene }) => {
    const canvas = document.createElement('canvas'), wide = matchMedia('(min-width: 900px) and (min-height: 560px)');
    canvas.setAttribute('aria-hidden', 'true');
    document.body.prepend(canvas);
    sea = scene(canvas, () => {
      const end = main.querySelector('.end').getBoundingClientRect(), afloat = main.dataset.ship !== 'no';
      // With room, the ship is beside the words, and everything that is read or pressed stays over the water.
      if (wide.matches) return { above: 60, below: Math.max(innerHeight * 0.72, end.bottom + 30) + 44, afloat, at: 0.74 };
      return { above: main.querySelector('.end').previousElementSibling.getBoundingClientRect().bottom, below: end.top, afloat };
    });
  }).catch(() => {});
}
if (globalThis.document) start();
