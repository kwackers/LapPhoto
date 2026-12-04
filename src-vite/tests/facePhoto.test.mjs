import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';
const source = await readFile(new URL('../src/common/facePhoto.ts', import.meta.url), 'utf8');
const js = ts.transpile(source, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 });
const { faceHighlightStyle, contextMatchesFace } = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
test('context is bound to both the selected face and its source photo', () => {
  const face = { id: 9, file_id: 42 };
  assert.equal(contextMatchesFace({ face_id: 9, file: { id: 42 } }, face), true);
  assert.equal(contextMatchesFace({ face_id: 10, file: { id: 42 } }, face), false);
  assert.equal(contextMatchesFace({ face_id: 9, file: { id: 43 } }, face), false);
  assert.equal(contextMatchesFace(null, face), false);
});
test('the face stays in the same relative image location with a constant screen-width outline', () => {
  for (const zoom of [0.05, 0.25, 1, 4, 10]) {
    const style = faceHighlightStyle({ x: 0.25, y: 0.25, width: 0.5, height: 0.5 }, zoom);
    assert.equal(style.left, '25%'); assert.equal(style.top, '25%');
    assert.equal(style.width, '50%'); assert.equal(style.height, '50%');
    assert.ok(Math.abs(parseFloat(style.border) * zoom - 3) < 0.00001);
  }
});
test('edge boxes are clipped and invalid or absent locations draw no misleading highlight', () => {
  const edge = faceHighlightStyle({ x: -0.25, y: 0.75, width: 0.5, height: 0.5 }, 1);
  assert.equal(edge.left, '0%'); assert.equal(edge.width, '25%'); assert.equal(edge.height, '25%');
  for (const region of [null, { x: 2, y: 0, width: 0.1, height: 0.1 }, { x: 0, y: 0, width: NaN, height: 1 }, { x: 0, y: 0, width: 0, height: 1 }]) {
    assert.equal(faceHighlightStyle(region, 1), null);
  }
  assert.equal(faceHighlightStyle({ x: 0, y: 0, width: 1, height: 1 }, 0).border, '3px solid #facc15');
});
