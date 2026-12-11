import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import ts from 'typescript';
import { declarationSource, functionSource, readSource } from './helpers/source.mjs';

test('source fixtures normalize Windows and Unix checkouts identically', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'lap-source-'));
  t.after(() => rmSync(dir, { recursive: true }));
  for (const eol of ['\n', '\r\n']) {
    const path = join(dir, 'source.ts');
    writeFileSync(path, ['export async function target() {', '  return "}";', '}', 'unrelated();'].join(eol));
    const source = readSource(path);
    assert.equal(source.includes('\r'), false);
    const target = new Function(functionSource(source, 'target') + ';return target;')();
    assert.equal(await target(), '}');
  }
});

test('component fixtures extract only the requested function or arrow declaration', async () => {
  const component = '<template><div /></template><script setup lang="ts">'
    + 'unrelated(); const arrow = async (value: number) => ({ value });'
    + 'function target() { return "}"; } moreUnrelated();</script>';
  const code = ts.transpile(declarationSource(component, 'arrow') + functionSource(component, 'target'));
  const api = new Function(code + ';return {arrow, target};')();
  assert.deepEqual(await api.arrow(42), { value: 42 });
  assert.equal(api.target(), '}');
});

test('missing fixture declarations fail explicitly instead of executing an empty slice', () => {
  assert.throws(() => functionSource('function other() {}', 'missing'), /Function missing was not found/);
  assert.throws(() => declarationSource('const other = 1;', 'missing'), /Declaration missing was not found/);
});
