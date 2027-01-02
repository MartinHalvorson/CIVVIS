# Player Elo in Civilization VI

**Your Elo** estimates how strongly the player is performing in this game. It
uses the fixed [Civilization VI ladder](ELO.md#a-live-game-of-civilization-vi),
where stock Emperor is 1662 and stock Deity is 1944. A reading can exceed Deity.
The mod keeps no player history and uploads nothing. Even a strong opening can
be hundreds of points away from the final reading.

## What changed

The earlier estimate asked which difficulty typically built an empire like
this one. That undervalued a player keeping up without the AI's bonuses. It
also treated five CIVVIS opponents on Prince as five 1000-rated opponents when
setting expectations, even though the board forecast knew who controlled them.

The new calibration measures an unbonused CIVVIS seat against stock opponents.
For a proposed Elo, give each seat weight `10^(Elo / 400)`. Its share of the
total is its predicted chance to win. Find the rating that predicts the number
of wins recorded against the actual opposition. The six-player subgroups also
get a weak prior centred on the pooled six-player rating with a 200-point
standard deviation.

| Table | CIVVIS wins | Reference Elo |
| --- | ---: | ---: |
| Duel | 77 / 361 | 1504 |
| Six players, pooled | 215 / 499 | 2059 |
| Six, all victory paths enabled | 126 / 207 | 2226 |
| Six, Diplomatic off | 46 / 111 | 2012 |
| Six, Diplomatic and Religious off | 43 / 181 | 1808 |

These are estimates for this mix of games and agent versions. The differences
between groups need not be caused by the victory settings. Other victory sets
use the pooled reference. Three to five seats interpolate by the logarithm of
the number of rivals. Larger tables use the six-player reference. For a CIVVIS
rival, add the level's difference from Prince to its reference. This extrapolates
the effect of bonuses. The board forecast already includes control, so it
continues to receive only the handicap and the control flag.

A rival counts as CIVVIS's only when the engine plays it. In Hot Seat, online, or
when the engine could not load, Civ VI's own AI plays it with CIVVIS priorities, and
the handicap alone rates it. An engine that stops during a game leaves the rating
of the rivals it played. A start after the Ancient era has no benchmark for the
empire. The estimate then starts from the rivals' handicap, so that a loss alone
cannot read as strength.

## From a position to a rating

1. Compare the empire with unbonused seats at the same turn and table size.
   Fit how differences in score, military, cities, technologies, production,
   net gold, science, culture and diplomatic points change the odds of winning.
   The fit allows separate early and late weights. It constrains the weights
   to be nonnegative.
2. The player may play very differently from CIVVIS. Compare CIVVIS and stock
   Prince seats on the same map and turn to learn how much the empire resembles
   each. A pace below Prince further reduces confidence in the stronger estimate.
   Average the two estimates' win chances against the actual field, then convert
   the result back to Elo.
3. Update for the board. Compare only met rivals, and take an unmet one to be as
   likely to win as the met ones are on average. Weight this forecast by the
   fraction of rivals met and give the remaining weight to the surviving seats'
   ratings. Meeting one struggling neighbour gives little evidence about four
   unseen rivals. A met rival that falls stays met, with an empire of nothing. So
   its fall makes neither the unmet ones stronger nor the board less certain, and
   does not lower the rating. The one exception is a fall that brings another
   rival closer to a Culture victory, as the player is then worse off. A rival
   that fell before contact leaves the count. An observable expedition in flight
   counts by its arrival in both parts, so a rival's launch never raises the
   rating.
4. Apply the existing win and placement adjustments to that expectation. A win
   earns at least the strongest rival's rating. A defeat cannot improve the
   starting estimate. Both are worth exactly what the page gave for them on the
   same figures: the place among the losers is an estimate from those figures, and
   the end of the game adds nothing to it. So a defeat never raises the rating. An
   eliminated player has no cities left and ends lower than the last page said.
   Whatever cannot be read of them counts as nothing. If teams or unknown
   handicaps prevent a reliable comparison, the mod falls back to the original
   empire-only reading.

## How well it predicts outcomes

The new fit uses 860 distinct starts with recorded results, including 37
eliminations. It excludes other rival AI mods. Split by start into five folds,
fit the new parameters on four and replay the other fold through the Lua code.
Only pre-result snapshots with a usable empire from turn 10 onward count.
One duel had none. Each game gets equal total weight, regardless of length.

The first two columns of errors use the chance implied by the rounded rating
on the pause menu. The last two use the board forecast directly. Brier score
is average squared error against a win (1) or loss (0). Lower is better.

| Sample | Elo before | Elo after | Forecast before | Forecast after |
| --- | ---: | ---: | ---: | ---: |
| Six players, 499 games | 0.277 | 0.150 | 0.185 | 0.157 |
| Six players, turns 10–49, 455 games | 0.351 | 0.190 | 0.269 | 0.187 |
| Duels, 360 games | 0.077 | 0.065 | 0.068 | 0.063 |
| Duels, turns 10–49, 350 games | 0.101 | 0.079 | 0.096 | 0.081 |

As a separate check, fit on starts before December 31, 2026 UTC. On the next
128 six-player games the Elo error fell from 0.559 to 0.303. CIVVIS won 85% of
those games, a sharp shift from the full sample. Accuracy can drift as the
agent improves. The unchanged 1,512-game board model can overlap these records.
The split holds out games from the new calibration only. These checks measure
how well the rating predicts CIVVIS results against stock AI. Human skill,
mixed tables and bonuses on CIVVIS seats still need direct validation.

## Reproducing the check

Use Python 3.12 with NumPy and Lupa with Lua 5.1. The pinned ledger and the
earlier report must be available locally. Keep the extracted games outside
the checkout. The check prints log loss and Brier score by table and turn band.

```sh
games="$(mktemp)"
python3 tools/game_elo/player.py take --ledger 6fa38a1cdaa5033e2646e0370791ba054463ad1b "$games"
python3 tools/game_elo/player.py check "$games" --before 18fb44985b
python3 tools/game_elo/player.py check "$games" --before 18fb44985b --since 20261231
python3 tools/game_elo/player.py fit "$games" --write
```

The last command writes the same parameters to
[`PlayerElo.lua`](../tools/civ6_control/rivals/PlayerElo.lua) and
[`player_elo.json`](../data/player_elo.json) for the live standings.
