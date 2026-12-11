# LapPhoto work plan

Last updated: 11 December 2026.

This is the ongoing checklist for the next round of work. Add new items here, retain the item IDs when referring to them in chats or commits, and tick items only after implementation and relevant checks are complete. Record the completion date, commit and validation beside completed work. The order below is the current recommendation and can be changed as priorities develop.

## Current tested baseline

Executable baseline: [`4b6e3594`](https://github.com/kwackers/LapPhoto/commit/4b6e3594a58f9ffd5d04c10f78a8878016fb14b4), on [`codex/recovery-release`](https://github.com/kwackers/LapPhoto/tree/codex/recovery-release).

- [x] Combined Assigned faces / Suggested matches review, page-wide choices, pending-aware OK/Cancel, person navigation and Ignore from review.
- [x] Whole-group **Assign to person…**, with confirmation and Undo through person merge history.
- [x] Reuse unchanged automatic group IDs and portraits; generate only missing active portraits, skip ignored groups, and report cancellable thumbnail progress.
- [x] Prefer local originals for review crops and cache the cropped results, with cached-photo fallback for unavailable originals.
- [x] Push source and verify the private recovery archive locally, including restoring source from the baseline plus the update without contacting upstream.

Executable validation: 452 native tests passed, 10 ignored. The current frontend source baseline is now 573 passed, 0 failed and 0 skipped; see the P1 completion record below. Catalogue-copy and Windows checks passed, including group assignment/Undo, unchanged portrait reuse, and original-photo crop caching. Original face decisions were preserved. Dropbox cloud synchronisation and running the package on another Windows machine remain unverified.

## P1 — Establish a dependable frontend test baseline (complete)

- [x] **P1.1** Classify all 40 existing failures into test setup, outdated expectations and actual application defects.
- [x] **P1.2** Repair missing mocks/dependencies and module-loading problems. Examples in the current results include missing `useAlbumRootPath` / `watch` test bindings, import/export handling and unavailable Playwright.
- [x] **P1.3** Investigate remaining assertion failures, including expectations affected by deliberate fork changes such as disabling the updater. Fix application defects where found; keep meaningful regression coverage.
- [x] **P1.4** Document repeatable test commands and any intentionally skipped tests with their reasons.

Completed 11 December 2026 in [`958c00c3`](https://github.com/kwackers/LapPhoto/commit/958c00c3a188b254c968cda2605a0fe735411588). All 40 former failures are classified in the [test guide and audit](src-vite/tests/README.md). The full command includes browser and TypeScript tests: **573 passed, 0 failed, 0 skipped** on Windows. The production frontend build and the native media-server regression, including an offline-file refusal check, passed. Fresh [Windows and Ubuntu CI runs](https://github.com/kwackers/LapPhoto/actions/runs/48742142858) also passed: 573 tests, no failures or skips, and successful production builds on each platform. The stable Playwright pin for clean installs is recorded in [`7b5118ca`](https://github.com/kwackers/LapPhoto/commit/7b5118caf340767716b36f33d5ae2597f6b19b8f). No production application code changed and the installed executable remains at the baseline above.

Done when: the supported test suite passes, intentional exclusions are explicit, and new failures can be distinguished reliably from setup problems.

## P2 — Measure and improve large-library performance

- [ ] **P2.1** Record timings for detection/embedding, face matching/grouping, thumbnail work and database updates on representative incremental folder additions.
- [ ] **P2.2** Measure how face matching scales as the catalogue grows. The current clustering graph still walks face pairs; cached embeddings avoid repeated recognition inference but do not remove that matching cost.
- [ ] **P2.3** Use those measurements to select the next optimisation: candidate lookup, image I/O, database work or optional GPU inference. Benchmark on the actual machine before choosing a GPU backend or changing model execution.
- [ ] **P2.4** Validate any optimisation against known matching examples and preservation of confirmed identities, ignored people, rejected regions, corrections, cancellation and library boundaries.

Done when: the next bottleneck is measured, a targeted improvement is demonstrated, and recognition quality and saved decisions are retained.

## P3 — Reduce remaining face-review clicks

- [ ] **P3.1** Add a **People needing review** filter for people with unconfirmed assigned faces, with clear counts.
- [ ] **P3.2** Add navigation to the next person with unconfirmed faces, respecting the current search and sort. Define suggestion-tab behaviour separately so it does not require eagerly calculating every person's suggestions.
- [ ] **P3.3** After Undo, show/select the restored group even when the previous Named/Unknown filter or search would hide it.
- [ ] **P3.4** Check that these changes preserve pending edits and existing Previous/Next person behaviour.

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
