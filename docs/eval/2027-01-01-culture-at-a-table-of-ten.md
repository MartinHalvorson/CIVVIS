# CultureShock plays for Culture again at a table of ten

2027-01-01. Since 2026-12-29 a Culture seat at a table of eight or more plays for
Science from its first turn (`docs/eval/2026-12-29-large-table-lanes.md`). Series 5 is
played at such a table: Large Pangaea, Online speed, league rules, five CIVVIS seats on
Prince against five RHAI seats on Emperor. The seat had then won 0 of about 440 games by
Culture. RHAI wins a quarter of its games that way, so the victory is there to be had.

## What was wrong

- **The cards.** A league seat compares its policy cards by their yields. Satellite
  Broadcasts and Online Communities bring Tourism alone and read as worth nothing
  (#13688).
- **The digs.** An Artifact brings 8 Tourism in the league and a work of Art 4. The seat
  kept two Museums for Artifacts at most and one Archaeologist at a time, with some fifty
  sites in reach.
- **The opening.** On Culture from turn 1 the seat had fewer cities and Campuses. Hardly
  anything that brings Tourism can be built before turn 60.

## What changed

- At a large league table whose rivals hold a bonus, a Culture seat plays for Science
  until Online turn 60 and for Culture from then on.
- Where an Artifact brings twice the Tourism of a work of Art, two Museums of three may
  be for Artifacts while there are sites to fill them, and every Museum's worth of empty
  slots has its own Archaeologist.

Other tables and the base game's rules keep the old plan.

## Method

`gene_screen` with the filmed table's settings (world age New, balanced starts, abundant
resources, the league's map ground), 120 maps a block, every version on the same maps and
all five of our strategies at each table. Each step was first played on block A. The
decision was fixed before a game of blocks B and C: Culture is taken when the seat wins
more than on Science and CIVVIS's wins fall by no more than 1 of 100.

Block A, seeds 7590000 on:

| The Culture seat | Its wins | CIVVIS wins |
| --- | ---: | ---: |
| Science all game (the old rule) | 7 | 57 |
| Culture from turn 1 | 4 | 60 |
| Culture from turn 60 | 7 | 57 |
| and the cards | 10 | 62 |
| and the digs | 13 | 63 |

Fresh maps, seeds 7800000 on:

| | Its wins | CIVVIS wins |
| --- | ---: | ---: |
| B, Science all game | 5 | 64 |
| B, Culture with all of it | 12 | 63 |
| C, Science all game | 4 | 53 |
| C, Culture with all of it | 10 | 58 |
| **Both, of 240** | **9 -> 22 (z 2.6)** | **117 -> 121 (z 0.5)** |

The recorded turns 50 to 92 of Series 5 Game 17, played again with this decider, put the
seat on Science at turn 50 and on Culture at turn 60, and its first Theater Square starts
on that turn.

## Tried and left out

- **Computers early** (+50% of all Tourism in the league). Straight from turn 60 it costs
  13% of the Production, from turn 95 it changes nothing.
- **Four Culture seats instead of one.** They won 20 of their 480 seats and CIVVIS 51 of
  120 games instead of 63, because RHAI won 47 Science races instead of about 37. One
  seat of a table plays for Culture.

## What this does not show

- That CIVVIS wins more games. The gain in all is within chance; what is sure is that the
  seat wins by Culture more often than it won by Science, at no cost to the others.
- Only ten players were played. Eight and nine are assumed to be alike.
