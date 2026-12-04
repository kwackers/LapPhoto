import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';
const source = await readFile(new URL('../src/common/dialogPosition.ts', import.meta.url), 'utf8');
const { fitDialogPosition } = await import('data:text/javascript;base64,' + Buffer.from(ts.transpile(source,
  { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 })).toString('base64'));

test('an expanding folder picker keeps its footer and right edge inside the window', () => {
  const viewport = { width: 1200, height: 800 };
  const dialog = { width: 600, height: 768 };
  const position = fitDialogPosition({ x: 513, y: 100 }, dialog, viewport);
  assert.ok(position.y + dialog.height <= viewport.height - 16);
  assert.ok(position.x + dialog.width <= viewport.width - 16);
  assert.ok(position.y >= 16);
});

test('a dialog that still fits keeps its chosen position, while old off-screen positions recover', () => {
  const dialog = { width: 600, height: 350 };
  const viewport = { width: 1200, height: 800 };
  assert.deepEqual(fitDialogPosition({ x: 300, y: 100 }, dialog, viewport), { x: 300, y: 100 });
  const recovered = fitDialogPosition({ x: -200, y: 900 }, dialog, viewport);
  assert.ok(recovered.x >= 16 && recovered.y >= 16);
  assert.ok(recovered.y + dialog.height <= viewport.height - 16);
});
