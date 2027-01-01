import assert from 'node:assert/strict';
import test from 'node:test';
import { grouped, keyOf as key, readCode as read, opened, onComputer, regrouped } from './name.js';

// The same ones as in `src/code.rs`.
test('every kind of address at home', () => {
  for (const [code, address] of [['0004 S4HM ASW9 NF6Y Y093', '192.168.1.50'], ['8FZW 0MHM ASW9 NF6Y Y093', '172.31.255.1'], ['GM3R M4HM ASW9 NF6Y Y093', '10.20.30.40']]) {
    assert.deepEqual(read(code), { address, random: 0x1234567_89abcdef0123n & ((1n << 74n) - 1n) }, code);
  }
});

test('as people write it', () => {
  assert.deepEqual(read('ooo4-s4hm-asw9-nf6y-yo93'), read('0004 S4HM ASW9 NF6Y Y093'));
  assert.equal(grouped('oo0i l'), '0001 1');
});

test('what is not a code, or not of a home, is refused', () => {
  for (const bad of ['', '0004 S4HM ASW9 NF6Y Y09', '0004 S4HM ASW9 NF6Y Y0933', '0004 S4HM ASW9 NF6Y Y09U', 'ZZZZ ZZZZ ZZZZ ZZZZ ZZZZ']) assert.equal(read(bad), null, bad);
});

test('the key is of 256 bits and of that code', async () => {
  const one = await key(read('0004 S4HM ASW9 NF6Y Y093'));
  assert.equal(one.length, 32);
  assert.notDeepEqual(one, await key(read('0004 S4HM ASW9 NF6Y Y094')));
});

test('what is shown when the page opens', () => {
  const saved = { lang: 'es', code: '0004S4HMASW9NF6YY093', name: 'marea', end: Date.now() + 1000, step: 'all' };
  assert.equal(opened('', null).step, 'code');
  assert.deepEqual(opened('#en', null), { step: 'code', lang: 'en' });
  assert.equal(opened('#back/no-key', saved).again, 'no-key');
  assert.equal(opened('#back/no-key', saved).code, saved.code);
  assert.deepEqual(opened('#back/old', saved), { lang: 'es', step: 'code', again: 'old' });
  assert.equal(opened('#back/no-key', null).step, 'code');
  assert.equal(opened('#es/8.8.8.8/x', null).step, 'bad');
});

test('a computer is not a phone', () => {
  assert.ok(onComputer({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' }));
  assert.ok(!onComputer({ userAgent: 'Mozilla/5.0 (Linux; Android 15) Mobile' }));
  assert.ok(!onComputer({ userAgent: 'Mozilla/5.0 (Macintosh)', maxTouchPoints: 5 }));
});

test('a sign is corrected where it is', () => {
  assert.deepEqual(regrouped('0004 S4HM AS9', 12), { text: '0004 S4HM AS9', cursor: 12 });
  assert.deepEqual(regrouped('0004 S4HM ASW 9NF6', 13), { text: '0004 S4HM ASW9 NF6', cursor: 13 });
  assert.deepEqual(regrouped('00045', 5), { text: '0004 5', cursor: 6 });
});

test('a code that was kept is shown again, to correct it', () => {
  const saved = { code: '0005S4HMASW9NF6YY093', name: 'marea', step: 'all', end: Date.now() + 1000 };
  for (const hash of ['', '#es', '#en']) assert.equal(opened(hash, saved).step, 'code');
  assert.equal(opened('#en', saved).code, saved.code);
  assert.equal(opened('', { secret: 'x', step: 'name' }).step, 'name');
});
