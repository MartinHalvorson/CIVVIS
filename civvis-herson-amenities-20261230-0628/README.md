# CIVVIS luxury strategy evidence, 30 December 2026

Start with [the review](strategy-review.md). It separates the Civilization VI
order change in [#12922](https://github.com/OWNER----------/CIVVIS/pull/12922)
from simulated economic decisions in the [study](https://github.com/OWNER----------/CIVVIS/pull/12929).
The study reports observations on matched data. No later live result is assumed.

## Simulated games

- [Initial plan](protocol.md) and [follow-up plan](unassisted-protocol.md)
- [Comparisons](paired-games.csv) and [paired outcomes](paired-outcomes.csv).
  Each row compares a rule enabled with the same rule disabled. Positive
  numbers favor enabling the rule. In the outcomes file, result is 1 when
  only the enabled seat won, −1 when only the disabled seat won, and 0
  when their win outcomes matched. The first two profiles each share one
  baseline across two comparisons. This accounts for 1,500 comparisons
  in 2,400 games.
- [Mixed](sim-whole), [Science with bonuses](sim-science) and [Science
  without bonuses](sim-unassisted) contain the raw games, genomes, run
  manifests, readbacks, and effects by profile. The raw baseline has the
  rule enabled. Each variant disables one rule. Use the signed results
  in paired-games.csv for the effect of enabling it.
- [Game settings verification](verify-trials.log) and [report table checks](verify-report.log).
  Run `python3 verify-report.py` here to repeat the checks against the CSVs.

## Recorded trade menus and replays

- [Effects by cohort](trade-effect.json) and [matched rounds](trade-rounds.csv).
  In trade-rounds.csv, asked counts all seller slots. requested_before counts
  the types selected in the original order. requested_min_after and
  requested_max_after give the bounds with the new ordering. closed counts
  the original deals that actually closed. No synthetic close is counted.
- [Full order replay](replays-study-recent-holdout.json), [later game](replays-later.json),
  [exhaustive check](exhaust.log), [processor measurements](cost.log) and
  [controller tests](cand2.log). The final replay supersedes the earlier
  development checks.
- [Code merge](trad-merged.json) and [live ledger snapshot](ledger-final.txt).
  A green merge and a run with that revision are separate observations.
