# The simulated RHAI field at a table of ten

2026-12-29. Six filmed Hot Seat games of 12-28 and 12-29 ("Series 4" and
"Series 5"): Large Pangaea, Online speed, 15 city-states, no Barbarians,
Diplomatic Victory off, five CIVVIS seats on Prince against five RHAI v5.224
seats on Emperor. RHAI won five of the six, at turns 132, 132, 137, 145, 150 and
159 (median 141).

## What was wrong

`gene_screen --rival-mod rhai-5-live --rival-live-yields` read RHAI's cities,
army and yields for this table from six-player games. Its rivals grew too
slowly, so our own seats looked strong: CIVVIS won 27 of 32 simulated games
(84%) where it had won one film in six.

## What the field does now

At Emperor and Online speed with eight majors or more, the chairs follow the
filmed rivals' cities, army, soldiers, yields a citizen and Tourism, and each of
the five keeps the share of the mean its rank had. On 32 simulated games
(seeds 5400000 on), against the films:

| At turn 100 | RHAI, filmed | RHAI, simulated | CIVVIS, filmed | CIVVIS, simulated |
| --- | ---: | ---: | ---: | ---: |
| Cities | 16 | 11 | 8 | 8 |
| Citizens | 111 | 74 | 58 | 62 |
| Science | 182 | 127 | 99 | 100 |
| Culture | 166 | 118 | 80 | 79 |
| Army | 2,084 | 1,803 | 638 | 574 |

Our own seats match to turn 100. The rivals still have too few cities on this
map, so the field is weaker than the films from turn 80 on. CIVVIS won 9 of
those 32 games (28%), and they ended at turn 152 in the median against 141.

## Rivals turn on a seat close to its win

In the Hot Seat games since 12-17, a CIVVIS seat finished its third space
project or passed three quarters of the visitors it needed 24 times. Of 58
rivals at peace with it and no friend of it, 40 (69%) were at war with it within
three turns. Of 28 friends and allies, one was. No file of RHAI's says so. The
chairs now do the same: `stops_the_leader` in `src/rival_war_pace.rs`.

## New options of `gene_screen`

- `--one-of-each-lane`: the measured seats play the victories of `--target-mix`
  in turn, as a filmed table seats one of each strategy.
- `--lane-genes FILE`: what a seat of each lane adds, as
  `deploy/lane-force-on/` does for a filmed one.
- `--auto-arms-off PERMILLE`: leaves off, at random for each seat, the rules that
  `large_no_barbarians_planning_game` arms by itself. They have no gene, so no
  screen could price them before.
