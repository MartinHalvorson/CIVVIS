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

## Tried against the plan as merged

The night after the merge, each against the merged plan on block A (the seat won 13 games
there and CIVVIS 63 of 120). None was taken.

| The Culture seat | Its wins | CIVVIS wins | What it did |
| --- | ---: | ---: | --- |
| Keeps its Faith for Culture: no soldiers, missionaries or mosques | 11 | 61 | The Faith lay unspent; 34 less Tourism at turn 130 |
| Buys Rock Bands before soldiers | 13 | 63 | 0.1 more concerts a game |
| Goes on with Science without Holy Sites | 9 | 56 | More Culture and Production at turn 100, nothing later |
| The same, and Computers from turn 95 | 10 | 60 | The same |
| Theater Squares and their buildings ahead of nearly everything | 10 | 54 | |
| Cannot lose a city (a ceiling, not a rule) | 15 | 63 | 1.7 more cities and 109 more Tourism at turn 140 |
| RHAI's Tourism towards CIVVIS a quarter lower (a ceiling, not a rule) | 12 | 64 | RHAI won 23 games by Culture instead of 27, and 33 by Science instead of 30 |

**Quicker digs.** A seat that counts only the digs still to be done, buys an Archaeologist
it would wait more than a turn for and sends each to its own site had 1.0 more Artifacts
and 3.2 more visitors (z 3.8) at turn 130 on the 113 maps of block A that were read, and
won 13 games instead of 11. The bar for taking it was set before a game of 240 fresh maps
(seeds 7800480 on): visitors at turn 130 up by z 2 or more. They rose by 0.9 (z 1.5), the
seat won 13 games instead of 12 and CIVVIS 95 both times. It is left out.

**Where strong Culture seats lose.** In 168 games the seat was among the five best in
Science at turn 80. CIVVIS's Culture seat won 32 of them, another CIVVIS seat 57, RHAI by
Science 53 and RHAI by Culture 26. More Tourism alone does not answer the 53.

## What this does not show

- That CIVVIS wins more games. The gain in all is within chance; what is sure is that the
  seat wins by Culture more often than it won by Science, at no cost to the others.
- Only ten players were played. Eight and nine are assumed to be alike.
