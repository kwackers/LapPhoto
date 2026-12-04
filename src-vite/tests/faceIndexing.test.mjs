import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';

const person = await readFile(new URL('../src/components/Person.vue', import.meta.url), 'utf8');
const api = await readFile(new URL('../src/common/api.js', import.meta.url), 'utf8');
const indexApi = api.slice(api.indexOf('export async function indexFaces('), api.indexOf('// cancel face indexing'));
const clickHandler = person.slice(person.indexOf('async function clickIndexFaces()'), person.indexOf('// Cancel face indexing'));
const finishedListener = person.slice(person.indexOf('unlistenFinished = await listenFaceIndexFinished('), person.indexOf('// Listen for detailed clustering progress'));
const transpile = source => ts.transpile(source, { target: ts.ScriptTarget.ES2022 });

function fixture(invoke = async () => {}) {
  const errors = [];
  const calls = [];
  const console = { error() {}, log() {} };
  const indexFaces = new Function('invoke', 'console', indexApi.replace('export ', '') + '; return indexFaces;')(invoke, console);
  const scope = {
    isIndexing: { value: false },
    indexProgress: { value: { current: 3, total: 10, faces_found: 2, phase: 'indexing' } },
    clusterProgress: { value: { phase: 'graph', current: 1, total: 3 } },
    config: { settings: { face: { clusterThresholdIndex: 2 } }, faceClusterThresholds: [0.35, 0.45, 0.55, 0.65] },
    indexFaces,
    loadPersons: async () => calls.push('persons'),
    checkFaceStats: async () => calls.push('stats'),
    toast: { error: message => errors.push(message) },
    console,
  };
  const click = new Function(...Object.keys(scope), transpile(clickHandler) + '; return clickIndexFaces;')(...Object.values(scope));
  return {
    ...scope, errors, calls, click,
    async finish(payload) {
      let callback;
      const listenFaceIndexFinished = async fn => { callback = fn; return () => {}; };
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor;
      await new AsyncFunction('listenFaceIndexFinished', ...Object.keys(scope), 'let unlistenFinished; ' + transpile(finishedListener))(
        listenFaceIndexFinished, ...Object.values(scope),
      );
      callback({ payload });
    },
  };
}

test('a rejected start reports the error and restores the indexing button', async () => {
  const f = fixture(async () => { throw 'Face indexing is already running'; });
  await f.click();
  assert.equal(f.isIndexing.value, false);
  assert.deepEqual(f.errors, ['Face indexing is already running']);
  assert.deepEqual(f.calls, []);
});

test('a model-loading failure event reports the error and clears progress', async () => {
  const f = fixture();
  f.isIndexing.value = true;
  await f.finish({ error: 'Detection model not found', cancelled: false });
  assert.equal(f.isIndexing.value, false);
  assert.deepEqual(f.errors, ['Detection model not found']);
  assert.equal(f.indexProgress.value.current, 0);
  assert.equal(f.clusterProgress.value.phase, '');
  assert.deepEqual(f.calls, ['persons', 'stats']);
});

test('starting and finishing indexing keeps the selected threshold and shows no error', async () => {
  const invocations = [];
  const f = fixture(async (...args) => { invocations.push(args); });
  await f.click();
  assert.deepEqual(invocations, [['index_faces', { clusterEpsilon: 0.55 }]]);
  assert.equal(f.isIndexing.value, true);
  await f.finish({ total_faces: 5, total_persons: 2, cancelled: false });
  assert.equal(f.isIndexing.value, false);
  assert.deepEqual(f.errors, []);
});

test('cancellation clears the busy state without displaying an error', async () => {
  const f = fixture();
  f.isIndexing.value = true;
  await f.finish({ cancelled: true });
  assert.equal(f.isIndexing.value, false);
  assert.deepEqual(f.errors, []);
});
