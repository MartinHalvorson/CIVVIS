# The Culture seat at a table of ten

2026-12-29. At the filmed table (Large Pangaea, Online speed, five CIVVIS seats
on Prince against five RHAI v5.224 seats on Emperor, Diplomatic Victory off) a
Culture victory is not on offer to us. It needs more visitors than the most
cultured player keeps at home. In Game 4 at turn 118 that bar was 215; our Culture
seat had three, and made 57 Tourism a turn at turn 114 against the best RHAI
seat's 562.

## Method

`gene_screen` as in `docs/eval/2026-12-29-large-table-rules.md`, with the rule
list that PR ships, 120 maps, seeds 5450000 on. Every arm plays the same maps with
all five of our strategies. Production and Science are a CIVVIS seat's mean at
turn 100, over all five seats; cities lost are the side's in a game. The arms
switched lanes by a private build option; the rule here is the first of them.

| | Baseline | Culture leaves at turn 1 | Culture leaves at turn 60 | Idle Domination leaves at turn 60 |
| --- | ---: | ---: | ---: | ---: |
| Production | 234 | +15 (z +4.6) | +4 (z +1.4) | +6 (z +3.6) |
| Science | 98 | +8 (z +5.2) | +3 (z +2.4) | +3 (z +3.7) |
| Cities lost | 5.3 | -1.0 (z -2.5) | -0.4 (z -1.3) | -0.0 (z -0.1) |
| Cities taken | 0.38 | +0.05 (z +0.5) | +0.02 (z +0.2) | -0.31 (z -3.0) |
| That seat's wins | 0 of 120 | 5 (z +2.3) | 4 (z +2.0) | 1 (z +1.0) |
| CIVVIS wins | 31% | +2 points (z +0.4) | -3 (z -0.9) | 0 (z 0.0) |

The seat itself was at 0 wins in about 440 earlier games of this table.

## What changed

In a free-for-all of eight players or more without Barbarians, at a level that
gives the rivals a bonus, a Culture seat plays for Science from its first turn.
Everything the rule reads is on the setup screen. On level terms, with fewer than
eight players, and with Science Victory off, nothing changes. Played over the
recorded states of Game 4, the new decider puts that seat on Science from turn 2.

## What this does not show

- CIVVIS's share of games did not move by an amount this many games can see. The
  gain is in output and in cities kept.
- The Domination seat stays as it is. Leaving early gives some output, no wins,
  and most of the cities it takes.
- Only this table size and level were played. Eight and nine players are assumed
  to be like ten.
