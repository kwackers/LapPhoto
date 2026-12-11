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

async function fixture(t, { props = {}, rows = [face(1), face(2)], save, roster, ignore, page, name = 'FaceReviewDialog' } = {}) {
  const calls = { pages: [], writes: [], events: [], targets: [], people: [], ignores: [] };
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
      if (page) return page(library, request);
      const visible = request.suggestions || props.notFaces || request.showConfirmed ? rows : rows.filter(row => !row.confirmed);
      return { total: visible.length, has_more: request.offset + request.limit < visible.length,
        faces: structuredClone(visible.slice(request.offset, request.offset + request.limit)) };
    },
    getFaceReviewThumbnail: async () => null,
    getFacePersonTargets: async (...args) => { calls.targets.push(args); return [{ id: 9, name: 'Dawn' }]; },
    editFaces: async (...args) => { calls.writes.push(JSON.parse(JSON.stringify(args))); if (save) await save(...args); },
    getReviewPeople: async (...args) => { calls.people.push(args); return roster ? roster(...args) : props.person ? [props.person] : []; },
    setPersonIgnored: async (...args) => { calls.ignores.push(args); if (ignore) await ignore(...args); },
  };
  const exposed = name === 'FaceReviewDialog'
    ? 'pending,pendingCount,faces,grid,total,hasMore,offset,loading,saving,error,editing,viewingPhoto,showConfirmed,tentative,toggle,isSelected,corrected,correctionLabel,stagePage,changePage,apply,close,load,activePerson,person,reviewMode,suggestions,people,peopleNeedingReview,nextNeedingReview,moveToNextReview,canMove,canIgnore,previousPerson,nextPerson,changeMode,movePerson,requestIgnore,confirmIgnore,confirmIgnoring,refreshNavigation,navigationError,ignoredAdvance,clearChoice'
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

