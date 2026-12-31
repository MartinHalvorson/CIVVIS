# The Deity field: a live Deity table beside the self-play tournament

> **Just want to play against CIVVIS AI in Civilization VI?** Get the free **CIVVIS AI fix** Steam Workshop mod via [Steam Mod: CIVVIS AI fix](https://civvis.ai/steam-mod-civvis-ai-fix/) — no app or coding required. This engineering note compares a real Civ VI Deity match against CIVVIS's fast simulator self-play board so AI rules generalize cleanly to Deity.

A dated snapshot, 2026-12-13. The self-play tournament (`gene_screen`, the
continuous batch, [GENE_SCREEN.md](GENE_SCREEN.md)) is six of our own seats at
Prince. The live seat is one of ours against five of the game's AIs, mostly at
Deity. This page sets the two side by side with one set of definitions, says
what the tournament reproduces of a Deity table and what it does not, and
names the tool that prints each number again.

Operator, 2026-12-13: "our self-play tournaments should increasingly reflect
high-level deity gameplay. the barbarians at least should reflect deity
barbarians. self-play won't have the firaxis deity AI but our strategies should
be fairly strong at this point and should challenge all other strategies in
our games."

## What was read

**Live.** The 90 newest finished Deity games on six-player Continents at Online
speed, `civvis-t11-20261208T170342Z` to `civvis-t12-20261213T182324Z`: 67 ended
in a rival's victory, 15 in our defeat or elimination, 8 in our win, and the
median game ended on turn 180. The Barbarians' technology and their pressure
are read with `tools/civ6_barbarian_field.py` on all 90. Each blow's strength
gap is read with `tools/civ6_edge_ledger.py` on the 30 newest
([EDGE_LEDGER.md](EDGE_LEDGER.md) has its definitions), and so are the wars.

**Tournament.** 24 standard games, seeds 26121600 to 26121623, 144 seats:
`gene_screen --games 24 --start-seed 26121600 --trace`, played on the same
seeds before this change and with it. The simulator books every blow with the
edge ledger's definitions (`Game::combat_ledger`), so the two sides are one
instrument. Three probes of 12 games each on the first twelve of those seeds
give every seat a rung's AI bonuses (`--difficulty emperor`, `immortal`,
`deity`).

A blow here is one military unit striking another. The base gap is the
striker's attack strength less the target's Combat Strength, unit type against
unit type.

## The Barbarians

### What they know

`Base/Assets/Gameplay/Data/GlobalParameters.xml:68` ships
`<Replace Name="BARBARIAN_TECH_PERCENT" Value="50" />`. The live games say what
the 50 is a share of: the major civilizations. A technology is the Barbarians'
once half the majors know it. Of 392 Barbarian units first sighted on a turn
when every major's technologies were on the row, 387 needed a technology three
or more of the six majors knew ([FIDELITY.md](FIDELITY.md), "Barbarians know
what half the majors know"). The engine had read the 50 as half of the leading
major's technology *count*, in research order, which admits 83 of the 392.

On a live Deity table the majors who decide it are three of five AIs with
Deity's bonuses. They are far ahead of our seat, so the Barbarians are too:

| Online turn | the median live Deity rival knows | our live seat | a tournament seat |
|---:|---:|---:|---:|
| 50 | 18 technologies | 10 | 10 |
| 100 | 39 | 25 | 25 |
| 150 | 57 | 40 | 40 |

Our seats research at the same pace in both places. What a tournament board
lacks is the Deity AIs: under the shipped rule alone its Barbarians know what
our own seats know, an era behind the Barbarians the live seat meets. A live
camp raises Men-at-Arms, Swordsmen, Skirmishers and Crossbowmen by turn 50-74,
Musketmen and Line Infantry by 75-99, Infantry and Field Cannon by 100-149.

So the tournament's barbarian rung, which was already Deity
(`SCREEN_BARBARIAN_DIFFICULTY`), now brings a Deity table's clock with it.
`barb_field_techs` on the Deity row of `data/difficulties.json` lists, for 68
of the 77 technologies, the Online turn by which half the rivals of those 90
games knew it. At that rung a listed technology is the Barbarians' from its
turn on, beside whatever half the board's own majors know. It is a measurement
standing in for opponents the board does not have: the game ships no such
table, and no other rung carries one. `civ6_barbarian_field.py --table` prints
it again from newer games.

### How hard they press

One seat's game:

| | live Deity | tournament before | tournament now |
|---|---:|---:|---:|
| blows taken from Barbarians | 31.5 | 36.7 | 49.0 |
| of them struck from 10 or more ahead | 63% | 18% | 51% |
| our units lost to those blows | 7.2 | 3.1 | 8.6 |
| lost per blow taken | 0.23 | 0.08 | 0.18 |
| our units lost by turn 50 | 1.1 | 1.0 | 1.2 |
| by turn 100 | 4.3 | 2.3 | 4.0 |
| by turn 150 | 6.7 | 2.9 | 6.7 |
| our blows on Barbarians | 44.2 | 91.5 | 102.1 |
| Barbarian units we killed | 14.4 | 37.1 | 32.9 |

The live column's blows and losses are from the 90 games; its 63%, and the
last two rows, are from the 30 newest, where the same count reads 28.8 blows
and 5.1 units lost (0.18 a blow).

Before, the tournament's Barbarians struck as often as a Deity table's and
killed a third as much: fewer than one blow in five came from a unit ten or
more points stronger. Now each blow is as deadly as a live one and a seat's
losses follow the live curve to turn 150. Two things still differ. The
tournament's Barbarians strike more often than live ones, 49 blows against 32,
and a seat fights about twice as many of them. The likely reason, not measured
directly, is that six Prince seats claim land more slowly than five Deity AIs,
and a camp only appears on land nobody is looking at: on the probes below,
where every seat has a rung's bonuses, a seat takes 20 to 24 blows a game.
And the game is longer, 204 turns at the median against 180, so a seat ends
on 8.6 units lost.

The Elo tournament's tables play the same Barbarians (`TABLE_BARBARIANS` in
`strategy_elo.rs`, [ELO.md](ELO.md)).

