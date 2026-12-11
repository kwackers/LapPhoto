import test from 'node:test';
import assert from 'node:assert/strict';
import { computed, effectScope, nextTick, reactive, ref, watch } from 'vue';
import ts from 'typescript';
import { functionSource, readSource } from './helpers/source.mjs';

const source = readSource(new URL('../src/components/Content.vue', import.meta.url));
const between = (start, end) => source.slice(source.indexOf(start), source.indexOf(end, source.indexOf(start)));
const functions = between('const FILE_TYPE_IMAGE =', 'const emptyFilesMessage =')
  + between('const activeFileTypeMask =', 'const handleSortTypeSelect =')
  + functionSource(source, 'browserQuery');
function fixture(t, legacyFavorite = false) {
  const scope = effectScope();
  t.after(() => scope.stop());
  const deps = {
    config: reactive({ main: { sidebarIndex: 0 }, search: { fileType: 0, favoritesOnly: legacyFavorite } }),
    browserFilters: reactive({ favorite: -1, rating: -1, culling: -1, tags: -1, ratingOp: 'gte' }),
    SIDEBAR: { SMART_ALBUM: 9 }, tempViewMode: ref('none'), isScanStreamingMode: ref(false),
    computed, ref, watch, rememberFocusedFileForPresentationRefresh() {},
  };
  const api = scope.run(() => new Function(...Object.keys(deps), ts.transpile(functions, { target: ts.ScriptTarget.ES2022 })
    + ';return {setBrowserFileType, browserQuery, isBrowserFilterDisabled};')(...Object.values(deps)));
  return { ...deps, ...api };
}

test('Favorite filtering composes with media types and selecting All keeps it', t => {
  const f = fixture(t);
  f.browserFilters.favorite = 1;
  f.setBrowserFileType(5);
  assert.equal(f.config.search.fileType, 5);
  assert.equal(f.browserQuery({ searchFolder: '/photos' }).browserFilters.favorite, 1);
  f.setBrowserFileType(0);
  assert.equal(f.config.search.fileType, 0);
  assert.equal(f.browserFilters.favorite, 1);
});

test('legacy Favorite settings migrate once into the unified filter state', async t => {
  const f = fixture(t, true);
  assert.equal(f.browserFilters.favorite, 1);
  assert.equal(f.config.search.favoritesOnly, false);
  await nextTick();
  f.browserFilters.favorite = 0;
  await nextTick();
  assert.equal(f.browserFilters.favorite, 0, 'the migrated toggle cannot re-enable Favorites');
  f.config.search.favoritesOnly = true;
  await nextTick();
  assert.equal(f.browserFilters.favorite, 1, 'asynchronously restored old settings also migrate');
  assert.equal(f.config.search.favoritesOnly, false);
});

test('smart albums and scanning bypass browser filters without editing their saved rules', t => {
  const f = fixture(t);
  f.browserFilters.favorite = 1;
  const album = { rules: [{ field: 'rating', value: 5 }, { field: 'file_type', value: 4 }] };
  const before = structuredClone(album);
  for (const scanning of [false, true]) {
    f.config.main.sidebarIndex = scanning ? 0 : f.SIDEBAR.SMART_ALBUM;
    f.isScanStreamingMode.value = scanning;
    assert.equal(f.isBrowserFilterDisabled.value, true);
    const query = f.browserQuery(album);
    assert.deepEqual(query.browserFilters, {});
    assert.deepEqual(query.rules, before.rules);
    assert.deepEqual(album, before);
    assert.equal(f.browserFilters.favorite, 1);
  }
  f.isScanStreamingMode.value = false;
  assert.equal(f.isBrowserFilterDisabled.value, false);
  assert.equal(f.browserQuery(album).browserFilters.favorite, 1);
});

test('ordinary and collection requests retain independent Favorite filters in a snapshot', t => {
  const f = fixture(t);
  f.browserFilters.favorite = 1;
  for (const params of [{ searchFolder: '/photos' }, { collectionId: 42 }]) {
    const query = f.browserQuery(params);
    assert.deepEqual(query, { ...params, browserFilters: { ...f.browserFilters } });
    f.browserFilters.favorite = 0;
    assert.equal(query.browserFilters.favorite, 1);
    assert.equal('browserFilters' in params, false);
    f.browserFilters.favorite = 1;
  }
});

test('browser media masks are normalized independently of Favorite filtering', t => {
  const f = fixture(t);
  f.browserFilters.favorite = 1;
  for (const [input, expected] of [[4, 4], [5, 5], [7, 0], [NaN, 0], [-1, 0]]) {
    f.setBrowserFileType(input);
    assert.equal(f.config.search.fileType, expected);
    assert.equal(f.browserFilters.favorite, 1);
  }
});
