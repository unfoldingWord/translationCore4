# Home check % derivation cost (issue #139), 2026-12-16

Release-build measurement of the per-book check percentage (`tW` + `tN`) derivation in
`HomeSummary` and warm `home/list` / `home/card` reads on the `tc-corpus` Psalms project
(150 chapters, 2,461 verses, 8,212 `en_tn` v92 notes, 7,683 `en_twl` v92 word links, and
decisions).

- **Machine:** Windows 11, AMD Ryzen 7 5825U (Zen 3, 8 cores / 16 threads, 16 GB RAM; SHA
  instructions present, no AVX-512).
- **Base commit:** `b13f4d3c` + issue #139 implementation.
- **Command:**
  ```sh
  cargo run --release -p tc-app --features fixture-backend --example home_bench -- --runs 20
  ```

## Results

| Action | Scale | Runs | Median | p95 | Notes |
|---|---|---:|---:|---:|---|
| Cold summary without checks (`summary_files` + `summary_of`) | `tc-corpus` Psalms (1 book) | 5 | 162.1 ms | 239.5 ms | `BookDraft` + conflicts |
| Cold summary with checks (`tW` + `tN`) | `tc-corpus` Psalms (1 book) | 20 | 1,153.7 ms | 1,218.7 ms | `checkedPct = 74`; runs off UI thread in `HomeSummary` |
| `home/list`, warm (summary kept) | `tc-corpus` Psalms (1 book) | 20 | 0.064 ms | 0.200 ms | Derives 0 checks; reads kept `Summary` |
| `home/card`, warm (summary kept) | `tc-corpus` Psalms (1 book) | 20 | 0.060 ms | 0.157 ms | Derives 0 checks; reads kept `Summary` |

## Notes

- The ~1.15 s cold Psalms summary runs asynchronously in the `HomeSummary` background job
  (`JobKind::HomeSummary`), one project at a time, and is cancelled if the user opens a
  project (`App::cancel_home_summary`).
- Once computed, the `Summary` is cached in memory and persisted per-client under
  `summaries/<folder hash>.json` (`PrefsWriter::record_summary`), keyed by
  `SummaryStamp::with_resources` (project pending/manifest stamp + installed checking
  resource pins). Repeat Home visits and launches read the kept summary in < 0.2 ms p95
  without re-deriving checks or touching project files (`op_counts::home::home_costs_projects_not_history`).
