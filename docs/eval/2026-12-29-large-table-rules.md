# The live rules at a table of ten

2026-12-29. The filmed series of ten ("Series 5": Large Pangaea, Online speed,
15 city-states, no Barbarians, Diplomatic Victory off, five CIVVIS seats on
Prince against five RHAI v5.224 seats on Emperor) plays the ladder's rule list:
182 rules beyond the decider's own genome, chosen on six-player games. At this
table the list costs output and wins.

## Method

`gene_screen` at that table (`docs/eval/2026-12-29-ten-player-field.md`), five
CIVVIS seats, one of each strategy, whole games, every arm on the same maps.
Each seat also has its lane's own list (`deploy/lane-force-on/`), except under the
first table's own genome. Production, Science and Culture are a CIVVIS seat's
mean at turn 100; a win is any CIVVIS seat's.

## The list against the decider's own genome

92 maps, seeds 5400000 on, before #12660:

| | Own genome | Filmed list | Difference |
| --- | ---: | ---: | ---: |
| CIVVIS wins | 32% | 14% | -17 points, z -3.2 |
| Production | 240 | 207 | -14%, z -8.6 |
| Science | 100 | 89 | -11%, z -5.3 |
| Culture | 78 | 68 | -13%, z -6.9 |

## Which rules

Taking one rule off at a time on one map changes nothing for 131 of the 185 tags
on the list; most of those answer faults of the real game. 54 change the game.
A random screen of 700 games could not tell those 54 apart: no single one is
worth 5% of output. So they were tried together, on 40 new maps, seeds 5450000
on:

| List | CIVVIS wins | Production | Science | Culture |
| --- | ---: | ---: | ---: | ---: |
| Own genome | 30% | 228 | 94 | 73 |
| Filmed list | 15% | -23 (z -2.5) | -8 (z -2.0) | -5 (z -1.6) |
| Filmed list without the 54 | 32% | -1 (z -0.1) | +1 (z +0.3) | +3 (z +1.3) |
| The same, with the 14 the screen liked best | 22% | -17 (z -3.5) | -5 (z -1.9) | -4 (z -1.8) |
| Own genome with the 54 | 15% | -15 (z -1.5) | -5 (z -1.2) | -2 (z -0.5) |

The 14 that looked best one at a time cost output together, so none of them
stays.

## What changed

`tools/civ6_hotseat.py` leaves the rules of `deploy/large-table-force-off.txt`
off at a free-for-all of eight players or more. The file names 52 tags: the 54,
less `gold-unit-buys-read-the-host-quote`, which reads a price only the real game
has, and less one tag that no list names. The ladder and every smaller table keep
the whole list. The Game 4 decider, started with the new list, plays the 623 rules
of the third row and that one.

## What this does not show

- The simulated rivals are still weaker than the filmed ones after turn 80.
- The filmed line-up has won one of three finished games, so no filmed result can
  confirm this yet.
- Some of the 52 answer live faults the simulator shows only in part, such as
  sieges that never closed. A live seat may take fewer cities without them. At
  this table the list took 0.8 cities a game and lost 5.7; the decider's own
  genome took 0.25 and lost 3.8.

## 2026-12-30: a converting rival may be asked for friendship

`friendship-spares-the-converter` joins the off list. It offers no friendship to a
rival whose faith a seat must fight; a Religion or Domination seat holds to that
all game. No rival has won by Religion in Series 5, and the wars cost more there.

Series 5 Game 9 (`rhai5-ffa-20261230T124207Z`), Georgia (RHAI) and our five
seats, to turn 71:

| Seat | Asked Georgia for friendship | Georgia after |
| --- | --- | --- |
| Tourist | at the peace, turn 54 | declared friend from 55 |
| Jack | at the peace, turn 53 | declared friend from 54, ally from 70 |
| Moonshot | no | denounced it on turn 66 |
| Holy | held by the rule, turns 42 to 53 | declared war on turn 63 |
| Siege | held by the rule, turns 35 to 47 | declared war on turn 67 |

Five seats of one game are a hint, not a measurement.

In Games 7 to 9 a rival that read Friendly took 17 of 23 asks, a Neutral one 14 of
76, and one whose war with us had just ended 2 of 2. None that read Unfriendly was
ever asked: the only two seats that saw one at war with another of our seats in
Game 9 were these two.

Replayed on the boards of Games 7 to 9 without the rule, the seats ask 26 more
times. The simulator's moods let no Unfriendly rival accept, so it prices only the
side effects: 192 ten-player maps, 57 wins from 60, three maps with another
winner.
