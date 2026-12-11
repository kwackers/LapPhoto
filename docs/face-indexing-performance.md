# Face indexing performance

Measured on 11 December 2026 on Windows, with an Intel Core Ultra 9 285K and 32 GB RAM. Measurements use the release executable, including the normal size-optimised/LTO build settings. Debug timings are not a substitute: caller-side optimisation has a substantial effect on the resize implementation.

## Result and selected change

The expensive stage in large face-bearing JPEGs was resizing the decoded original to a maximum dimension of 4,096 pixels. The application now uses the existing `fast_image_resize` CPU implementation with Lanczos3 for RGB8 originals. The size limit, aspect-ratio rounding, EXIF orientation, five-point alignment, recognition models and matching thresholds are retained. Unsupported colour formats use the reference path. No model download or catalogue reset is required.

| Release sample, three repetitions per photo | Reference mean | Accelerated mean | Speedup |
| --- | ---: | ---: | ---: |
| Nine large face-bearing photos | 2,797 ms | 774 ms | 3.61× |
| All 18 photos, including smaller and face-free controls | 1,538 ms | 523 ms | 2.94× |

These are measurements of the sample, not a promised whole-library speedup. Face-free photos generally avoid opening the original, and photos already below the size limit do not benefit from this resize change.

On the four large event-photo cases, the reference resize averaged about 1,914 ms; the accelerated resize averaged 119 ms. Original reading/decoding averaged about 280–292 ms, landmark refinement 66 ms and embedding inference 166–168 ms per photo. This made resizing the useful first target. GPU inference and approximate face matching were not needed for this change.

Slow-photo progress also updates between the former ten-file batches, so the displayed count advances during more expensive images.

## Matching, database work and portraits

The matching algorithm is retained. The benchmark reads actual eligible embeddings from a consistent catalogue snapshot and samples them evenly across the catalogue. The counts below include potential pairs; co-occurrence and different manual identities can reject pairs before calculating similarity. This snapshot had a high proportion of reviewed/ignored identities.

| Eligible faces | Potential pairs | Graph construction | Label propagation |
| ---: | ---: | ---: | ---: |
| 1,000 | 499,500 | 30 ms | 0.3 ms |
| 2,000 | 1,999,000 | 126 ms | 0.8 ms |
| 4,000 | 7,998,000 | 482 ms | 1.9 ms |
| 8,512 | 36,222,816 | 2,222 ms | 5.7 ms |

The graph remains quadratic. It is currently much smaller than the cost of processing a batch of large originals, but should be remeasured as the number and review state of faces changes. These numbers do not justify an approximate index that could alter recognition results.

An unchanged-group database commit took 182 ms in the disposable catalogue. Per-photo scan/face writes are also recorded separately in the private report using normal autocommit/WAL settings. First original-photo display crops took 280–695 ms in eight cases; repeated reads of those crops took about 1–5 ms and returned identical cached bytes. Existing portrait reuse and missing-only generation remain in place.

## Recognition and state checks

The comparison covers 18 photos, including the eight original same-person examples, four crowded event photos, four additional large photos with named people, and two face-free controls. It compares 41 detected faces over three repetitions:

- Detected face counts and preview-coordinate bounding boxes agree between paths.
- Recognition embedding cosine similarity between paths has a minimum of 0.99805 and mean of 0.99964. This is a numerical comparison, not an accuracy percentage.
- Named-person match targets against confirmed references agree, excluding references from the probe's own photo. The four additional named-person probes retain their expected identity.
- The eight original same-person cases retain every previous positive pair decision at all four UI threshold settings. One borderline pair gains a correct positive connection at the High setting: similarity changes from about 0.54985 to 0.55042. Different implementations round some resized pixels differently; the vectors are not claimed to be bit-identical.
- The catalogue-copy check retains protected confirmations, rejected regions, names, ignored identities and rejection records. The live catalogue is not used for benchmark writes.
- The full native suite passes: 456 tests, with the existing 10 fixture-dependent tests ignored. The full frontend suite passes: 573 tests, no skips or failures. Existing review, Undo, cancellation and library-scope regressions remain included.

The optimisation affects future indexing. Existing embeddings and saved face decisions do not need to be regenerated.

## Repeating the measurement

The release executable has an explicit development diagnostic command:

```powershell
.\target\LapPhoto-0.4.1\LapPhoto.exe --benchmark-face-indexing .cargo\performance\fixture.json .cargo\performance\report.json
```

The diagnostic exits before starting Tauri or opening the application's normal profile. It opens the supplied catalogue read-only, creates a consistent disposable copy, and measures both resize paths with the same loaded models. Database writes and portrait-cache tests use that disposable copy. It refuses to overwrite an existing report. Original photos are only read when locally available.

Example fixture structure, using private paths:

```json
{
  "model_dir": "src-tauri/resources/models",
  "database": ".cargo/performance/snapshot.db",
  "threshold": 0.55,
  "repeats": 3,
  "examples": [
    {
      "id": "large_photo",
      "file_path": "D:/Photos/example.jpg",
      "thumbnail_path": ".cargo/performance/preview.jpg",
      "file_id": 123,
      "face_id": 456
    }
  ]
}
```

`file_id` and `face_id` are optional and must refer to the supplied catalogue when present. They enable scan/face-write and portrait-cache measurements. The thumbnail should be the cached preview used by indexing. `matching_sizes` can optionally override the default 1,000 / 2,000 / 4,000 / full-catalogue samples for a quick smoke check.

Keep fixtures and reports private: reports contain derived face data, including embeddings. The repository's local `.cargo` area is ignored by Git. Public documentation should contain aggregate measurements rather than photo paths, images or biometric fixtures.
