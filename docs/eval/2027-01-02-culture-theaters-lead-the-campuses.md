# A Culture seat's Theater Squares need not wait for its Campuses

2027-01-02. Version two of the Theater claim (`culture-seat-theater-first-2`) lets a
city claim a Theater Square only while the empire has fewer of them than Campuses, until
two Campuses stand in four cities. It was written in December because Culture seats fell
five to ten technologies behind. `culture-theaters-lead-the-campuses` takes that balance
away for a seat that plays the planning rules. It is off by default, and since 2027-01-02
the live Culture list (`deploy/lane-force-on/culture.txt`) names it. This note records why.

## What the rule does

With it on, for a seat aiming at Culture:

- a city's first Theater Square is claimed whatever the count of Campuses;
- the two-Campus claim of version two stands aside, so Campuses come by the ordinary
  claims and the governor.

Off, or for a frozen rival chair, or for a seat on another victory, nothing changes. The
code is `AdvancedAi::theaters_go_ahead` in `src/ai/advanced/culture_theater_first.rs`.

## What was measured

Every number in this section was played with a trial switch that did the same thing, on
the same maps and the same deal as its control. The built rule's own games follow below.

| Bench | Maps | Control wins | Without the balance | Gained / lost, map by map |
|---|---:|---:|---:|---|
| Rated Culture seat, four and six players, Prince, nobody answers the Culture leader | 300 | 105 | 114 | sign test 0.36 |
| The same with Monuments first in both arms | 300 | 102 | 119 | |
| Those two together | 600 | 207 | 233 | 86 / 60, sign test 0.038 |
| Live Culture list, five rivals racing Science, Prince | 300 | 151 | 172 | 57 / 36, sign test 0.038 |
| The same, King | 300 | 118 | 136 | 44 / 26, sign test 0.041 |
| Prince and King together | 600 | 269 | 308 | 101 / 62, sign test 0.003 |
| The same, Emperor | 300 | 5 | 18 | 16 / 3 |
| The same, Immortal | 300 | 3 | 8 | |

- On the maps both arms won by Culture, the win came 6 turns sooner at Prince (91 maps)
  and 4 at King (75 maps).
- At the rated table the seat's visitors were 1.22 times the control's at turn 150
  (79.8 for 65.3).
- The Emperor control is probably a low draw: three different switches all beat it
  (12, 16 and 18 wins for 5). Prince and King are the levels to read.
- The mark written before the Prince and King games asked for 8 points at either level.
  They brought 7.0 and 6.0, so by that mark alone the switch failed by one to two points.
  It is built because it was positive on every bench, and a new test decides the rest.

## What it costs

The price is the one version two was written to avoid.

| Turn | 60 | 80 | 100 | 120 | 140 |
|---|---:|---:|---:|---:|---:|
| Campuses, control | 0.9 | 2.2 | 2.6 | 2.9 | 3.4 |
| Campuses, without the balance | 0.1 | 0.3 | 0.7 | 1.1 | 2.2 |

