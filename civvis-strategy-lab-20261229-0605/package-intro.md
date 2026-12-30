# CIVVIS · December 29 strategy tests

Read [the strategy review](strategy-review.md) for the decision, Herson sources, tradeoffs and cases. The [comparison table](comparisons.csv) has the win counts, changes and uncertainty. The controls are shared across candidates in some runs. A total of paired comparisons is a workload count. It cannot be used as the denominator for a single win rate.

[The nine merges](merge-records.json) identify the commits that landed. A merged revision and a controller observed running a live game are separate facts. None of the performance figures here are a post-deployment win estimate.

## Verify the numbers

Extract this archive into a new directory. Use a regular Python 3.10 or later interpreter with its standard library. From that directory run

```sh
python3 check-results.py
python3 reproduce/show-pair.py --check
```

The first check works from the compressed rows and comparison table. It verifies map coverage, winning seats, gains, losses, uncertainty, costs and selected economy deltas. The second checks the recipes at each end of each block. [Replay instructions](reproduce/README.md) explain how to run one map with the matching source. The local test in [recipe-checks.json](recipe-checks.json) reran three pairs with the archived executables after generating their commands. It compared every game field except timing, and the entire decision journal.

## Inspect a map

For example, look up `bundle-whole` at 1870800034 to find the late Religious defeat. In the compressed data, `base` always refers to the control and `test` to the change. The measured civilization can win by a different condition from its assigned target. The numeric block for a local source comparison is a batch of 16 maps. The tables of outcomes and technology changes combine those batches into one experiment for each run name. The standard two-block tests report each independent set of maps separately.

Every member except the checksum list has a SHA-256 digest in `SHA256SUMS`. The original game recordings, binary executables and host account information are excluded.
