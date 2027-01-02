// Takes the encrypted text to the server, and says how it goes. It cannot read it: the secret stayed in the
// page of the project. With a code of a computer (`c.` before the text), a wrong name or key goes back there,
// where the code and the name still are.
const PROJECT = 'https://guazo-pixel.github.io/odiseus/name/';
const AGAIN = ['no-name', 'no-key', 'no-internet', 'old'];
const spanish = document.documentElement.lang === 'es';
const words = {
  waiting: ['Mira la otra pantalla.', 'Ahí te digo cómo seguir.',
    'Look at the other screen.', 'It says how to go on.'],
  trying: ['Estoy probando el nombre.', 'Son unos segundos.',
    'I am trying the name.', 'It takes some seconds.'],
  working: ['Ya tengo nombre.', 'Me estoy preparando. Tardo unos minutos, y al terminar la otra pantalla te dice cómo seguir.',
    'I have a name.', 'I am getting ready. It takes some minutes, and at the end the other screen says how to go on.'],
  'no-name': ['No encuentro ese nombre.', 'Mira que lo hayas escrito igual en los dos sitios. Hay un dibujo nuevo en la otra pantalla: apunta otra vez.',
    'I can\'t find that name.', 'Check that you wrote it the same in both places. There is a new drawing on the other screen: point at it again.'],
  'no-key': ['La clave no es esa.', 'Suele pasar si se copia a medias, o si el nombre es de otra persona. Hay un dibujo nuevo en la otra pantalla: apunta otra vez.',
    'That is not the key.', 'It often happens when only part is copied, or when the name is somebody else\'s. There is a new drawing on the other screen: point at it again.'],
  'no-internet': ['No llego a internet.', 'Mira que el router funcione. Hay un dibujo nuevo en la otra pantalla: apunta otra vez.',
    'I can\'t reach the internet.', 'Check that the router works. There is a new drawing on the other screen: point at it again.'],
  failed: ['No he podido terminar.', 'En la otra pantalla te digo cómo seguir.',
    'I could not finish.', 'The other screen says how to go on.'],
  old: ['Este dibujo ya no vale.', 'Dura 30 minutos y sirve una sola vez. Hay uno nuevo en la otra pantalla: apunta otra vez.',
    'This drawing no longer works.', 'It lasts 30 minutes and works once. There is a new one on the other screen: point at it again.'],
  gone: ['Mira la otra pantalla.', 'Ahí te digo cómo seguir.',
    'Look at the other screen.', 'It says how to go on.'],
};
let sea, back = false, worked = false;
// For a computer: it goes back to the page where the code and the name still are.
function ofCode(step) {
  const [es, , en] = step === 'old' ? ['Ese código ya no vale.', '', 'That code no longer works.'] : words[step];
  return [es, 'Te llevo de vuelta para que lo pruebes otra vez.', en, 'I take you back to try again.'];
}
function say(step) {
  const [title, text] = (back && AGAIN.includes(step) ? ofCode(step) : words[step]).slice(spanish ? 0 : 2);
  document.querySelector('h1').textContent = title;
  document.querySelector('p').textContent = text;
  document.querySelector('main').dataset.ship = ['no-name', 'no-key', 'no-internet', 'failed', 'old'].includes(step) ? 'no' : '';
  sea?.();
}
async function ask(path, body) {
  const answer = await fetch(path, body === undefined ? {} : { method: 'POST', body });
  if (!answer.ok) throw new Error(answer.status);
  return (await answer.json()).step;
}
async function start() {
  const brought = location.hash.slice(1);
  history.replaceState(null, '', '/');
  // It is remembered, without the text, in case the page is loaded again while it tries.
  if (brought) sessionStorage.setItem('odiseus-back', brought.startsWith('c.') ? 'yes' : '');
  back = sessionStorage.getItem('odiseus-back') === 'yes';
  const text = brought.startsWith('c.') ? brought.slice(2) : brought;
  let step = 'waiting', failed = 0;
  if (text) {
    say('trying');
    step = await ask('name', text).catch(() => 'gone');
  }
  say(step);
  // What was not taken, or ended, does not change by waiting.
  while (['waiting', 'trying', 'working'].includes(step)) {
    await new Promise((done) => setTimeout(done, 2000));
    const now = await ask('how').catch(() => null);
    failed = now ? 0 : failed + 1;
    // Its page goes away when the name works.
    if (failed === 4) step = 'gone';
    else if (now) step = now === 'waiting' && step !== 'waiting' ? 'gone' : now;
    // After it began to get ready there is nothing to write again: the code is spent.
    worked ||= step === 'working';
    if (worked && AGAIN.includes(step)) step = 'failed';
    say(step);
  }
  // A moment to read it.
  if (back && AGAIN.includes(step)) setTimeout(() => location.replace(`${PROJECT}#back/${step}`), 3000);
}
start();
// Last, and only if it arrives: without its drawing, the page works the same.
import('./scene.js').then(({ under }) => { sea = under(document.querySelector('main')); }).catch(() => {});