What the stronger Barbarians cost on the same seeds: a seat has 6.7 cities at
turn 100 where it had 7.2, 58 Science where it had 63, and 131 at turn 150
where it had 151. The median Science victory moved from turn 214 to 215, the
median game from 202 to 204.5, cities lost from 0.22 to 0.26 a seat. Two of
144 seats were eliminated in both runs.

## The majors

One seat's game. The first tournament column is the standard game with this
change. The three probes give every seat the rung's AI bonuses, twelve games
each on the binary before this change.

| | live Deity | tournament (Prince) | every seat on Emperor's bonuses | on Immortal's | on Deity's |
|---|---:|---:|---:|---:|---:|
| technologies of the third-best major at turn 50 | 18 | 11 | 16 | 18 | 20 |
| at turn 100 | 39 | 26 | 37 | 40 | 47 |
| at turn 150 | 57 | 41 | 60 | 66 | n/a |
| the median game ends on turn | 180 | 204.5 | 164.5 | 154 | 136.5 |
| wars a seat enters with another major | 1.13 | 0.43 | 0.42 | 0.64 | 1.11 |
| the median first of them, turn | 98 | 172 | 123 | 102 | 94 |
| seats that never enter one | 30% | 69% | 65% | 53% | 36% |
| blows taken from majors | 20.0 | 2.4 | 5.4 | 14.1 | 17.0 |
| of them struck from 10 or more ahead | 79% | 55% | 46% | 42% | 43% |
| our units lost to those blows | 11.8 | 0.9 | 1.6 | 4.1 | 4.7 |
| cities lost | 1.63 | 0.26 | 0.22 | 0.21 | 0.26 |

The live technology rows are the median rival's count, which is what the
Barbarians' rule reads; the third-best of six majors is the same reading on a
board of our own seats. The Deity probe's games are over before turn 150.

What the tournament does not reproduce:

- **A field ahead of the seat.** Live, four blows in five from a major come
  from a unit ten or more points stronger and a game costs 11.8 units to them.
  In the tournament no seat is ahead of the others on average, and seats lose
  one unit a game to each other.
- **War.** The live seat is at war with a rival in 70% of games, first at turn
  98. A tournament seat is in 31%, first at turn 172. Domination ended none of
  the 10,000 games of the batch published before this change.
- **The clock.** A live Deity game is over by turn 180. The tournament's
  Science victories come at turn 215.

What does reproduce them is the bonuses, on our own strategies. With Emperor's
AI bonuses our seats research just under a live Deity AI's pace to turn 100
and pass it by 150; with Immortal's they match it at turn 100. With Deity's
they enter wars as often and as early as the live Deity AIs do, and they
finish the game 44 turns sooner than a live table does. So a Deity-grade field
can be seated without the game's AI: our strategies with a rung's bonuses.

It is not switched on in the tournament here. `--handicap all` at a rung gives
the bonuses to the measured seats too, and the ledger would then price every
gene for a seat with bonuses, which the live seat does not have. `--handicap
rivals --rival-chairs N` keeps the measured seats bare and gives the bonuses
to N chairs ([GENE_SCREEN.md](GENE_SCREEN.md), "Handicapped rivals"), at the
cost of measuring 6 − N seats a game and a win rate too low to read
("The win column cannot be read at Emperor"). Which of those the ledger should
price is the operator's call; the table above is what each buys.

## Printing it again

    # live: the Barbarians' technology, the field's clock, their pressure
    python3 tools/civ6_barbarian_field.py <run-dir>...
    python3 tools/civ6_barbarian_field.py <run-dir>... --table   # for data/difficulties.json
    # live: every blow's strength gap, by side
    python3 tools/civ6_edge_ledger.py <run-dir>... --min-mb 0
    # tournament: the same ledger is on every row (`edge`), the wars with --trace
    gene_screen --games 24 --start-seed 26121600 --trace --out rows.jsonl
    gene_screen --games 12 --start-seed 26121600 --trace --difficulty emperor --out emperor.jsonl
