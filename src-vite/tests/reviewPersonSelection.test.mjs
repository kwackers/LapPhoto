import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { ref, nextTick } from 'vue';
import { parse } from '@vue/compiler-sfc';
import ts from 'typescript';

const source = await readFile(new URL('../src/components/Person.vue', import.meta.url), 'utf8');
const { descriptor } = parse(source);
const script = ts.createSourceFile('Person.ts', descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const names = ['selectReviewPerson', 'refreshReviewPeople', 'revealPerson', 'groupAssigned', 'confirmUndoMerge'];
const code = ts.transpile(script.statements.filter(node => ts.isFunctionDeclaration(node) && names.includes(node.name?.text))
  .map(node => node.getFullText(script)).join('\n'), { target: ts.ScriptTarget.ES2022 });
function fixture() {
  const rows = Array.from({ length: 240 }, (_, i) => ({ id: i + 1, _libraryId: 'a' }));
  const state = { selectedPerson: ref(rows[0]), allPersons: ref(rows.slice(0,100)), hasMorePersons: ref(true),
    isLoadingPersons: ref(false), faceReview: ref({ person: rows[0] }), libConfig: { _libraryId: 'a' },
    assignPerson: ref(rows[0]), personFilter: ref('unknown'), personSearch: ref('Person 1') };
  Object.assign(state, { undoSaving: ref(false), lastMerge: ref({ id: 12, can_undo: true }), undoMerge: ref(true) });
  const calls = [], scrolled = [], events = [], notices = [];
  let gate;
  const deps = { ...state, isPersonMounted: true, nextTick,
    clearTimeout, loadLastMerge: async () => events.push('history'), emit: event => events.push(event),
    toast: { success: message => notices.push(message), error: message => notices.push(message) }, t: key => key, getPersonDisplayName: person => person.name,
    cancelRenamePerson() {}, undoPersonMerge: async () => ({ id: 205, name: 'Restored', is_named: false }),
    selectPerson: person => { state.selectedPerson.value = person; },
    loadPersons: async reset => {
      calls.push(reset);
      if (gate) await gate;
      const offset = reset ? 0 : state.allPersons.value.length;
      state.allPersons.value = reset ? rows.slice(0,100) : [...state.allPersons.value, ...rows.slice(offset,offset+100)];
      state.hasMorePersons.value = state.allPersons.value.length < rows.length;
    },
    document: { getElementById: id => ({ scrollIntoView: () => scrolled.push(id) }) },
  };
  const component = new Function(...Object.keys(deps), `let reviewSelectionRequest=0,personSearchTimer=null;\n${code}\nreturn {selectReviewPerson,refreshReviewPeople,groupAssigned,confirmUndoMerge};`)(...Object.values(deps));
  return { ...state, ...component, calls, scrolled, events, notices, gate: promise => { gate = promise; } };
}
test('review navigation expands the sidebar past its first page and scrolls to the selected person', async () => {
  const f = fixture();
  await f.selectReviewPerson({ id: 205, _libraryId: 'a' });
  assert.equal(f.selectedPerson.value.id, 205);
  assert.equal(f.allPersons.value.length, 240);
  assert.deepEqual(f.calls, [true,false,false]);
  assert.deepEqual(f.scrolled, ['person-205']);
  f.calls.length = 0; await f.selectReviewPerson({ id: 206, _libraryId: 'a' });
  assert.deepEqual(f.calls, []);
});
test('refresh after Apply or Ignore keeps a later selected person visible', async () => {
  const f = fixture();
  await f.selectReviewPerson({ id: 205, _libraryId: 'a' });
  await f.refreshReviewPeople();
  assert.equal(f.allPersons.value.some(row => row.id === 205), true);
  assert.equal(f.scrolled.at(-1), 'person-205');
});
test('rapid navigation, closing review and library switches prevent stale scrolling', async () => {
  for (const action of ['next','close','library']) {
    const f = fixture();
    let finish; f.gate(new Promise(resolve => { finish = resolve; }));
    const old = f.selectReviewPerson({ id: 205, _libraryId: 'a' });
    let newer;
    if (action === 'next') newer = f.selectReviewPerson({ id: 206, _libraryId: 'a' });
    if (action === 'close') f.faceReview.value = null;
    if (action === 'library') f.libConfig._libraryId = 'b';
    finish(); await old; await newer;
    assert.deepEqual(f.scrolled, action === 'next' ? ['person-206'] : []);
  }
});
test('whole-group assignment clears the old search, reveals the destination and refreshes Undo', async () => {
  const f=fixture();
  await f.groupAssigned({id:205,name:'Ally',is_named:true,_libraryId:'a'});
  assert.equal(f.assignPerson.value,null);assert.equal(f.personFilter.value,'named');assert.equal(f.personSearch.value,'');
  assert.equal(f.selectedPerson.value.id,205);assert.equal(f.allPersons.value.length,240);
  assert.deepEqual(f.scrolled,['person-205']);assert.deepEqual(f.events,['history','editDataChanged']);
  assert.equal(f.notices.length,1);
});
test('an old-library assignment cannot change the current selection or show success', async () => {
  const f=fixture();
  await f.groupAssigned({id:205,_libraryId:'b'});
  assert.equal(f.selectedPerson.value.id,1);assert.deepEqual(f.calls,[]);assert.deepEqual(f.notices,[]);
  let finish;f.gate(new Promise(resolve=>{finish=resolve;}));
  const saving=f.groupAssigned({id:205,_libraryId:'a'});await nextTick();
  f.libConfig._libraryId='b';finish();await saving;
  assert.deepEqual(f.scrolled,[]);assert.deepEqual(f.notices,[]);
});

for (const filter of ['named', 'unknown', 'needs_review']) {
  test(`Undo reveals and scrolls to the restored group beyond page 100 from a restrictive ${filter} search`, async () => {
    const f = fixture(); f.personFilter.value = filter;
    await f.confirmUndoMerge();
    assert.equal(f.personFilter.value, 'all'); assert.equal(f.personSearch.value, '');
    assert.equal(f.selectedPerson.value.id, 205);
    assert.equal(f.allPersons.value.some(person => person.id === 205), true);
    assert.deepEqual(f.scrolled, ['person-205']);
    assert.equal(f.undoMerge.value, false); assert.equal(f.undoSaving.value, false);
    assert.deepEqual(f.notices, ['face_review.merge_undone']);
  });
}

test('a library switch during Undo reveal cannot scroll or display an old success', async () => {
  const f = fixture(); let finish; f.gate(new Promise(resolve => { finish = resolve; }));
  const undoing = f.confirmUndoMerge(); await nextTick(); await nextTick();
  f.libConfig._libraryId = 'b'; finish(); await undoing;
  assert.deepEqual(f.scrolled, []); assert.deepEqual(f.notices, []);
});
