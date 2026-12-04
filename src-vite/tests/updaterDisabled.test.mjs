import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ref, computed } from 'vue';
import ts from 'typescript';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const source = read('../src/common/updater.ts');
const useAppUpdater = new Function('computed', 'ref', ts.transpile(
  source.replace(/^import .*;\r?\n/gm, '').replace('export function', 'function'),
  { target: ts.ScriptTarget.ES2022 }) + ';return useAppUpdater;')(computed, ref);

test('automatic, manual and stale update actions cannot enable an update or access stored state', async () => {
  const updater = useAppUpdater(ref({ settings: { about: { auto_update: { disabled: 'Manual updates only' } } } }));
  await updater.checkForUpdates(false);
  await updater.checkForUpdates(true);
  await updater.installAvailableUpdate();
  await updater.handleUpdateAction();
  assert.equal(updater.isUpdateActionEnabled.value, false);
  assert.equal(updater.updateAvailable.value, false);
  assert.equal(updater.isCheckingUpdate.value, false);
  assert.equal(updater.isInstallingUpdate.value, false);
  assert.equal(updater.isReleaseNoteVisible.value, false);
  assert.equal(updater.updateButtonText.value, 'Manual updates only');
});

test('the packaged native app exposes no updater capability or upstream update endpoint', () => {
  const config = JSON.parse(read('../../src-tauri/tauri.conf.json'));
  const capabilities = JSON.parse(read('../../src-tauri/capabilities/default.json'));
  assert.equal(config.identifier, 'io.github.kwackers.lapphoto');
  assert.equal(config.bundle.createUpdaterArtifacts, false);
  assert.equal(config.plugins?.updater, undefined);
  assert.equal(capabilities.permissions.some(p => p.startsWith('updater:')), false);
  assert.doesNotMatch(read('../../src-tauri/src/main.rs'), /tauri_plugin_updater/);
});