test('page-wide confirmation replaces current-page choices and stages the suggestion target without saving', async t => {
  const f = await fixture(t, { props: { suggestions: true, person: { id: 8, name: 'Ally' } }, rows: [face(1), face(2), face(3)] });
  f.toggle(f.faces.value[0], 'reject');
  f.toggle(f.faces.value[1], 'correct');
  f.corrected(review.faceEdit(f.faces.value[1], 'unassign'));
  f.stagePage('confirm'); f.stagePage('confirm');
  assert.deepEqual(Object.values(f.pending.value).map(edit => edit.action), ['confirm', 'confirm', 'confirm']);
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

test('bulk choices affect only the visible filtered page, allow exceptions and retain other pages', async t => {
  const f = await fixture(t, { rows: Array.from({ length: 108 }, (_, i) => face(i + 1, { confirmed: i < 36 })) });
  f.stagePage('confirm');
  f.toggle(f.faces.value[0], 'confirm'); // Clear the exception.
  f.toggle(f.faces.value[1], 'not_face');
  assert.equal(f.pendingCount.value, 35);
  assert.equal(f.pending.value[1], undefined); // Hidden confirmed face.
  assert.equal(f.pending.value[37], undefined);
  assert.equal(f.pending.value[38].action, 'not_face');
  f.changePage(1); await flush();
  f.stagePage('not_face');
  assert.equal(f.pendingCount.value, 71);
  assert.equal(f.pending.value[38].action, 'not_face');
  assert.equal(f.pending.value[73].action, 'not_face');
  assert.equal(f.calls.pages.length, 2);
  assert.deepEqual(f.calls.writes, []);
});

test('a bulk choice that exceeds the batch limit stages nothing, including replacements', async t => {
  const f = await fixture(t, { rows: [face(1), face(2000)] });
  f.pending.value = Object.fromEntries(Array.from({ length: review.MAX_FACE_REVIEW_EDITS }, (_, i) =>
    [i + 1, review.faceEdit(face(i + 1), 'not_face')]));
  f.stagePage('confirm');
  assert.equal(f.pendingCount.value, 1000);
  assert.equal(f.pending.value[1].action, 'not_face');
  assert.equal(f.pending.value[2000], undefined);
  assert.match(f.error.value, /batch_limit/);
});

test('bulk confirmation skips unassigned faces and rejected regions', async t => {
  const f = await fixture(t, { rows: [face(1, { person_id: null }), face(2)] });
  f.stagePage('confirm');
  assert.deepEqual(Object.keys(f.pending.value), ['2']);
  const rejected = await fixture(t, { props: { notFaces: true }, rows: [face(1, { is_not_face: true })] });
  rejected.stagePage('not_face'); rejected.stagePage('confirm');
  assert.equal(rejected.pendingCount.value, 0);
});

test('tabs retain mixed choices, source revisions, filter options and one combined batch', async t => {
  const f = await fixture(t, { props: { person: { id: 8, name: 'Ally' } }, rows: [face(1), face(2)] });
  f.showConfirmed.value = true; await flush();
  f.toggle(f.faces.value[0], 'not_face');
  f.changeMode('suggestions'); await flush();
  assert.equal(f.calls.pages.at(-1)[1].suggestions, true);
  f.tentative.value = true; await flush();
  f.toggle(f.faces.value[1], 'reject');
  f.changeMode('assigned'); await flush();
  assert.equal(f.showConfirmed.value, true);
  assert.equal(f.tentative.value, true);
  assert.equal(f.pendingCount.value, 2);
  assert.equal(f.isSelected(f.faces.value[1], 'reject'), true);
  assert.equal(f.pending.value[2].personId, 8);
  assert.equal(f.pending.value[2].expectedPersonId, 3);
  assert.equal(f.pending.value[2].revision, 7);
  assert.deepEqual(f.calls.writes, []);
  await f.apply();
  assert.equal(f.calls.writes.length, 1);
  assert.deepEqual(f.calls.writes[0][1].map(edit => edit.action), ['not_face', 'reject']);
  assert.equal(f.pendingCount.value, 0);
});

const person = id => ({ id, name: `Person ${id}`, is_ignored: false });

test('Next needing review skips completed and ignored people in the supplied search/sort order beyond page 100', async t => {
  const people = Array.from({ length: 140 }, (_, i) => ({ ...person(i + 1), unconfirmed_count: 0 }));
  people[103].unconfirmed_count = 3; people[103].is_ignored = true;
  people[114].unconfirmed_count = 2;
  people[130].unconfirmed_count = 1;
  const f = await fixture(t, { props: { person: people[99], peopleView: { sort: 1, filter: 'named', search: 'Trip' } }, roster: () => people });
  assert.equal(f.peopleNeedingReview.value, 2);
  assert.equal(f.nextNeedingReview.value.id, 115);
  f.toggle(f.faces.value[0], 'confirm');
  await f.moveToNextReview(); assert.equal(f.person.value.id, 100);
  f.toggle(f.faces.value[0], 'confirm');
  await f.moveToNextReview(); assert.equal(f.person.value.id, 115);
  assert.deepEqual(f.calls.people[0], ['library-a', { sort: 1, filter: 'named', search: 'Trip' }]);
  assert.equal(f.calls.pages.at(-1)[1].suggestions, false);
  await f.movePerson(-1); assert.equal(f.person.value.id, 114); // Existing Previous still visits everyone.
  await f.moveToNextReview(); assert.equal(f.person.value.id, 115);
  await f.moveToNextReview(); assert.equal(f.person.value.id, 131);
  assert.equal(f.nextNeedingReview.value, undefined);
  await f.moveToNextReview(); assert.equal(f.person.value.id, 131); // No wrap.
  assert.deepEqual(f.calls.writes, []);
});

test('a needs-review queue refreshes after Apply without jumping away, then Next reaches the following outstanding person', async t => {
  let people = [{ ...person(1), unconfirmed_count: 1 }, { ...person(2), unconfirmed_count: 1 }];
  const rows = [face(1)];
  const f = await fixture(t, { props: { person: people[0], peopleView: { sort: 3, filter: 'needs_review', search: '' } }, rows,
    roster: () => people, save: () => { rows[0].confirmed = true; people = people.slice(1); } });
  f.stagePage('confirm'); await f.apply();
  assert.equal(f.person.value.id, 1);
  assert.equal(f.peopleNeedingReview.value, 1);
  assert.equal(f.total.value, 0);
  assert.equal(f.pendingCount.value, 0);
  assert.equal(f.nextPerson.value.id, 2);
  await f.movePerson(1); assert.equal(f.person.value.id, 2);
  assert.equal(f.calls.pages.at(-1)[1].suggestions, false);
});

test('suggestion navigation does not precompute suggestions or claim they are completed by assigned-face review', async t => {
  const people = [{ ...person(1), unconfirmed_count: 0 }, { ...person(2), unconfirmed_count: 1 }];
  const f = await fixture(t, { props: { person: people[0] }, roster: () => people });
  assert.equal(f.calls.pages.length, 1);
  f.changeMode('suggestions'); await flush();
  await f.moveToNextReview(); assert.equal(f.person.value.id, 1);
  assert.equal(f.calls.pages.filter(([, request]) => request.suggestions).length, 1);
  await f.movePerson(1); assert.equal(f.person.value.id, 2);
  assert.equal(f.calls.pages.at(-1)[1].suggestions, true);
  assert.equal(f.peopleNeedingReview.value, 1);
});
test('person navigation follows the complete supplied view beyond 100 and preserves tab filters', async t => {
  const people = Array.from({ length: 140 }, (_, i) => person(i + 1));
  const f = await fixture(t, { props: { person: people[99], peopleView: { sort: 1, filter: 'named', search: 'Trip' } }, roster: () => people });
  assert.deepEqual(f.calls.people[0], ['library-a', { sort: 1, filter: 'named', search: 'Trip' }]);
  f.showConfirmed.value = true; await flush();
  f.changeMode('suggestions'); await flush();
  f.tentative.value = true; await flush();
  await f.movePerson(1);
  assert.equal(f.person.value.id, 101);
  assert.equal(f.reviewMode.value, 'suggestions');
  assert.equal(f.showConfirmed.value, true);
  assert.equal(f.tentative.value, true);
  assert.equal(f.calls.pages.at(-1)[1].personId, 101);
  assert.equal(f.calls.pages.at(-1)[1].offset, 0);
  assert.deepEqual(f.calls.events.at(-1), ['person-changed', { ...people[100], _libraryId: 'library-a' }]);
  await f.movePerson(-1); assert.equal(f.person.value.id, 100);
});

test('person navigation has no wrap and pending choices block moving and ignoring until applied', async t => {
  const people = [person(1), person(2)];
  const f = await fixture(t, { props: { person: people[0] }, roster: () => people });
  assert.equal(f.previousPerson.value, undefined);
  await f.movePerson(-1); assert.equal(f.person.value.id, 1);
  f.toggle(f.faces.value[0], 'confirm');
  await f.movePerson(1); f.requestIgnore();
  assert.equal(f.canMove.value, false); assert.equal(f.canIgnore.value, false);
  assert.equal(f.person.value.id, 1); assert.equal(f.confirmIgnoring.value, false);
  await f.apply(); await f.movePerson(1);
  assert.equal(f.person.value.id, 2); assert.equal(f.nextPerson.value, undefined);
  await f.movePerson(1); assert.equal(f.person.value.id, 2);
});

for (const [index, expected] of [[0, 2], [1, 3], [2, 2]]) {
  test(`Ignore confirms only the reviewed group and advances correctly from position ${index}`, async t => {
    let people = [person(1), person(2), person(3)];
    const f = await fixture(t, { props: { person: people[index] }, roster: () => people,
      ignore: (_library, target) => { people = people.filter(row => row.id !== target.id); } });
    f.changeMode('suggestions'); await flush();
    f.requestIgnore(); assert.equal(f.confirmIgnoring.value, true);
    assert.deepEqual(f.calls.ignores, []); // Opening confirmation has no side effects.
    f.confirmIgnoring.value = false; // Cancel the existing confirmation.
    assert.equal(f.person.value.id, index + 1);
    f.requestIgnore(); await f.confirmIgnore();
    assert.equal(f.calls.ignores.length, 1);
    assert.deepEqual(f.calls.ignores[0], ['library-a', person(index + 1), true]);
    assert.equal(f.person.value.id, expected);
    assert.equal(f.reviewMode.value, 'suggestions');
    assert.deepEqual(f.calls.writes, []); // Unaccepted suggested faces are not changed.
    assert.equal(f.calls.events.some(event => event[0] === 'close'), false);
  });
}

test('ignoring the only person closes review even if the refreshed view contains that ignored row', async t => {
  const target = person(1);
  const f = await fixture(t, { props: { person: target }, roster: () => [target] });
  f.requestIgnore(); await f.confirmIgnore();
  assert.equal(f.calls.events.filter(event => event[0] === 'close').length, 1);
});

test('failed Ignore leaves review open and exposes the error without changing faces', async t => {
  const f = await fixture(t, { props: { person: person(1) }, ignore: () => { throw Error('Person changed'); } });
  f.requestIgnore(); await f.confirmIgnore();
  assert.match(f.error.value, /Person changed/);
  assert.equal(f.person.value.is_ignored, false);
  assert.equal(f.confirmIgnoring.value, false);
  assert.deepEqual(f.calls.events, []);
  assert.deepEqual(f.calls.writes, []);
});

test('if the list refresh fails after Ignore, Retry advances without repeating the committed Ignore', async t => {
  let fail = false;
  const f = await fixture(t, { props: { person: person(1) }, roster: () => {
    if (fail) throw Error('List unavailable');
    return [person(1), person(2)];
  }, ignore: () => { fail = true; } });
  f.requestIgnore(); await f.confirmIgnore();
  assert.match(f.navigationError.value, /List unavailable/);
  assert.equal(f.canMove.value, false);
  assert.equal(f.ignoredAdvance.value.id, 1);
  assert.equal(f.calls.events.some(event => event[0] === 'close'), false);
  fail = false; await f.refreshNavigation();
  assert.equal(f.person.value.id, 2);
  assert.equal(f.ignoredAdvance.value, null);
  assert.equal(f.calls.ignores.length, 1);
});

test('duplicate Ignore and library changes cannot act on another catalogue', async t => {
  let finish;
  const f = await fixture(t, { props: { person: person(1) }, ignore: () => new Promise(resolve => { finish = resolve; }) });
  f.requestIgnore(); const ignoring = f.confirmIgnore();
  await f.confirmIgnore(); f.close();
  assert.equal(f.calls.ignores.length, 1);
  f.libConfig._libraryId = 'library-b'; await flush();
  finish(); await ignoring;
  assert.equal(f.calls.events.filter(event => event[0] === 'close').length, 1);
  assert.equal(f.calls.events.some(event => event[0] === 'person-changed'), false);
  assert.equal(f.calls.people.length, 1);
});

test('late face responses from another person cannot replace the active person grid', async t => {
  let finish;
  const f = await fixture(t, { props: { person: person(1) }, roster: () => [person(1), person(2)],
    page: async (_library, request) => {
      if (request.personId === 1 && finish !== undefined) return new Promise(resolve => { finish = resolve; });
      return { total: 1, has_more: false, faces: [face(request.personId)] };
    } });
  finish = true; const old = f.load();
  // A completed newer request permits normal navigation; the old response stays delayed.
  f.loading.value = false; await f.movePerson(1);
  finish({ total: 1, has_more: false, faces: [face(999)] }); await old;
  assert.equal(f.person.value.id, 2);
  assert.equal(f.faces.value[0].id, 2);
});

test('the close button follows pending choices across tabs and returns to OK after Apply', async t => {
  const source = await readFile(new URL('../src/components/FaceReviewDialog.vue', import.meta.url), 'utf8');
  const { descriptor } = parse(source);
  const closeButton = descriptor.template.content.match(/<button\b[^>]*@click="close"[^>]*>[\s\S]*?<\/button>/)[0];
  const render = compile(closeButton);
  const f = await fixture(t, { props: { person: person(1) } });
  const label = () => {
    const context = { $t: key => key, saving: f.saving.value, pendingCount: f.pendingCount.value, close: f.close };
    const texts = [];
    function visit(node) {
      if (typeof node === 'string') texts.push(node);
      else if (Array.isArray(node)) node.forEach(visit);
      else if (node?.children) {
        if (node.children.default) visit(node.children.default()); else visit(node.children);
      }
    }
    visit(render(context, []));
    return texts.find(text => text === 'msgbox.ok' || text === 'msgbox.cancel');
  };
  assert.equal(label(), 'msgbox.ok');
  f.toggle(f.faces.value[0], 'confirm');
  f.changeMode('suggestions'); await flush(); assert.equal(label(), 'msgbox.cancel');
  await f.apply(); assert.equal(label(), 'msgbox.ok');
});
