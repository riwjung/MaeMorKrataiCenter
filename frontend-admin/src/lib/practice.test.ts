import test from 'node:test';
import assert from 'node:assert/strict';
import { backup, draw, level, million, missing, practice, restore } from './practice.ts';

test('unique cards and explicit five dimensions, overall score independent of card scores', () => {
  assert.throws(() => draw([...million.slice(1), million[1]!]));
  assert.equal(new Set(draw([...million, ...million])).size, 4);
  const p = practice(million, 0, 'test');
  assert.equal(missing(p)?.step, 1);
  for (const c of p.cards) c.meaning = 'fixture';
  p.dimensions = [90, 80, 70, 75, null];
  assert.equal(missing(p)?.step, 2);
  p.dimensions[4] = 0;
  assert.equal(missing(p)?.step, 2);
  p.total = 62;
  assert.equal(missing(p)?.step, 3);
  p.answer = 'fixture';
  assert.equal(missing(p), null);
  assert.equal(level(62), 'มีโอกาส แต่ต้องพยายาม');
  assert.equal(new Set([0, 29, 30, 40, 50, 60, 70, 80, 90, 100].map(level)).size, 8);
});
test('backup round trip resets revisions and rejects unsafe or incomplete records', () => {
  const p = practice(million, 0, 'test');
  p.revision = 12;
  assert.deepEqual(restore(backup([p]), million), [{ ...p, revision: 0 }]);
  assert.throws(() => restore(backup([p, p]), million));
  assert.throws(() => restore(backup([p]), million.slice(1)));
  for (const patch of [
    { complete: true },
    { step: -1 },
    { total: 110 },
    { total: -1 },
    { ratings: [6, 1, 2, 3] },
    { cards: [p.cards[0]!, ...p.cards.slice(0, 3)] },
  ]) {
    assert.throws(() => restore(backup([{ ...p, ...patch }]), million));
  }
});
