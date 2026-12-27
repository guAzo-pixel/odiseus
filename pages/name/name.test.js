// node --test "pages/**/*.test.js"
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { cleanName, isKey, isName, read, seal } from './name.js';

const secret = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8';

test('the key only goes to an address of a home', () => {
  assert.deepEqual(read(`#es/192.168.1.50/${secret}`), { lang: 'es', address: '192.168.1.50', secret });
  for (const good of ['10.0.0.1', '172.16.0.9', '172.31.255.1']) assert.ok(read(`#en/${good}/${secret}`), good);
  for (const bad of ['8.8.8.8', '172.32.0.1', '192.168.1.50@bad.example', '192.168.1.50:1', '192.168.1', '192.168.1.300',
    '192.168.01.5', 'bad.example', '']) assert.equal(read(`#es/${bad}/${secret}`), null, bad);
  for (const bad of ['', '#', `#fr/10.0.0.1/${secret}`, '#es/10.0.0.1/short', `#es/10.0.0.1/${secret}/x`]) assert.equal(read(bad), null, bad);
});

test('it is encrypted for that drawing, and never twice the same', async () => {
  const [one, two] = [await seal(secret, 'marea', 'k'), await seal(secret, 'marea', 'k')];
  assert.notEqual(one, two);
  const all = Buffer.from(one, 'base64url');
  const key = await crypto.subtle.importKey('raw', Buffer.from(secret, 'base64url'), 'AES-GCM', false, ['decrypt']);
  const how = { name: 'AES-GCM', iv: all.subarray(0, 12), additionalData: Buffer.from('odiseus-name-1') };
  const clear = await crypto.subtle.decrypt(how, key, all.subarray(12));
  assert.deepEqual(JSON.parse(Buffer.from(clear)), { name: 'marea', key: 'k' });
});

test('what people write', () => {
  for (const good of [' Marea ', 'marea.duckdns.org', 'https://marea.duckdns.org/']) assert.equal(cleanName(good), 'marea');
  assert.ok(isName('mi-casa-2'));
  for (const bad of ['', 'mi casa', 'señal', '-a', 'a-', 'a.b', 'a'.repeat(64)]) assert.ok(!isName(bad), bad);
  assert.ok(isKey(' 00000000-0000-4000-8000-00000000000A\n'));
  for (const bad of ['', '00000000-0000-4000-8000', '00000000-0000-4000-8000-00000000000A0']) assert.ok(!isKey(bad), bad);
});

test('it has the ship and the letters of the panel', () => {
  for (const file of ['ship.js', 'host-grotesk.woff2', 'jetbrains-mono.woff2']) {
    const [here, panel] = [`./${file}`, `../../src/panel/${file}`].map((path) => readFileSync(new URL(path, import.meta.url)));
    assert.ok(here.equals(panel), `copy src/panel/${file} here again`);
  }
});

test('the drawing never stops the page', () => {
  for (const file of ['./name.js', '../../src/welcome/page.js']) {
    const text = readFileSync(new URL(file, import.meta.url), 'utf8');
    assert.ok(!/^import /m.test(text) && text.includes("import('./scene.js')"), file);
  }
});
