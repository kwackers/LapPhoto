# Frontend tests

Use Node.js 24 or newer and pnpm. From `src-vite`:

```sh
pnpm install --frozen-lockfile
pnpm run test:setup
pnpm test
pnpm run build
```

`test:setup` downloads Playwright's Chromium headless shell once. The default cache is the ignored repository folder `.cargo/playwright-browsers`; `PLAYWRIGHT_BROWSERS_PATH` can override it. On Linux, install the browser's system prerequisites with `pnpm exec playwright install-deps chromium` if needed. The Windows and Ubuntu CI jobs install these prerequisites and run the full frontend suite and production build.

`pnpm test` discovers every `tests/*.test.mjs` and `tests/*.test.ts` file, including browser tests. It enables the VM module support used by the existing fixtures and uses Node's native TypeScript support. A missing dependency/browser, an empty selection or a failing test produces a nonzero exit status. Tests are never silently skipped because setup is missing.

For an explicitly smaller run:

```sh
pnpm run test:unit
pnpm run test:browser
pnpm test --test-name-pattern="face"
```

The unit command excludes only `*.browser.test.mjs` files; the browser command runs only those files. The full command includes both. Existing commands such as `pnpm run test:xmp`, `test:startup` and `test:file-info` remain available. No tests are intentionally skipped in the full frontend baseline. Node's VM Modules experimental warning is expected; it is not a skipped or failed test.

These are frontend logic/component fixtures plus a Chromium keyboard-event regression test. They do not constitute an end-to-end test of the installed Tauri application. They use synthetic inputs and mocks rather than personal catalogues, photos, model weights or network AI services.

## Audit of the old 40 failures

Reproduced on Windows on 11 December 2026: **455 passed, 40 failed**, before repairs. The table accounts for every reported failure. A file-level loading failure could conceal several tests, so the number of runnable tests increases when loading is repaired.

| Test file / failures | Finding and repair |
| --- | --- |
| `animatedHoverPreview` / 5 | The extracted source extended into the unrelated album-path composable. Extract the actual preview functions and availability predicate. Replace the former per-preview attribute-check assumptions with current timer cancellation, file-change, cloud-flag and availability checks. Original reads now pass through the native media transport's live cloud-file guard. |
| `cloudFileRefresh` / 13 | CRLF prevented import removal, so fixtures failed before exercising refresh. Normalize source line endings; retain success, partial failure, cancellation, warning and library-scope assertions. |
| `copyFilePaths` / 1 | A source slice included another exported function. Remove all module export modifiers from that fixture. Keep the RAW-primary clipboard policy assertions. |
| `cullingPersistence` / 3 | LF-only closing-brace matching produced empty snippets on Windows. Extract the three actual API functions using the TypeScript parser. Keep invalid-ID and zero-row-write checks. |
| `favoritesFilter` / 5 | Tests addressed removed toggle functions and predated unified browser filters. Test current Favorite/media-type composition, one-time legacy migration, immutable query snapshots, and Smart Album/scanning bypass without editing saved rules. |
| `fileInfoMetadata` / 1 | The empty-state boundary assumed nothing followed the outer panel; the face-review dialog now follows it. Read normalized source and end at the panel boundary. |
| `filterSelection` / 1 file-level | A multiline LF-only boundary failed on CRLF source. Normalize source before selecting the existing selection-restoration code. |
| `imageNavigatorLifecycle` / 2 | The fixture omitted manual-zoom state and the expected viewport omitted `isZoomFit`. Supply the real state contract and assert the new field alongside the existing coordinates and dimensions. |
| `libraryPanelVisibility` / 1 file-level | CRLF left module imports in a function fixture. Normalize source; retain settings persistence and visibility tests. |
| `offlineCatalog` / 1 file-level | CRLF prevented module loading. Once loading worked, repair stale clipboard-helper locations, an omitted dedup invalidation dependency, false/undefined menu-disabled semantics, and assumptions about removed cloud-download actions and pre-transport preload checks. Keep RAW pair policy, offline clipboard checks, recovery selection and queued-preload cancellation. |
| `rawDisplay` / 1 | A source slice reached a later export. Extract only the actual preview-URL function and retain export-versus-browsing assertions. |
| `shortcutsLayout` / 1 | A macOS Command-key event was tested against the machine's default Windows bindings. Specify macOS for that assertion; retain digit/numpad physical-key tests. |
| `sidebarCounts` / 2 | One expectation omitted the deliberate clearing of browser filters for category totals; another fixture lacked current scoped-search dependencies. Assert the cleared copy and unchanged source filters, retaining text/visual deduplication. |
| `startup` / 1 | The fixture pulled in an unrelated sidebar-migration watcher. Limit the slice to startup and exercise the actual disabled updater, asserting a single warmup and no update activity for either legacy setting. |
| `tagFilter.browser` / 1 file-level | Playwright was not a declared dependency. Pin it in the manifest/lockfile and provide an explicit browser setup command. The real keyboard-dispatch ordering test remains included. |
| `xmpWriteback` / 1 file-level | CRLF prevented module loading. Also replace a later stale rename-function boundary with parser-based extraction. Keep transfer-batch cleanup, partial XMP failure and rename-error assertions. |

No production-code defect was established by this audit. The repairs change tests, their dependencies, documentation and CI; application behaviour and the installed executable remain unchanged. The native media-server regression also checks a temporary Windows file marked offline is refused by the transport used for hover/preload reads.

Final Windows baseline: **573 passed, 0 failed, 0 skipped**. The increase from 495 reported tests consists of 49 previously hidden by file-loading failures, 26 tests in the two TypeScript files omitted by the old command, and three source-helper regression tests. The production frontend build also passes. CI results are separate from local validation; see the repository's **Frontend tests** workflow for Windows/Ubuntu results.

## Maintaining source fixtures

Use `helpers/source.mjs` when reading source for a fixture. It normalizes LF/CRLF. Prefer `functionSource` or `declarationSource` to selecting code by an unrelated following comment or function. Component scripts are parsed through Vue's SFC parser, and absent declarations fail explicitly. Provide external dependencies in the fixture; do not stub the function whose behaviour the test is intended to verify.

When a test fails after a refactor, first establish whether it reached the behaviour under test. If expectations describe a removed interface, move the regression coverage to the current path and preserve its purpose. Do not add a skip or weaken an assertion simply to restore a green result.
