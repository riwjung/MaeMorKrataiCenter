import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ApiError, thaiError } from './errors.ts';
import { fromFormValues, missingKeys, toFormValues } from './love-map.ts';
import { getPath, setPath, stableJson } from './paths.ts';
import * as v from './validate.ts';

test('plain text follows the server rules (code points, visible char, control chars)', () => {
  assert.equal(v.shortText('The Fool'), null);
  assert.equal(v.shortText('ไพ่ ทาโร่'), null);
  assert.equal(v.shortText('line one\nline two'), null);
  assert.notEqual(v.shortText(''), null);
  assert.notEqual(v.shortText('   '), null);
  assert.notEqual(v.shortText('\n'), null);
  assert.notEqual(v.shortText('bell\u0007'), null);
  assert.notEqual(v.shortText('tab\there'), null);
  assert.equal(v.shortText('ก'.repeat(200)), null);
  assert.notEqual(v.shortText('ก'.repeat(201)), null);
  // An emoji is 1 code point but 2 UTF-16 units: 200 of them still pass.
  assert.equal(v.shortText('🐰'.repeat(200)), null);
  assert.equal(v.longText('x'.repeat(2000)), null);
  assert.notEqual(v.longText('x'.repeat(2001)), null);
});

test('keys, card ids, art paths, numbers and hashes', () => {
  assert.equal(v.key('ex_partner'), null);
  assert.notEqual(v.key('Ex'), null);
  assert.notEqual(v.key('1abc'), null);
  assert.notEqual(v.key('a'.repeat(41)), null);
  assert.equal(v.cardId('the-fool'), null);
  assert.notEqual(v.cardId('the--fool'), null);
  assert.notEqual(v.cardId('The-Fool'), null);
  assert.equal(v.artPath(null), null);
  assert.equal(v.artPath('/cards/v3/the-fool-e11e1ee168a4.webp'), null);
  assert.notEqual(v.artPath('https://evil.example/x.webp'), null);
  assert.equal(v.sortOrder(0), null);
  assert.equal(v.sortOrder(10000), null);
  assert.notEqual(v.sortOrder(10001), null);
  assert.notEqual(v.sortOrder(Number.NaN), null);
  assert.notEqual(v.positiveInt(0), null);
  assert.equal(v.sha256('a'.repeat(64)), null);
  assert.notEqual(v.sha256('A'.repeat(64)), null);
  assert.equal(v.parseIntField(' 42 '), 42);
  assert.ok(Number.isNaN(v.parseIntField('4.2')));
  assert.ok(Number.isNaN(v.parseIntField('')));
});

test('love maps: empty field is null, every current status is sent, unknown keys dropped', () => {
  const keys = ['single', 'crush', 'complicated'];
  const form = toFormValues({ single: 'รักใหม่', crush: null, retired: 'old' }, keys);
  assert.deepEqual(form, { single: 'รักใหม่', crush: '', complicated: '' });
  assert.deepEqual(fromFormValues({ ...form, crush: 'แอบชอบ' }, keys), { single: 'รักใหม่', crush: 'แอบชอบ', complicated: null });
  assert.deepEqual(missingKeys({ single: 'x', crush: null }, keys), ['crush', 'complicated']);
});

test('paths: nested get and immutable set', () => {
  const rec = { content: { theme: 'a', love_by_status: { single: null } }, name: 'n' };
  assert.equal(getPath(rec, 'content.theme'), 'a');
  assert.equal(getPath(rec, 'content.nope.deeper'), undefined);
  const next = setPath(rec, 'content.theme', 'b');
  assert.equal(next.content.theme, 'b');
  assert.equal(rec.content.theme, 'a');
  assert.equal(next.content.love_by_status, rec.content.love_by_status);
  assert.equal(stableJson({ b: 1, a: { d: 2, c: 3 } }), stableJson({ a: { c: 3, d: 2 }, b: 1 }));
});

test('Thai error text: login 401, codes, validation detail', () => {
  assert.equal(thaiError(new ApiError(401, 'UNAUTHORIZED', 'x', 'r'), 'login'), 'อีเมลหรือรหัสผ่านไม่ถูกต้อง');
  assert.match(thaiError(new ApiError(409, 'CONFLICT', 'x', 'r')), /ทำไม่ได้/);
  assert.match(thaiError(new ApiError(400, 'VALIDATION_FAILED', 'name: not_blank', 'r')), /name: not_blank/);
  assert.match(thaiError(new ApiError(418, 'TEAPOT', 'x', null)), /418 TEAPOT/);
  assert.equal(thaiError(new Error('boom')), 'เกิดข้อผิดพลาดที่ไม่คาดคิด');
});
