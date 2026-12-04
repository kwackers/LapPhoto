import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';

const source = await readFile(new URL('../src/common/folderSelection.ts', import.meta.url), 'utf8');
const js = ts.transpile(source, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 });
const { folderIncluded, folderState, folderRulesForAlbum, normalizeFolderRules, setFolderIncluded } =
  await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));

test('Photos can start empty, then include individual trips while keeping parent files and future siblings out', () => {
  let rules = setFolderIncluded([], '', false);
  rules = setFolderIncluded(rules, 'Places/Holidays/Romania', true);
  rules = setFolderIncluded(rules, 'Family/2025', true);
  for (const path of ['', 'Places', 'Places/Holidays', 'Places/Holidays/Romania-old', 'Places/Holidays/New trip', 'New folder']) {
    assert.equal(folderIncluded(rules, path), false, path);
  }
  assert.equal(folderIncluded(rules, 'Places/Holidays/Romania/Day 1'), true);
  assert.equal(folderIncluded(rules, 'Family/2025/New subfolder'), true);
  for (const path of ['', 'Places', 'Places/Holidays', 'Family']) assert.equal(folderState(rules, path), 'partial', path);
  assert.equal(folderState(rules, 'Places/Holidays/Romania'), 'included');
  assert.equal(folderState(rules, 'Places/Holidays/Other trip'), 'excluded');
});

test('choosing a partly selected parent replaces descendant exceptions and includes its future contents', () => {
  const partial = [{ path: '', included: false }, { path: 'Holidays/Romania', included: true }];
  const selected = setFolderIncluded(partial, 'Holidays', true);
  assert.deepEqual(selected, [{ path: '', included: false }, { path: 'Holidays', included: true }]);
  assert.equal(folderIncluded(selected, 'Holidays/New trip'), true);
  assert.equal(folderState(selected, 'Holidays'), 'included');
  assert.equal(folderIncluded(selected, 'Family'), false);
  assert.deepEqual(setFolderIncluded(selected, 'Holidays', false), [{ path: '', included: false }]);
});

test('deep exclusions can be included again without changing neighbours or matching similar names', () => {
  let rules = setFolderIncluded([], 'Holidays', false);
  rules = setFolderIncluded(rules, 'Holidays/客户_%', true);
  rules = setFolderIncluded(rules, 'Holidays/客户_%/Private', false);
  assert.equal(folderIncluded(rules, 'Holidays/客户_%/Day 1'), true);
  assert.equal(folderIncluded(rules, 'Holidays/客户_%/Private'), false);
  assert.equal(folderIncluded(rules, 'Holidays/客户_XX'), false);
  assert.equal(folderIncluded(rules, 'Holidays-old'), true);
  assert.equal(folderState(rules, 'Holidays/客户_%'), 'partial');
  assert.deepEqual(folderRulesForAlbum({ folder_rules: JSON.parse(JSON.stringify(rules)) }), rules);
});

test('existing exclusions retain their meaning and opening a picker does not mutate saved settings', () => {
  const album = { excluded_folders: ['Exports', 'Holidays'] };
  const before = JSON.stringify(album);
  const rules = folderRulesForAlbum(album);
  assert.equal(folderIncluded(rules, 'Exports/nested'), false);
  assert.equal(folderIncluded(rules, 'Other/Exports'), true);
  assert.equal(folderIncluded(rules, 'Exports-old'), true);
  assert.deepEqual(folderRulesForAlbum({ folder_rules: rules, excluded_folders: album.excluded_folders }), rules);
  assert.equal(JSON.stringify(album), before);
});

test('clear selection and include all discard old choices and produce stable saved rules', () => {
  const old = [{ path: '', included: true }, { path: 'Holidays/Old trip', included: false }];
  const none = setFolderIncluded(old, '', false);
  assert.deepEqual(none, [{ path: '', included: false }]);
  assert.deepEqual(setFolderIncluded(none, '', true), [{ path: '', included: true }]);
  assert.deepEqual(normalizeFolderRules([{ path: 'a/b', included: true }, { path: 'a', included: true }]), [{ path: '', included: true }]);
});
