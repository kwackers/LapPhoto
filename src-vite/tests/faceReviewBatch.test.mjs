import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { parse, compileTemplate } from '@vue/compiler-sfc';
import { ref, reactive, computed, watch, nextTick, effectScope, compile } from 'vue';
import ts from 'typescript';

const helpers = await readFile(new URL('../src/common/faceReview.ts', import.meta.url), 'utf8');
const review = await import('data:text/javascript;base64,' + Buffer.from(ts.transpile(helpers, {
  target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022,
})).toString('base64'));
const components = {};
for (const name of ['FaceReviewDialog', 'AssignFaceDialog']) {
  const source = await readFile(new URL(`../src/components/${name}.vue`, import.meta.url), 'utf8');
  const { descriptor, errors } = parse(source);
  assert.deepEqual(errors, []);
  assert.deepEqual(compileTemplate({ source: descriptor.template.content, filename: `${name}.vue`, id: name }).errors, []);
  const script = ts.createSourceFile(`${name}.ts`, descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  components[name] = ts.transpile(script.statements.filter(node => !ts.isImportDeclaration(node))
    .map(node => node.getFullText(script)).join('\n'), { target: ts.ScriptTarget.ES2022 });
}
const face = (id, overrides = {}) => ({
  id, file_id: id, file_name: `photo-${id}.jpg`, person_id: 3, person_name: 'Person 3',
  confirmed: false, revision: 7, similarity: null, is_not_face: false, ...overrides,
});
const flush = async () => { await nextTick(); await new Promise(resolve => setImmediate(resolve)); };

async function fixture(t, { props = {}, rows = [face(1), face(2)], save, name = 'FaceReviewDialog' } = {}) {
  const calls = { pages: [], writes: [], events: [], targets: [] };
  const mounted = [], unmounted = [];
  const libConfig = reactive({ _libraryId: 'library-a' });
  let changed;
  const scope = effectScope();
  const dependencies = {
    ...review, ref, reactive, computed, watch, nextTick,
    defineProps: () => props,
    defineEmits: () => (...args) => calls.events.push(args),
    useI18n: () => ({ t: (key, args) => args ? `${key}:${JSON.stringify(args)}` : key }),
    useUIStore: () => ({ pushInputHandler() {}, removeInputHandler() {}, isInputActive: () => true }),
    config: { settings: { face: {} } }, libConfig,
    window: { addEventListener() {}, removeEventListener() {} },
    onMounted: fn => mounted.push(fn), onUnmounted: fn => unmounted.push(fn),
    listen: async (_name, callback) => { changed = callback; return () => {}; },
    getFaceReview: async (library, request) => {
      calls.pages.push([library, request]);
      const visible = props.suggestions || props.notFaces || request.showConfirmed ? rows : rows.filter(row => !row.confirmed);
      return { total: visible.length, has_more: request.offset + request.limit < visible.length,
        faces: structuredClone(visible.slice(request.offset, request.offset + request.limit)) };
    },
    getFaceReviewThumbnail: async () => null,
    getFacePersonTargets: async (...args) => { calls.targets.push(args); return [{ id: 9, name: 'Dawn' }]; },
    editFaces: async (...args) => { calls.writes.push(JSON.parse(JSON.stringify(args))); if (save) await save(...args); },
  };
  const exposed = name === 'FaceReviewDialog'
    ? 'pending,pendingCount,faces,grid,total,hasMore,offset,loading,saving,error,editing,viewingPhoto,showConfirmed,toggle,isSelected,corrected,correctionLabel,selectShown,changePage,apply,close,load'
    : 'targets,search,selectedId,createNew,loading,save,unassign,close';
  const component = scope.run(() => new Function(...Object.keys(dependencies),
    components[name] + `\nreturn {${exposed}};`)(...Object.values(dependencies)));
  t.after(() => { unmounted.forEach(fn => fn()); scope.stop(); });
  for (const fn of mounted) await fn();
  await flush();
  return { ...component, calls, libConfig, changed: () => changed?.({ payload: { library_id: 'library-a' } }) };
}

test('choices start empty, replace each other and clear on a second click without writes or refreshes', async t => {
  const f = await fixture(t, { rows: [face(1)] });
  f.grid.value = { scrollTop: 345 };
  const row = f.faces.value[0];
  assert.equal(f.pendingCount.value, 0);
  f.toggle(row, 'confirm');
  assert.equal(f.isSelected(row, 'confirm'), true);
  f.toggle(row, 'not_face');
  assert.equal(f.isSelected(row, 'confirm'), false);
  assert.equal(f.isSelected(row, 'not_face'), true);
  assert.equal(f.pendingCount.value, 1);
  f.toggle(row, 'not_face');
  assert.equal(f.pendingCount.value, 0);
  assert.equal(f.grid.value.scrollTop, 345);
  assert.equal(f.calls.pages.length, 1);
  assert.deepEqual(f.calls.writes, []);
  assert.deepEqual(f.calls.events, []);
});

test('the person picker stages an existing person, new name or unassignment without saving', async t => {
  const row = face(1);
  const f = await fixture(t, { name: 'AssignFaceDialog', props: { face: row, libraryId: 'library-a' } });
  f.selectedId.value = 9; f.save();
  assert.deepEqual(f.calls.events.at(-1), ['selected', review.faceEdit(row, 'assign', { id: 9, name: 'Dawn' })]);
  f.search.value = ' New person '; await flush();
  f.createNew.value = true; f.loading.value = false; f.save();
  assert.equal(f.calls.events.at(-1)[1].newName, 'New person');
  f.unassign();
  assert.equal(f.calls.events.at(-1)[1].action, 'unassign');
  assert.deepEqual(f.calls.writes, []);
});

test('a choice renders its tick and accessible state directly from the staged decision', async () => {
  const source = await readFile(new URL('../src/components/FaceReviewChoice.vue', import.meta.url), 'utf8');
  const { descriptor } = parse(source);
  const render = compile(descriptor.template.content);
  const events = [];
  const context = { checked: false, disabled: false, label: 'Confirm', $emit: (...args) => events.push(args) };
  const unchecked = render(context, []);
  assert.equal(unchecked.props.role, 'checkbox');
  assert.equal(unchecked.props['aria-checked'], false);
  assert.notEqual(unchecked.children[0].children[0].type, 'svg');
  unchecked.props.onClick(); assert.deepEqual(events, [['toggle']]);
  context.checked = true;
  const checked = render(context, []);
  assert.equal(checked.props['aria-checked'], true);
  assert.equal(checked.children[0].children[0].type, 'svg');
  context.checked = false; context.disabled = true;
  const cleared = render(context, []);
  assert.equal(cleared.props['aria-checked'], false);
  assert.equal(cleared.props.disabled, true);
  assert.notEqual(cleared.children[0].children[0].type, 'svg');
});

test('cancelling a correction retains the old choice; completing it stages and reticking clears it', async t => {
  const f = await fixture(t);
  const row = f.faces.value[0];
  f.toggle(row, 'confirm'); f.toggle(row, 'correct');
  assert.equal(f.editing.value.id, row.id);
  f.editing.value = null;
  assert.equal(f.isSelected(row, 'confirm'), true);
  f.toggle(row, 'correct');
  f.corrected(review.faceEdit(row, 'assign', { id: 9, name: 'Dawn' }));
  assert.equal(f.editing.value, null);
  assert.equal(f.isSelected(row, 'correct'), true);
  assert.match(f.correctionLabel(row), /Dawn/);
  f.toggle(row, 'correct');
  assert.equal(f.pendingCount.value, 0);
  assert.deepEqual(f.calls.writes, []);
  assert.equal(f.calls.pages.length, 1);
});

test('selections span pages and Apply sends one mixed batch, then refreshes once with the scroll preserved', async t => {
  const f = await fixture(t, { rows: Array.from({ length: 72 }, (_, i) => face(i + 1)) });
  for (const row of f.faces.value) f.toggle(row, 'confirm');
  f.changePage(1); await flush();
  for (const row of f.faces.value) f.toggle(row, 'not_face');
  assert.equal(f.pendingCount.value, 72);
  assert.deepEqual(f.calls.writes, []);
  f.grid.value = { scrollTop: 280 };
  f.changed(); await flush();
  assert.equal(f.calls.pages.length, 2);
  await f.apply();
  assert.equal(f.calls.writes.length, 1);
  const [library, edits] = f.calls.writes[0];
  assert.equal(library, 'library-a'); assert.equal(edits.length, 72);
  assert.equal(edits.filter(edit => edit.action === 'confirm').length, 36);
  assert.equal(edits.filter(edit => edit.action === 'not_face').length, 36);
  assert.equal(edits[0].revision, 7);
  assert.equal(f.calls.pages.length, 3);
  assert.equal(f.grid.value.scrollTop, 280);
  assert.equal(f.pendingCount.value, 0);
  assert.deepEqual(f.calls.events, [['changed']]);
});

test('selecting remaining suggestions preserves explicit No and correction choices', async t => {
  const f = await fixture(t, { props: { suggestions: true, person: { id: 8, name: 'Ally' } }, rows: [face(1), face(2), face(3)] });
  f.toggle(f.faces.value[0], 'reject');
  f.toggle(f.faces.value[1], 'correct');
  f.corrected(review.faceEdit(f.faces.value[1], 'unassign'));
  f.selectShown(); f.selectShown();
  assert.deepEqual(Object.values(f.pending.value).map(edit => edit.action), ['reject', 'unassign', 'confirm']);
  assert.equal(f.pending.value[1].personId, 8);
  assert.equal(f.pending.value[3].personId, 8);
  assert.deepEqual(f.calls.writes, []);
});

test('Cancel discards every page of choices without writing or changing the catalogue', async t => {
  const f = await fixture(t);
  f.toggle(f.faces.value[0], 'not_face');
  f.close();
  assert.equal(f.pendingCount.value, 0);
  assert.deepEqual(f.calls.events, [['close']]);
  assert.deepEqual(f.calls.writes, []);
  assert.equal(f.calls.pages.length, 1);
});

test('a failed atomic apply keeps all choices for correction or cancellation', async t => {
  let fail = true;
  const f = await fixture(t, { save: async () => { if (fail) throw Error('Face changed since review'); } });
  f.toggle(f.faces.value[0], 'confirm'); f.toggle(f.faces.value[1], 'not_face');
  await f.apply();
  assert.equal(f.pendingCount.value, 2);
  assert.match(f.error.value, /Face changed/);
  assert.equal(f.calls.pages.length, 1);
  assert.deepEqual(f.calls.events, []);
  fail = false; await f.apply();
  assert.equal(f.pendingCount.value, 0);
  assert.equal(f.calls.pages.length, 2);
});

test('saving locks selections, cancellation and duplicate Apply requests', async t => {
  let finish;
  const f = await fixture(t, { save: () => new Promise(resolve => { finish = resolve; }) });
  f.toggle(f.faces.value[0], 'confirm');
  const applying = f.apply();
  f.toggle(f.faces.value[1], 'not_face'); f.close(); f.changed(); await f.apply();
  assert.equal(f.pendingCount.value, 1);
  assert.equal(f.calls.writes.length, 1);
  assert.equal(f.calls.pages.length, 1);
  assert.deepEqual(f.calls.events, []);
  finish(); await applying;
});

test('a library switch closes review and cannot apply selections to another catalogue', async t => {
  const f = await fixture(t);
  f.toggle(f.faces.value[0], 'not_face');
  f.libConfig._libraryId = 'library-b'; await flush();
  await f.apply(); f.toggle(f.faces.value[1], 'confirm');
  assert.deepEqual(f.calls.writes, []);
  assert.deepEqual(f.calls.events, [['close']]);
});

test('restoration is staged and can be cleared just like other review actions', async t => {
  const f = await fixture(t, { props: { notFaces: true }, rows: [face(1, { is_not_face: true })] });
  f.toggle(f.faces.value[0], 'restore_face');
  assert.equal(f.pending.value[1].action, 'restore_face');
  f.toggle(f.faces.value[0], 'restore_face');
  assert.equal(f.pendingCount.value, 0);
  assert.deepEqual(f.calls.writes, []);
});

test('the batch bound allows clearing and replacing existing choices', async t => {
  const f = await fixture(t);
  f.pending.value = Object.fromEntries(Array.from({ length: review.MAX_FACE_REVIEW_EDITS }, (_, i) =>
    [i + 1, review.faceEdit(face(i + 1), 'confirm', { id: 3, name: 'Person 3' })]));
  f.toggle(face(2000), 'not_face');
  assert.equal(f.pendingCount.value, review.MAX_FACE_REVIEW_EDITS);
  assert.equal(f.pending.value[2000], undefined);
  f.toggle(face(1), 'not_face');
  assert.equal(f.isSelected(face(1), 'not_face'), true);
  f.toggle(face(1), 'not_face');
  assert.equal(f.pendingCount.value, review.MAX_FACE_REVIEW_EDITS - 1);
});

test('review defaults to unconfirmed faces with accurate counts, and Show all includes confirmed matches', async t => {
  const rows = Array.from({ length: 72 }, (_, i) => face(i + 1, { confirmed: i < 36 }));
  const f = await fixture(t, { rows });
  assert.equal(f.showConfirmed.value, false);
  assert.equal(f.calls.pages[0][1].showConfirmed, false);
  assert.equal(f.total.value, 36);
  assert.equal(f.hasMore.value, false);
  assert.equal(f.faces.value[0].id, 37);
  f.showConfirmed.value = true; await flush();
  assert.equal(f.calls.pages.at(-1)[1].showConfirmed, true);
  assert.equal(f.total.value, 72);
  assert.equal(f.faces.value[0].confirmed, true);
  assert.equal(f.pendingCount.value, 0);
  assert.deepEqual(f.calls.writes, []);
});

test('changing the confirmation filter resets the page and preserves pending choices and their source revisions', async t => {
  const rows = Array.from({ length: 108 }, (_, i) => face(i + 1, { confirmed: i < 36 }));
  const f = await fixture(t, { rows });
  f.changePage(1); await flush();
  const row = f.faces.value[0];
  f.toggle(row, 'not_face');
  f.showConfirmed.value = true; await flush();
  assert.equal(f.offset.value, 0);
  assert.equal(f.calls.pages.at(-1)[1].offset, 0);
  assert.equal(f.pending.value[row.id].revision, row.revision);
  assert.equal(f.pendingCount.value, 1);
  f.showConfirmed.value = false; await flush();
  f.changePage(1); await flush();
  assert.equal(f.isSelected(f.faces.value[0], 'not_face'), true);
  assert.deepEqual(f.calls.writes, []);
});

test('applying confirmations removes them from the default review and jumps directly to a valid page', async t => {
  const rows = Array.from({ length: 108 }, (_, i) => face(i + 1));
  const f = await fixture(t, { rows, save: async (_library, edits) => {
    for (const edit of edits) rows.find(row => row.id === edit.faceId).confirmed = true;
  } });
  for (let page = 0; page < 3; page++) {
    for (const row of f.faces.value) f.toggle(row, 'confirm');
    if (page < 2) { f.changePage(1); await flush(); }
  }
  assert.equal(f.pendingCount.value, 108);
  await f.apply();
  assert.equal(f.faces.value.length, 0);
  assert.equal(f.total.value, 0);
  assert.equal(f.offset.value, 0);
  assert.equal(f.loading.value, false);
  assert.equal(f.calls.writes.length, 1);
  assert.equal(f.calls.pages.length, 5);
  f.showConfirmed.value = true; await flush();
  assert.equal(f.total.value, 108);
  assert.equal(f.faces.value[0].confirmed, true);
});
