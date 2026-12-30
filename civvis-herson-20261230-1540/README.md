# Checking the Settler results

Start with [the study](settler-study.md). In this directory, run
`python3 audit.py` with Python 3.10 or later and assertions enabled.
No additional packages or network connection are needed. This checks
the shared baseline outcomes on each seed and recomputes the 24 rows
in the three tables, including 20,000 resamples per comparison.
The expected output is in [audit.log](audit.log).

## What the files measure

- [paired-results.csv](paired-results.csv) has 2,400 comparisons from
  3,600 simulated games on 1,200 distinct seeds. Each seed appears
  once for each comparison that shares the baseline game. The on and
  off suffixes refer to the named rule. The baseline is on for Search
  and Immediate, off for Price. The two assisted samples use different
  sets of maps. Their names in the CSV are `science` and `timing`.
  CPU and elapsed columns contain 100 times the natural log of seconds
  per turn, so paired differences give 100 times the log ratio.
- [walks.csv](walks.csv) covers 250 Settlers in 42 recorded games.
  The delta column counts turns from first sight to a verified order.
  Blank cells mean no observation in the study window.
- [orders/summary.json](orders/summary.json) covers 150 recordings and
  18,920 decision frames. [verify-example.log](verify-example.log)
  checks the one changed opening through turn 55 without explanations.
  [cost.csv](cost.csv) records twelve paired replays of that opening.
- [post.log](post.log) and [live-latest.json](live-latest.json) check
  a Deity game that used the merged fix. The stranded condition did
  not occur in the opening. See [the change](https://civvis.ai/github/pull/13030)
  and [the study](https://civvis.ai/github/pull/13026).
- [protocol.md](protocol.md), [analysis_plan.md](analysis_plan.md)
  and [timing.md](timing.md) preserve the plans. The initial draft
  assumed three turns. Reading the implementation established a
  four-turn delay at Online speed for mixed and unassisted profiles
  and zero for the assisted benchmark. The report uses these values.
  Check the plans with `shasum -a 256 -c protocol.sha256`.

The portable archive contains the analysis tables, paired outcomes,
decision summaries and checks. Its table check starts at the paired
CSV. The full local evidence directory retains the source records.

## Local evidence

The directories `mixed`, `science`, `unassisted` and `timing` each
contain six raw game files and their manifest, configured rule sets,
readback, pairs and summary. The full checks in `analyze.py` and
`verify.py` cover map and seat identity, active rules, builds, settings,
per-block outcomes and comparison with the hosted screen. See
[verified.log](verified.log) and [delayed.json](delayed.json).

The original and edited replay builds are `before` and `after`.
Verify them with `shasum -a 256 -c builds.sha256`.
[harness.log](harness.log) records all ten focused tests.
The [ledger snapshot](ledger-finish.txt) ends at 17:38:50 UTC.
[brake-merged.json](brake-merged.json) and
[display-merged.json](display-merged.json) record the two merges.
Run `shasum -a 256 -c final.sha256` in this directory to verify
the archived inputs and results.
