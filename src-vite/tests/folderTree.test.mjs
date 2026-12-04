import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';

const api = readFileSync(new URL('../src/common/api.js', import.meta.url), 'utf8');
const fetchSource = api.slice(api.indexOf('export async function fetchFolder('), api.indexOf('\nexport async function ', api.indexOf('export async function fetchFolder(') + 1));
const utils = readFileSync(new URL('../src/common/utils.ts', import.meta.url), 'utf8');
const scrollSource = utils.slice(utils.indexOf('export function scrollToFolder('), utils.indexOf('\nlet originalMediaBaseUrl', utils.indexOf('export function scrollToFolder(')));
const scrollFactory = (raf) => new Function('requestAnimationFrame', ts.transpile(scrollSource.replace('export ', ''), { target: ts.ScriptTarget.ES2022 }) + ';return scrollToFolder;')(raf);

test('one folder fetch retains bulk decorations without per-child IPC calls', async () => {
  const libConfig = { _libraryId: 'library-a' };
  const folder = { path: '/photos', is_favorite: true, children: Array.from({ length: 500 }, (_, i) => ({ path: `/photos/${i}`, is_excluded_from_search: i === 499 })) };
  const calls = [];
  const fetchFolder = new Function('libConfig', 'invoke', fetchSource.replace('export ', '') + ';return fetchFolder;')(libConfig, async (...args) => { calls.push(args); return folder; });
  assert.equal(await fetchFolder('/photos', false, 3), folder);
  assert.deepEqual(calls, [['fetch_folder', { path: '/photos', isRecursive: false, sort: 3, libraryId: 'library-a' }]]);
  assert.equal(folder.children[499].is_excluded_from_search, true);
});

test('a folder response from the previous library is discarded', async () => {
  const libConfig = { _libraryId: 'library-a' };
  let resolve;
  const pending = new Promise(done => { resolve = done; });
  const fetchFolder = new Function('libConfig', 'invoke', fetchSource.replace('export ', '') + ';return fetchFolder;')(libConfig, () => pending);
  const response = fetchFolder('/photos', false);
  libConfig._libraryId = 'library-b'; resolve({ path: '/photos', children: [] });
  assert.equal(await response, null);
});

test('scroll restoration identifies a nested path even when folder database IDs are absent', () => {
  const scrolled = [];
  const nodes = ['/photos/A', '/photos/B/客户[1]'].map(path => ({ dataset: { folderPath: path }, scrollIntoView: () => scrolled.push(path) }));
  const root = { isConnected: true, querySelectorAll: () => nodes };
  scrollFactory(() => assert.fail('No retry should be needed'))(root, '/photos/B/客户[1]');
  assert.deepEqual(scrolled, ['/photos/B/客户[1]']);
});

test('scroll restoration waits for rendering and stops when the old tree is removed', () => {
  const queued = [], scrolled = [];
  let nodes = [];
  const root = { isConnected: true, querySelectorAll: () => nodes };
  const scroll = scrollFactory(fn => queued.push(fn));
  scroll(root, '/photos/B'); assert.equal(queued.length, 1);
  nodes = [{ dataset: { folderPath: '/photos/B' }, scrollIntoView: () => scrolled.push('B') }];
  queued.shift()(); assert.deepEqual(scrolled, ['B']);
  nodes = []; scroll(root, '/photos/C'); root.isConnected = false;
  queued.shift()(); assert.equal(queued.length, 0);
});
