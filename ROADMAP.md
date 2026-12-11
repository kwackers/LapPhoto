# LapPhoto work plan

Last updated: 11 December 2026.

This is the ongoing checklist for the next round of work. Add new items here, retain the item IDs when referring to them in chats or commits, and tick items only after implementation and relevant checks are complete. Record the completion date, commit and validation beside completed work. The order below is the current recommendation and can be changed as priorities develop.

## Current tested baseline

Executable baseline: [`dec996e4`](https://github.com/kwackers/LapPhoto/commit/dec996e442f4d642b0be97d6fb38725718faa9ac), on [`codex/recovery-release`](https://github.com/kwackers/LapPhoto/tree/codex/recovery-release).

- [x] Combined Assigned faces / Suggested matches review, page-wide choices, pending-aware OK/Cancel, person navigation and Ignore from review.
- [x] Whole-group **Assign to person…**, with confirmation and Undo through person merge history.
- [x] Reuse unchanged automatic group IDs and portraits; generate only missing active portraits, skip ignored groups, and report cancellable thumbnail progress.
- [x] Prefer local originals for review crops and cache the cropped results, with cached-photo fallback for unavailable originals.
- [x] Accelerate original-photo detail resizing with the existing Lanczos3 CPU implementation; retain models, alignment, matching thresholds and unsupported-format fallback.
- [x] People needing review, unconfirmed-face counts, next outstanding review navigation and visible selection after Undo.
- [x] Push source and verify the private recovery archive locally, including restoring source from the baseline plus the update without contacting upstream.

Executable validation: 457 native tests passed, 10 existing fixture-dependent tests ignored; 580 frontend tests passed, 0 failed and 0 skipped. The offline release build and Windows review-filter/navigation check passed. All three original catalogues matched their safety snapshots before installation and after the UI trial; test choices were cancelled without applying them. Existing review, assignment/Undo, cancellation, portrait-cache and library-scope checks remain included. Dropbox cloud synchronisation and running the package on another Windows machine remain unverified.

## P1 — Establish a dependable frontend test baseline (complete)

- [x] **P1.1** Classify all 40 existing failures into test setup, outdated expectations and actual application defects.
- [x] **P1.2** Repair missing mocks/dependencies and module-loading problems. Examples in the current results include missing `useAlbumRootPath` / `watch` test bindings, import/export handling and unavailable Playwright.
- [x] **P1.3** Investigate remaining assertion failures, including expectations affected by deliberate fork changes such as disabling the updater. Fix application defects where found; keep meaningful regression coverage.
- [x] **P1.4** Document repeatable test commands and any intentionally skipped tests with their reasons.

Completed 11 December 2026 in [`958c00c3`](https://github.com/kwackers/LapPhoto/commit/958c00c3a188b254c968cda2605a0fe735411588). All 40 former failures are classified in the [test guide and audit](src-vite/tests/README.md). The full command includes browser and TypeScript tests: **573 passed, 0 failed, 0 skipped** on Windows. The production frontend build and the native media-server regression, including an offline-file refusal check, passed. Fresh [Windows and Ubuntu CI runs](https://github.com/kwackers/LapPhoto/actions/runs/48742142858) also passed: 573 tests, no failures or skips, and successful production builds on each platform. The stable Playwright pin for clean installs is recorded in [`7b5118ca`](https://github.com/kwackers/LapPhoto/commit/7b5118caf340767716b36f33d5ae2597f6b19b8f). P1 changed no production application code; the installed executable was subsequently updated by P2.

Done when: the supported test suite passes, intentional exclusions are explicit, and new failures can be distinguished reliably from setup problems.

## P2 — Measure and improve large-library performance (complete)

- [x] **P2.1** Record timings for detection/embedding, face matching/grouping, thumbnail work and database updates on representative incremental folder additions.
- [x] **P2.2** Measure how face matching scales as the catalogue grows. The current clustering graph still walks face pairs; cached embeddings avoid repeated recognition inference but do not remove that matching cost.
- [x] **P2.3** Use those measurements to select the next optimisation: candidate lookup, image I/O, database work or optional GPU inference. Benchmark on the actual machine before choosing a GPU backend or changing model execution.
- [x] **P2.4** Validate any optimisation against known matching examples and preservation of confirmed identities, ignored people, rejected regions, corrections, cancellation and library boundaries.

Completed 11 December 2026: safe diagnostics in [`63319e21`](https://github.com/kwackers/LapPhoto/commit/63319e2113876512f1b779177bfade458848c0df), validated resize optimisation and release in [`87ac2de2`](https://github.com/kwackers/LapPhoto/commit/87ac2de243e5540747834e98298b6ff5db431cfc). On 18 representative photos, three release repetitions per path, nine large face-bearing photos averaged **2,797 → 774 ms (3.61×)** and the complete sample **1,538 → 523 ms (2.94×)**. These are sample measurements, not a whole-library guarantee. Original resizing was the main bottleneck; models, five-point alignment and matching thresholds are retained. Slow-photo progress now updates between ten-file batches.

Exact graph construction took **2.22 seconds for 8,512 eligible faces**, with the existing quadratic scaling; unchanged-group database commit took 182 ms. Cached original-photo review crops took about 1–5 ms after their first generation. The eight original same-person examples lost no positive connections across all four UI thresholds; one borderline connection gained a correct match. Additional named-person targets, face counts/boxes and protected catalogue decisions passed. Existing vectors need no reset or regeneration. See [measurements, limitations and diagnostic instructions](docs/face-indexing-performance.md).

Validation: **456 native passed, 10 existing fixture-dependent tests ignored; 573 frontend passed, no failures/skips**. The offline release build, packaged-model smoke check, original-catalogue checks and installed Windows startup passed. Fresh [Windows and Ubuntu CI](https://github.com/kwackers/LapPhoto/actions/runs/48777143716) passed the full frontend suite and production builds.

The private recovery update is saved locally under `2026-12-11/face-indexing-87ac2de2`. Baseline-plus-update restoration verified 79,891 files and all three libraries, restored the source/submodules without contacting upstream, and passed a fresh offline frontend dependency install, 572 unit tests and production frontend build. Runnable/recovery ZIP CRCs and local Dropbox SHA-256 copies passed. Cloud synchronisation remains P5 work.

Done when: the next bottleneck is measured, a targeted improvement is demonstrated, and recognition quality and saved decisions are retained.

## P3 — Reduce remaining face-review clicks (complete)

- [x] **P3.1** Add a **People needing review** filter for people with unconfirmed assigned faces, with clear counts.
- [x] **P3.2** Add navigation to the next person with unconfirmed faces, respecting the current search and sort. Define suggestion-tab behaviour separately so it does not require eagerly calculating every person's suggestions.
- [x] **P3.3** After Undo, show/select the restored group even when the previous Named/Unknown filter or search would hide it.
- [x] **P3.4** Check that these changes preserve pending edits and existing Previous/Next person behaviour.

Completed 11 December 2026 in [`dec996e4`](https://github.com/kwackers/LapPhoto/commit/dec996e442f4d642b0be97d6fb38725718faa9ac). **People needing review** lists active groups with unconfirmed assigned faces in the visible photo scope, with per-group face counts alongside the existing photo counts. Its **Review Faces…** button opens the selected or first group; Previous/Next follows outstanding groups in the current search and sort. Applying the last pending faces removes that group from the queue while leaving its review open until the user moves or closes it. In other views, **Next needing review** on Assigned faces skips reviewed/ignored groups without wrapping. Suggested matches remain loaded on demand for the open person, and their completion is separate from assigned-face counts.

Undo now clears restrictive search/filter settings, selects the restored identity and scrolls it into view beyond the first sidebar page. Tests cover filter-before-pagination, visible scope, multiple faces in one photo, count refresh after confirmation/rejection, pending edits, existing Previous/Next, order beyond 100 people, suggestion behaviour and stale library responses. **457 native tests passed, 10 existing fixture-dependent ignored; 580 frontend tests passed, zero failures/skips.** The production frontend/offline native builds and [Windows/Ubuntu CI](https://github.com/kwackers/LapPhoto/actions/runs/48854151117) passed. Windows UI checks verified filter results, counts, Previous/Next and pending-choice blocking/Cancel. All three saved catalogues matched pre-upgrade fingerprints after testing. No model, schema or dependency changes; existing face decisions and P2's performance improvement are retained.

The cumulative private recovery update is saved locally under `2026-12-11/people-review-dec996e4`, to apply directly over the full `79f9c0ab` baseline. All 79,879 manifested update members were SHA-256 checked while packaging; runnable/recovery ZIP CRCs, a local source-bundle restore and Dropbox copy checksums passed. It retains P2's build inputs/caches and fresh consistent copies of all three catalogues. P2's full baseline-plus-update restore/offline frontend trial remains the toolchain/dependency verification; P3 changes none of those inputs. Cloud synchronisation remains unverified.

Done when: users can move through outstanding assigned-face reviews without repeatedly opening empty reviews, and Undo visibly returns the restored group.

## P4 — Develop content search and optional Qwen captioning

- [x] **P4.0** Compare Florence-2-large-ft and Qwen3-VL-4B-Instruct on the same 20-photo sample. User review preferred Qwen. This remains a separate experiment, not an integrated app feature.
- [ ] **P4.1** Evaluate existing CLIP search with representative real queries and expected matches. Make it clear when results come from photo content versus filenames/metadata.
- [ ] **P4.2** Integrate optional Qwen descriptions and suggested tags for selected photos/folders, with a resumable queue, pause/cancel and useful progress reporting.
- [ ] **P4.3** Store generated text separately from user-written descriptions/tags, retain its model/version provenance, and provide review before accepting suggestions. Keep XMP writeback an explicit choice.
- [ ] **P4.4** Benchmark caption throughput and possible acceleration on a manageable batch before processing the whole collection. The earlier CPU trial averaged about 12.7 seconds per photo; that is a small-sample measurement, not a whole-library runtime guarantee.

Done when: selected batches can be processed and searched reliably, interrupted work resumes, and generated suggestions cannot overwrite manual metadata silently.

## P5 — Complete off-computer recovery checks

- [ ] **P5.1** Confirm that the current Dropbox recovery files have actually synchronised to the cloud; local copies and checksums are already verified.
- [ ] **P5.2** Test the runnable package on another Windows machine, including runtime prerequisites, packaged models and opening an isolated library copy.
- [ ] **P5.3** Record the result, prerequisites and any recovery-instruction changes without putting personal data or model weights in the public repository.

Done when: an off-computer copy is confirmed and the runnable package has passed a separate-machine trial.

## Continuing constraints

- Keep the current face-recognition model while carrying out these priorities unless a model change is separately agreed.
- Preserve named identities, confirmations, corrections and reversible Ignore / Not a face / merge decisions. Use catalogue copies for tests that modify face data.
- Keep automatic updates disabled. Keep public source separate from private models, executable recovery packages and personal library backups.
- Keep temporary packaging copies under control after recovery verification; retain required models, toolchains and build caches.

## Additional work

Add further requests here with a stable ID, priority, acceptance criteria and completion evidence. New recommendations remain proposed work until prioritised.
