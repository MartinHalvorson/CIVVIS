# Early trade routes and city growth

Start with trade-study.md. To verify the results in an extracted folder, use Python 3.11 or later and the standard library.

```sh
shasum -a 256 -c checksums.sha256
shasum -a 256 -c protocol.sha256
python3 native.py > native-rebuilt.txt
diff -u native.txt native-rebuilt.txt
python3 tables.py > tables-rebuilt.txt
diff -u tables.txt tables-rebuilt.txt
```

## Recorded openings

- recordings.csv lists all game IDs, assigned victory targets and counts of frames and proposed routes through turn 99. The first 151 games supply the observations. The 43 with both removal columns also supply the destination comparisons. The remaining games test the wartime change on later samples.
- offers.csv lists matches to actual starts. The missing Trader flag requires the ID to be absent from both active routes and units. Empty follow-up fields indicate no observation. The order receipt identifies the unit and turn. The board identifies the destination. A legal menu may be truncated.
- quoted.csv compares the original destination with a proposal for the same Trader and origin after removing one valuation. The off columns remove the rule in the first column. One departure has no matched alternative.
- changed.csv lists every frame changed by the final wartime patch. Empty route fields mean no departure order in that frame. Any subsequent observations describe the historical game. The independent sample includes two frames on the same turn at Angkor Thom and two starts by one Heidelberg Trader. The follow-up field cannot count prevented losses.
- firststep.log and freshsteps.log show the original boards for inspected starts, including cases changed only by a discarded variant. guard-noreasons.log checks that turning off explanations reproduced each affected game's orders. cost.csv records alternating measurements at London.
- guard-review.patch is the change in #13125. guard-2.patch is the earlier version retained with the evaluation plans. Historical controller input is available separately by game ID under runs in the CIVVIS ledger. The archive reproduces the arithmetic from exported rows without a game installation.

## Simulated games

paired-results.csv contains matched off and on outcomes. Mixed and Science each reuse one on game per seed for the two comparisons. Repeat has one comparison per seed. Science and Repeat give the measured empire Emperor assistance. The independent repeat was chosen after observing Science. The three samples remain separate. The final wartime change is absent from these simulations.

The compressed game rows, active rule files and scripts for rebuilding the paired data are in the companion trade-games.zip. Both archives use the same tables.py.
