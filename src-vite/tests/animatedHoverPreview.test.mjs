import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { computed, reactive, ref } from 'vue';
import { declarationSource, functionSource } from './helpers/source.mjs';

const source = fs.readFileSync(new URL('../src/components/Thumbnail.vue', import.meta.url), 'utf8');
const body = ts.transpile('let animatedImagePreviewRequest = 0;\n'
  + declarationSource(source, 'canPreviewAnimatedImage') + '\n'
  + functionSource(source, 'startAnimatedImagePreview') + '\n'
  + functionSource(source, 'stopAnimatedImagePreview'), { target: ts.ScriptTarget.ES2022 });
function fixture(cloudOnly = false) {
  let timer;
  const props = reactive({ file: { file_path: '/first.gif', cloud_only: cloudOnly } });
  const show = ref(false);
  const deps = {
    props, computed, originalUnavailable: ref(false), isAnimatableImageFile: ref(true),
    animatedImagePreviewSrc: ref('http://127.0.0.1/media/token/first.gif'),
    setTimeout: callback => { timer = callback; return 1; }, clearTimeout: () => { timer = null; },
    showAnimatedImagePreview: show, isAnimatedImagePreviewReady: ref(false),
  };
  const api = new Function(...Object.keys(deps), 'let animatedImagePreviewTimer = null; ' + body
    + '; return {startAnimatedImagePreview, stopAnimatedImagePreview};')(...Object.values(deps));
  return { ...api, ...deps, show, takeTimer: () => { const callback = timer; timer = null; return callback; } };
}

test('animated hover preview starts locally and never schedules known cloud-only files', () => {
  for (const cloud of [false, true]) {
    const f = fixture(cloud); f.startAnimatedImagePreview();
    const timer = f.takeTimer();
    if (cloud) assert.equal(timer, undefined);
    else { timer(); assert.equal(f.show.value, true); }
  }
});

test('leaving the thumbnail invalidates an already queued timer callback', () => {
  const f = fixture(); f.startAnimatedImagePreview();
  const pending = f.takeTimer(); f.stopAnimatedImagePreview(); pending();
  assert.equal(f.show.value, false);
});

test('switching files or losing availability before the timer fires prevents playback', () => {
  for (const change of [f => { f.props.file.file_path = '/second.gif'; },
    f => { f.props.file.cloud_only = true; }, f => { f.originalUnavailable.value = true; }]) {
    const f = fixture(); f.startAnimatedImagePreview();
    const pending = f.takeTimer(); change(f); pending();
    assert.equal(f.show.value, false);
  }
});

test('a new hover request supersedes the previous request even for the same file', () => {
  const f = fixture(); f.startAnimatedImagePreview();
  const old = f.takeTimer(); f.stopAnimatedImagePreview(); f.startAnimatedImagePreview();
  const current = f.takeTimer(); old(); assert.equal(f.show.value, false);
  current(); assert.equal(f.show.value, true);
});

test('unmount and file-change cleanup invalidate pending animated previews', () => {
  for (const start of ['onBeforeUnmount(() => {', 'watch(() => [props.file.file_path, props.file.live_photo_video_path], () => {']) {
    const begin = source.indexOf(start); assert.notEqual(begin, -1);
    const cleanup = source.slice(begin + start.length, source.indexOf('});', begin));
    const f = fixture(); f.startAnimatedImagePreview(); const pending = f.takeTimer();
    new Function('stopMediaPreview', 'resizeObserver', cleanup)(() => f.stopAnimatedImagePreview(), null);
    pending(); assert.equal(f.show.value, false);
  }
});
