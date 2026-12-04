import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import ts from 'typescript';

const source = await readFile(new URL('../src/common/personRename.ts', import.meta.url), 'utf8');
const js = ts.transpile(source, { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 });
const { createPersonRename } = await import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
const group = { id: 9, name: 'Ally', count: 12 };
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function fixture(overrides = {}) {
  let libraryId = 'test';
  const state = { busy: false, pending: null, targetId: null };
  const calls = [], saved = [], errors = [];
  const controller = createPersonRename(state, {
    libraryId: () => libraryId,
    rename: async (...args) => {
      calls.push(['rename', ...args]);
      return args[3] ? { status: 'renamed', person: { ...group, id: args[0] } }
        : { status: 'conflict', matches: [group, { ...group, id: 10 }] };
    },
    merge: async (...args) => { calls.push(['merge', ...args]); return { ...group, id: args[1] }; },
    saved: async person => { saved.push(person); },
    error: message => errors.push(message),
    ...overrides,
  });
  return { state, calls, saved, errors, ...controller, switchLibrary(id) { libraryId = id; controller.invalidate(); } };
}

test('matching names show all choices without merging or renaming, and Cancel writes nothing', async () => {
  const f = fixture();
  await f.submit(1, 'Ally');
  assert.deepEqual(f.calls, [['rename', 1, 'Ally', 'test', false]]);
  assert.equal(f.state.pending.matches.length, 2);
  assert.equal(f.state.targetId, 9);
  f.cancel();
  assert.equal(f.state.pending, null);
  assert.deepEqual(f.saved, []);
  assert.equal(f.calls.length, 1);
});
test('Merge uses the chosen existing group and updates the selection after success', async () => {
  const f = fixture();
  await f.submit(1, 'Ally');
  f.state.targetId = 10;
  await f.confirm(true);
  assert.deepEqual(f.calls[1], ['merge', 1, 10, 'Ally', 'test']);
  assert.equal(f.saved[0].id, 10);
  assert.equal(f.state.pending, null);
});
test('Keep separate explicitly allows a duplicate without merging', async () => {
  const f = fixture();
  await f.submit(1, 'Ally');
  await f.confirm(false);
  assert.deepEqual(f.calls[1], ['rename', 1, 'Ally', 'test', true]);
  assert.equal(f.saved[0].id, 1);
});
test('a unique name saves immediately', async () => {
  const f = fixture({ rename: async () => ({ status: 'renamed', person: group }) });
  await f.submit(9, 'Ally');
  assert.deepEqual(f.saved, [group]);
  assert.equal(f.state.pending, null);
});
test('repeated blur/Enter and double confirmation cannot submit duplicate writes', async () => {
  const pending = deferred();
  let calls = 0;
  const f = fixture({ rename: async () => { calls++; return pending.promise; } });
  const first = f.submit(1, 'Ally');
  await f.submit(1, 'Ally');
  assert.equal(calls, 1);
  pending.resolve({ status: 'conflict', matches: [group] });
  await first;
  const merging = deferred();
  const g = fixture({ merge: async () => { calls++; return merging.promise; } });
  await g.submit(1, 'Ally');
  const confirm = g.confirm(true);
  await g.confirm(true);
  g.cancel();
  assert.ok(g.state.pending);
  assert.equal(calls, 2);
  merging.resolve(group);
  await confirm;
  assert.equal(g.saved.length, 1);
});
test('library changes discard pending dialogs and ignore stale success and error responses', async () => {
  for (const reject of [false, true]) {
    const pending = deferred();
    const f = fixture({ rename: () => pending.promise });
    const operation = f.submit(1, 'Ally');
    f.switchLibrary('other');
    if (reject) pending.reject('Old library error');
    else pending.resolve({ status: 'conflict', matches: [group] });
    await operation;
    assert.equal(f.state.pending, null);
    assert.equal(f.state.busy, false);
    assert.deepEqual(f.errors, []);
    assert.deepEqual(f.saved, []);
  }
  const f = fixture();
  await f.submit(1, 'Ally');
  f.switchLibrary('other');
  await f.confirm(true);
  assert.equal(f.calls.length, 1);
});
test('failed merge leaves the choice available and reports the error', async () => {
  const f = fixture({ merge: async () => { throw 'Wait for indexing to finish'; } });
  await f.submit(1, 'Ally');
  await f.confirm(true);
  assert.deepEqual(f.errors, ['Wait for indexing to finish']);
  assert.ok(f.state.pending);
  assert.equal(f.state.busy, false);
});
