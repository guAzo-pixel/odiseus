// node --test "pages/**/*.test.js"
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { device, hasCode, link, read, ready, words } from './get.js';

const text = (file) => readFileSync(new URL(file, import.meta.url), 'utf8');
const good = { version: '0.8.0', windows: 'a'.repeat(64), image: '0'.repeat(64) };

test('release.json is whole, or there is no download yet', () => {
  const now = JSON.parse(text('./release.json'));
  assert.deepEqual(Object.keys(now), Object.keys(good));
  assert.ok(ready(now) || Object.values(now).every((value) => value === ''), 'fill the three, or none');
});

test('nothing is offered without its version and both SHA-256', () => {
  assert.ok(ready(good));
  for (const bad of [null, {}, { ...good, version: 'v0.8.0' }, { ...good, version: '../x' }, { ...good, windows: '' }, { ...good, image: 'A'.repeat(64) }]) assert.ok(!ready(bad));
  assert.equal(link(good, 'windows'), 'https://github.com/guAzo-pixel/odiseus/releases/download/v0.8.0/Odiseus.exe');
  assert.equal(link(good, 'image'), 'https://github.com/guAzo-pixel/odiseus/releases/download/v0.8.0/odiseus-usb.img');
});

test('the language and the step come from the address', () => {
  assert.deepEqual(read('#en/flash', 'es-ES'), { lang: 'en', step: 'flash' });
  assert.deepEqual(read('', 'es-ES'), { lang: 'es', step: 'hello' });
  assert.deepEqual(read('#fr/constructor', 'fr'), { lang: 'en', step: 'hello' });
  assert.deepEqual(read('#constructor/x', 'es'), { lang: 'es', step: 'hello' });
});

test('each computer gets its own way', () => {
  assert.equal(device({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' }), 'windows');
  assert.equal(device({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' }), 'mac');
  // An iPad says that it is a Mac.
  assert.equal(device({ userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', maxTouchPoints: 5 }), 'phone');
  assert.equal(device({ userAgent: 'Mozilla/5.0 (Linux; Android 15)' }), 'phone');
});

test('both languages say the same things', () => {
  const shape = (it) => (Array.isArray(it) ? it.map(shape) : typeof it);
  const all = (lang) => Object.fromEntries(Object.entries(words[lang]).map(([k, v]) => [k, shape(v)]));
  assert.deepEqual(all('es'), all('en'));
});

test('the drawing never stops the page', () => {
  assert.ok(!/^import /m.test(text('./get.js')) && text('./get.js').includes("import('./name/scene.js')"));
});

test('only a server from 0.9.0 has a code to write', () => {
  assert.ok(!hasCode(good));
  assert.ok(hasCode({ ...good, version: '0.9.0' }) && hasCode({ ...good, version: '1.0.0' }));
});
