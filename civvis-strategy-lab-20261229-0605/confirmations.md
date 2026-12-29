## Fresh maps in two blocks

The first two changes are adding `science-feudalism-for-builders` at `e1489a49eb` and removing `industrial-zone-claims-the-producer-queue` at `5edb512d6e`. The latter asks whether tying up the best production city for an Industrial Zone repays the time. Another comparison adds `science-denial-trains-spies` at `e70964e73e`. Since #12284 a seat can already train a Spy in response to a visible space race. This test asks whether to build Spies earlier. At the same revision, remove `outgunned-seat-opens-armed` to measure the combined Archer and Oligarchy preference. This run predates the Maya and Nubia edits. The IZ repeat uses the newer `e70964e73e` revision for an independent test by opening strength. `whole` uses the common rules without a seat bonus and assigns a mix of targets with all victories open. `science` uses the Science rules and the same level 2 seat bonus as in the exploratory tests. In both profiles the five opponents play the calibrated RHAI v5 simulation.

The arrows go from baseline to proposed change within each block. The change in win rate and its paired standard error pool the two blocks of that row. The status comes directly from the screening tool, which reports the rule on minus off and also looks at survival, early losses and relative score. Read the opposite direction for a removal. A shift in one block does not establish a gain.

| Change, profile | Maps per block | First wins | Second wins | Gained / lost | Win change (pp ± SE) | Status |
|---|---:|---:|---:|---:|---:|---|
| Add Feudalism, whole | 300 | 130 → 131 | 134 → 131 | 5 / 7 | -0.33 ± 0.58 | `sign-flip` |
| Add Feudalism, science | 400 | 190 → 189 | 201 → 198 | 65 / 69 | -0.50 ± 1.45 | `sign-flip` |
| Remove IZ queue, whole | 300 | 133 → 140 | 131 → 130 | 26 / 20 | +1.00 ± 1.13 | `sign-flip` |
| Remove IZ queue, science | 300 | 139 → 140 | 157 → 153 | 28 / 31 | -0.50 ± 1.28 | `consistent-weak` |
| Remove IZ queue repeat, science | 500 | 250 → 245 | 238 → 229 | 40 / 54 | -1.40 ± 0.97 | `consistent-weak` |
| Add Spy training, whole | 400 | 179 → 181 | 179 → 176 | 13 / 14 | -0.12 ± 0.65 | `sign-flip` |
| Add Spy training, science | 400 | 209 → 209 | 191 → 197 | 45 / 39 | +0.75 ± 1.15 | `consistent-weak` |
| Remove Armed opening, whole | 400 | 189 → 186 | 164 → 185 | 116 / 98 | +2.25 ± 1.83 | `confirmed-hurts` |
| Remove Armed opening, science | 400 | 196 → 196 | 206 → 206 | 0 / 0 | +0.00 ± 0.00 | `inert` |

The next table uses the screen's count of pairs where its measured outcomes changed. A different order alone need not reach those outcomes. Production and Science are paired differences at turn 100. Timing is the mean of 100 times the natural log of the per-turn ratio for the same seed, with a paired standard error. A positive value means more time. These are costs of playing the resulting games on shared runners, which can differ in game state and workload.

| Change, profile | First seed | Changed pairs | Production | Science | CPU per turn (log %) | Elapsed per turn (log %) |
|---|---:|---:|---:|---:|---:|---:|
| Add Feudalism, whole | 1863800000 | 64 | -0.04 ± 0.39 | +0.01 ± 0.15 | +0.29 ± 1.02 | +0.15 ± 1.03 |
| Add Feudalism, science | 1863600000 | 676 | -1.26 ± 4.19 | +0.43 ± 2.18 | +0.58 ± 1.13 | +0.53 ± 1.15 |
| Remove IZ queue, whole | 1863200000 | 308 | -0.83 ± 0.40 | +0.37 ± 0.16 | +1.06 ± 1.18 | +0.92 ± 1.18 |
| Remove IZ queue, science | 1863400000 | 422 | -0.70 ± 3.02 | +1.27 ± 1.63 | +0.48 ± 1.04 | +0.42 ± 1.07 |
| Remove IZ queue repeat, science | 1868500000 | 685 | -4.81 ± 2.05 | -2.13 ± 1.29 | -0.05 ± 0.48 | -0.10 ± 0.48 |
| Add Spy training, whole | 1866300000 | 336 | +0.02 ± 0.05 | -0.01 ± 0.02 | -0.19 ± 0.92 | -0.31 ± 0.93 |
| Add Spy training, science | 1866500000 | 790 | +2.02 ± 1.81 | -1.52 ± 1.14 | +0.95 ± 1.57 | +0.91 ± 1.57 |
| Remove Armed opening, whole | 1870000000 | 793 | +1.73 ± 1.53 | +1.91 ± 0.69 | -0.15 ± 0.41 | -0.18 ± 0.41 |
| Remove Armed opening, science | 1870200000 | 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -0.03 ± 1.74 | -0.09 ± 1.76 |

To reproduce a row, use the stated revision, set `PROFILE` to the suffix in that row and `GENOME` to `live` for whole or `live-science` for Science. Set `TAG` to the full name above, `N` to maps per block, `SEED` to the first seed and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile "rhai-5-live-$PROFILE" --baseline-genome "$GENOME" \
    --genes "$TAG" --games "$N" --start-seed "$SEED" \
    --confirm-blocks 2 --block-stride 100000 --work-dir "$DIR"
```
