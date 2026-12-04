import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { computed, nextTick, reactive, ref, watch } from 'vue';
import ts from 'typescript';

const helper = await readFile(new URL('../src/common/folderSelection.ts', import.meta.url), 'utf8');
const { folderState, setFolderIncluded } = await import('data:text/javascript;base64,' + Buffer.from(
  ts.transpile(helper, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 })).toString('base64'));
const component = await readFile(new URL('../src/components/AlbumFolderPicker.vue', import.meta.url), 'utf8');
const script = component.match(/<script setup lang="ts">([\s\S]*?)<\/script>/)[1].replace(/^import [^\r\n]*;\r?\n/gm, '');
const compiled = ts.transpile(script, { target: ts.ScriptTarget.ES2022 });
const settle = async () => { await nextTick(); await new Promise(resolve => setImmediate(resolve)); };

function fixture(t, read, rules = [{ path: '', included: false }]) {
  const props = reactive({ rootPath: '/Photos', modelValue: rules });
  const calls = [];
  const cleanup = [];
  const deps = {
    computed, ref, folderState, setFolderIncluded,
    watch: (...args) => { const stop = watch(...args); cleanup.push(stop); return stop; },
    onUnmounted: fn => cleanup.push(fn),
    defineProps: () => props,
    defineEmits: () => (event, value) => { assert.equal(event, 'update:modelValue'); props.modelValue = value; },
    listAlbumSubfolders: async (root, path) => { calls.push([root, path]); return read(root, path); },
  };
  const picker = new Function(...Object.keys(deps), compiled +
    ';return {children,expanded,loading,errors,rows,visibleRows,toggleExpanded,setIncluded};')(...Object.values(deps));
  t.after(() => cleanup.forEach(fn => fn()));
  return { ...picker, props, calls };
}

test('expanding a branch lists only that directory, and selecting a trip leaves its siblings out', async t => {
  const folders = { '': ['Family', 'Holidays'], Holidays: ['2025', '2026'], 'Holidays/2026': ['Romania', 'Other trip'] };
  const f = fixture(t, async (_, path) => folders[path] || []);
  await settle();
  assert.deepEqual(f.calls, [['/Photos', '']]);
  f.toggleExpanded('Holidays'); await settle();
  f.toggleExpanded('Holidays/2026'); await settle();
  assert.deepEqual(f.calls, [['/Photos', ''], ['/Photos', 'Holidays'], ['/Photos', 'Holidays/2026']]);
  f.setIncluded('Holidays/2026/Romania', true);
  assert.deepEqual(JSON.parse(JSON.stringify(f.props.modelValue)), [
    { path: '', included: false }, { path: 'Holidays/2026/Romania', included: true },
  ]);
  assert.equal(folderState(f.props.modelValue, 'Holidays'), 'partial');
  assert.equal(folderState(f.props.modelValue, 'Holidays/2026/Other trip'), 'excluded');
  f.toggleExpanded('Holidays');
  f.toggleExpanded('Holidays'); await settle();
  assert.equal(f.calls.length, 3, 'reopening a branch reuses its directory listing');
});

test('a late directory response from the previous root cannot replace the new root tree', async t => {
  let finishOld;
  const f = fixture(t, (root) => root === '/Photos' ? new Promise(resolve => { finishOld = resolve; }) : Promise.resolve(['New folder']));
  f.props.rootPath = '/Different photos';
  await settle();
  finishOld(['Old folder']); await settle();
  assert.deepEqual(JSON.parse(JSON.stringify(f.children.value[''])), ['New folder']);
  assert.equal(f.rows.value.some(row => row.path === 'Old folder'), false);
  assert.equal(f.loading.value.size, 0);
});

test('an offline folder retains saved deep selections and their browsable ancestors', async t => {
  const rules = [{ path: '', included: false }, { path: 'Offline/Trip', included: true }];
  const f = fixture(t, async () => { throw Error('Drive disconnected'); }, rules);
  await settle();
  assert.equal(f.errors.value.has(''), true);
  assert.equal(f.rows.value.some(row => row.path === 'Offline'), true);
  f.toggleExpanded('Offline'); await settle();
  assert.equal(f.rows.value.some(row => row.path === 'Offline/Trip'), true);
  assert.deepEqual(JSON.parse(JSON.stringify(f.props.modelValue)), rules);
});
