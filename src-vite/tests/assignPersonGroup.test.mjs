import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { parse, compileTemplate } from '@vue/compiler-sfc';
import { ref, computed, watch, nextTick, reactive, effectScope } from 'vue';
import ts from 'typescript';

const source = await readFile(new URL('../src/components/AssignPersonDialog.vue', import.meta.url), 'utf8');
const { descriptor, errors } = parse(source);
assert.deepEqual(errors, []);
assert.deepEqual(compileTemplate({ source: descriptor.template.content, filename: 'AssignPersonDialog.vue', id: 'assign-person' }).errors, []);
const ast = ts.createSourceFile('AssignPersonDialog.ts', descriptor.scriptSetup.content, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const code = ts.transpile(ast.statements.filter(node => !ts.isImportDeclaration(node)).map(node => node.getFullText(ast)).join('\n'), { target: ts.ScriptTarget.ES2022 });
const person = (id, name = `Person ${id}`) => ({ id, name, is_ignored: false });
const flush = async () => { await nextTick(); await new Promise(resolve => setImmediate(resolve)); };
const deferred = () => { let resolve, reject; const promise = new Promise((yes,no) => { resolve=yes; reject=no; }); return { promise, resolve, reject }; };
async function fixture(t, { targets = async () => [person(1),person(2,'Ally')], assign = async () => person(2,'Ally') } = {}) {
  const calls = { targets: [], writes: [], events: [] }, mounted = [], unmounted = [];
  const libConfig = reactive({ _libraryId: 'a' });
  const props = reactive({ source: person(1), libraryId: 'a', indexing: false });
  const scope = effectScope();
  const dependencies = { ref, computed, watch, nextTick, libConfig,
    defineProps: () => props, defineEmits: () => (...args) => calls.events.push(args),
    useI18n: () => ({ t: key => key }), useUIStore: () => ({ pushInputHandler() {}, removeInputHandler() {}, isInputActive: () => true }),
    window: { addEventListener() {}, removeEventListener() {} },
    onMounted: fn => mounted.push(fn), onUnmounted: fn => unmounted.push(fn),
    setTimeout, clearTimeout,
    getFacePersonTargets: async (...args) => { calls.targets.push(args); return targets(...args); },
    assignPersonGroup: async (...args) => { calls.writes.push(JSON.parse(JSON.stringify(args))); return assign(...args); },
  };
  const component = scope.run(() => new Function(...Object.keys(dependencies), code + '\nreturn {search,targets,selectedId,selectedTarget,confirmTarget,loading,saving,error,load,requestAssign,assign,close};')(...Object.values(dependencies)));
  let disposed=false;
  const dispose=()=>{ if(!disposed){disposed=true;unmounted.forEach(fn=>fn());scope.stop();} };
  t.after(dispose);
  for (const fn of mounted) fn(); await flush();
  return { ...component, calls, props, libConfig, dispose };
}
test('the picker excludes the source and ignored people, and choosing/cancelling never writes', async t => {
  const f = await fixture(t, { targets: async () => [person(1),person(2,'Ally'),{ ...person(3),is_ignored:true }] });
  assert.deepEqual(f.targets.value.map(p => p.id), [2]);
  f.selectedId.value = 2; f.requestAssign();
  assert.equal(f.confirmTarget.value.name, 'Ally'); assert.deepEqual(f.calls.writes, []);
  f.confirmTarget.value = null; f.close();
  assert.deepEqual(f.calls.events, [['close']]); assert.deepEqual(f.calls.writes, []);
});
test('confirmation assigns the captured whole group once with both expected identities', async t => {
  const pending = deferred(); const f = await fixture(t, { assign: () => pending.promise });
  f.selectedId.value=2; f.requestAssign();
  const saving=f.assign(); await f.assign(); f.close();
  assert.equal(f.calls.writes.length,1); assert.deepEqual(f.calls.events, []);
  assert.deepEqual(f.calls.writes[0], ['a',person(1),person(2,'Ally')]);
  pending.resolve(person(2,'Ally')); await saving;
  assert.deepEqual(f.calls.events, [['assigned',{ ...person(2,'Ally'),_libraryId:'a' }]]);
});
test('changing search clears old selection immediately and discards stale results', async t => {
  let delayed; const f=await fixture(t, { targets: async (_library, query) => {
    if(query==='Old') return delayed.promise;
    return query==='#205' ? [person(205,'Dawn')] : [person(2,'Ally')];
  } });
  f.selectedId.value=2; delayed=deferred(); f.search.value='Old'; await nextTick(); const old=f.load();
  f.search.value='#205'; await nextTick(); await f.load();
  delayed.resolve([person(9)]); await old;
  assert.equal(f.selectedId.value,null); assert.deepEqual(f.targets.value.map(p=>p.id),[205]);
  f.requestAssign(); await f.assign(); assert.deepEqual(f.calls.writes,[]);
});
test('errors keep the picker open and permit a retry; indexing blocks assignment', async t => {
  let fail=true; const f=await fixture(t, { assign: async () => { if(fail)throw Error('Target changed'); return person(2,'Ally'); } });
  f.selectedId.value=2; f.props.indexing=true; f.requestAssign(); await f.assign(); assert.deepEqual(f.calls.writes,[]);
  f.props.indexing=false; f.requestAssign(); await f.assign();
  assert.match(f.error.value,/Target changed/); assert.equal(f.confirmTarget.value,null); assert.deepEqual(f.calls.events,[]);
  fail=false; f.requestAssign(); await f.assign(); assert.equal(f.calls.events[0][0],'assigned');
});
test('library changes and unmount discard late success and errors without selecting another library', async t => {
  for(const mode of ['library','unmount']) for(const failure of [false,true]) {
    const pending=deferred(); const f=await fixture(t,{assign:()=>pending.promise});
    f.selectedId.value=2; f.requestAssign(); const saving=f.assign();
    if(mode==='library')f.libConfig._libraryId='b';else f.dispose(); await flush();
    if(failure)pending.reject(Error('Old library error'));else pending.resolve(person(2,'Ally'));
    await saving;
    assert.deepEqual(f.calls.events,mode==='library'?[['close']]:[]); assert.equal(f.error.value,'');
  }
});
test('a failed target search cannot reuse an old selection', async t => {
  let fail=false; const f=await fixture(t,{targets:async()=>{ if(fail)throw Error('Unavailable');return [person(2,'Ally')]; }});
  f.selectedId.value=2; fail=true; await f.load();
  assert.equal(f.targets.value.length,0); f.requestAssign(); await f.assign(); assert.deepEqual(f.calls.writes,[]);
  assert.match(f.error.value,/Unavailable/);
});
