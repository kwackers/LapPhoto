import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';
const source = await readFile(new URL('../src/common/faceReview.ts', import.meta.url), 'utf8');
const js = ts.transpile(source, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 });
const { faceEdit, loadFaceThumbnails, personAfterIgnore } = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
const face = { id: 4, person_id: 2, revision: 7 };
test('after Ignore prefer the next surviving old neighbour, then previous, then a new entry', () => {
  const rows = [1,2,3,4].map(id => ({ id, name: String(id) }));
  assert.equal(personAfterIgnore(rows, rows, 2).id, 3);
  assert.equal(personAfterIgnore(rows, [rows[0],rows[3]], 2).id, 4);
  assert.equal(personAfterIgnore(rows, rows.slice(0,3), 4).id, 3);
  assert.equal(personAfterIgnore(rows, [rows[0]], 2).id, 1);
  assert.equal(personAfterIgnore(rows, [{ id: 20 }], 2).id, 20);
  assert.equal(personAfterIgnore([rows[0]], [rows[0]], 1), undefined);
  assert.equal(personAfterIgnore(rows, [], 2), undefined);
});
test('corrections bind the source identity and revision and carry the chosen target name', () => {
  assert.deepEqual(faceEdit(face, 'assign', { id: 8, name: 'Ally' }), {
    faceId: 4, expectedPersonId: 2, revision: 7, action: 'assign', personId: 8, expectedName: 'Ally', newName: null,
  });
  assert.equal(faceEdit(face, 'assign', undefined, ' Dawn ').newName, 'Dawn');
  assert.equal(faceEdit({ ...face, person_id: null }, 'unassign').expectedPersonId, null);
});
test('thumbnail requests run at most three at a time and each crop is associated with its face', async () => {
  let active = 0, maximum = 0;
  const received = new Map();
  const rows = Array.from({ length: 12 }, (_, id) => ({ id }));
  await loadFaceThumbnails(rows, async id => {
    active++; maximum = Math.max(maximum, active);
    await new Promise(resolve => setTimeout(resolve, 2));
    active--; return `crop-${id}`;
  }, () => true, (id, crop) => received.set(id, crop));
  assert.equal(maximum, 3);
  assert.equal(received.size, 12);
  assert.equal(received.get(7), 'crop-7');
});
test('a library/page change discards pending crop results and stops starting requests', async () => {
  let current = true, started = 0;
  const received = [];
  await loadFaceThumbnails(Array.from({ length: 10 }, (_, id) => ({ id })), async id => {
    started++; await new Promise(resolve => setTimeout(resolve, 2)); current = false; return `crop-${id}`;
  }, () => current, (...args) => received.push(args));
  assert.equal(started, 3); assert.deepEqual(received, []);
});
test('a missing or failed cached crop does not stop other faces from loading', async () => {
  const received = [];
  await loadFaceThumbnails([{ id: 1 }, { id: 2 }, { id: 3 }], async id => {
    if (id === 1) throw Error('No cached preview');
    return id === 2 ? null : 'crop';
  }, () => true, (...args) => received.push(args));
  assert.deepEqual(received, [[3, 'crop']]);
});