The Campus counts are from the rated table. There the seat knows three to four
technologies fewer in the middle of the game, learns Flight and Radio about ten turns
later (37% of seats know Radio at turn 140 where 76% of the control's do), and holds 1.6
Theater Squares more at turn 80. The lead in visitors is early and has faded by about
turn 190: where both arms lost at Emperor and Immortal, the seat ended no nearer its race
(1.02 and 1.05 times the control's share).

## What these tables do not show

- The rivals in the level games are modelled on Civilization's own AI. Against it a real
  Culture seat already wins: 44 real six-player games of 44 at Prince since 2026-12-15.
- Against RHAI with its bonuses the real seat won 2 games of 16 by Culture at any level,
  and a simulated Deity seat stands at about a third to a half of the race when a rival
  lands. A lever worth 1.2 times the visitors does not reach that. This rule is not an
  answer to RHAI.

## The test of the built rule

The built rule played 300 new maps at Prince and 300 at King (seeds from 1150002000, which
no earlier round used): the live Culture list with the rule against the same list without
it, on one commit. The mark, written before those games: over both levels more maps gained
than lost with a sign test under 0.05, and neither level worse than its control.

| Level | Control wins | With the rule | Gained / lost | Culture win, median turn |
|---|---:|---:|---|---|
| Prince | 125 | 163 | 62 / 24, sign test 0.00005 | 173 for 178 |
| King | 98 | 111 | 50 / 37, sign test 0.20 | 177 for 180 |
| Both | 223 | 274 | 112 / 61, sign test 0.0001 | |

**The mark passes**, and the rule is named in `deploy/lane-force-on/culture.txt`. With the
trial switch's games on other maps (+7.0 and +6.0 points) it is worth about 8 points of
300 at this bench's Prince and King. Where both arms lost, the seat ended no nearer its
race (1.02 and 0.97 times the control's share): the rule wins the close games and does not
bring the far ones nearer.

A middle version, in which only the first three or five Theater Squares go ahead of the
Campuses, was played as a trial at the rated table: 108 and 115 wins of 300 where no
balance at all gives 114, with fewer visitors at turn 150 (72 and 76 for 81). The rule
keeps its plain form.

## The check against RHAI

The tests above model Civilization's own AI. The live list is also played against RHAI,
where a Culture seat that falls behind in science could lose cities it now holds. So the
rule played the whole-game RHAI profile at Deity before the list named it
(`rhai-5-live-whole`, the seat's goal Culture, every victory open, 300 maps from seed
1150003000, on the commit that merged the rule). The mark, written before those games:
neither wins by any victory nor survival to the end more than 5 points below the control.

| | Wins of 300 | Alive at the end | Visitors at the end |
|---|---:|---:|---:|
| Live Culture list | 124 | 67% | 13 |
| With the rule | 122 | 65% | 15 |

Map by map 41 gained and 43 lost (sign test 0.91). **The mark passes: no harm.** It also
shows what the rule does not do. Against RHAI at Deity every one of the seat's wins, in
both arms, is a Diplomatic one at about turn 152 and none is a Culture win: it ends with 13
to 15 visitors and 4.5 cities. The rule is a gain where the seat is in the Culture race,
which these rivals do not let it be.

## At a table of ten the rule stands aside

Series 5 plays ten players under league rules, five CIVVIS seats on Prince against five
RHAI seats on Emperor. A Culture seat plays for Science there until Online turn 60 and for
Culture from then on (`docs/eval/2027-01-01-culture-at-a-table-of-ten.md`). The live
Culture list was played at that table with the rule and without it, on one build and the
same maps. The decision was fixed before a game of it: fewer CIVVIS wins with the rule over
the three blocks, and it is off at such a table.

| Maps | The seat's wins, without / with | CIVVIS wins, without / with |
|---|---:|---:|
| 120 from seed 7590000 | 11 / 8 | 63 / 56 |
| 120 from seed 7800720 | 13 / 12 | 67 / 61 |
| 120 from seed 7800840 | 10 / 9 | 56 / 59 |
| **All 360** | **34 / 29** | **186 / 176** |

Map by map 24 were gained and 34 lost (sign test 0.24), so **harm is not proven**; there is
only no sign of a gain, and the decision fixed beforehand turns it off. With the rule the
seat has more Culture (+8) and Tourism (+9) at turn 100 and less Science (-7 of 93) and
Production (-10 of 339). By turn 125 the Tourism is level and it still lacks 10 Science and
20 Production. RHAI won 111 of the maps by Science for 108 and 73 by Culture for 66.

`AdvancedAi::theaters_go_ahead` therefore keeps version two's gate where
`AdvancedAi::culture_waits_here` holds: a table of eight or more under league rules, without
Barbarians, whose rivals hold a bonus. Every other table keeps the rule.

## What is still open

- **Sieges: answered on 2027-01-02.** The board of the Prince and King tests
  (`firaxis-faithful` chairs at war pace 100) understates early sieges at Deity: in real
  Deity games against Civilization's own AI a city was stormed by turn 100 in 10 of the 17
  games at war by turn 85, on the board in 29 of 118. The siege strength has since been
  fitted (`--rival-sieges`, #13758, for Civilization's own AI at Deity only). On that board,
  300 Deity maps an arm, the live Culture list with the rule against the list without it:
  alive at the end 92% for 92%, 6.4 cities for 6.5 at turn 150, 144 tourists for 129 at the
  end, 5 Culture wins for 0. No cost in defence shows. At Prince and King the old board
  stands: in the real games read for that fit no city was stormed by turn 100 (15 Prince
  games, 1 King game).
- **Real games.** No real game has played the rule. The levels above are simulated, and the
  simulated Prince table is a harder one than the real Prince table, where the seat wins
  55 of 62 games by Culture without the rule.
