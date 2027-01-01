# The simulated RHAI at a table of ten, read again

2027-01-01. Fourteen filmed ten-player games of Series 4 and 5 (Large Pangaea,
Online, 15 city-states, no Barbarians, Diplomatic Victory off; five CIVVIS seats
on Prince, five RHAI v5 on Emperor), of which ten give a whole field of rivals at
a given turn. It follows [the reading of 2026-12-29](2026-12-29-ten-player-field.md),
which had six.

## What was wrong

- **The field made too little.** Its yields a citizen were right, but its cities
  held a quarter fewer citizens than the filmed ones.
- **One rival ran away.** The leader in Science made 2.3 times the field's mean on
  turn 150, on film 1.5. In Tourism the best made 2.5 times the mean from turn 60
  on, on film 1.6 times until turn 90 and 2.8 only on turn 125.
- **Another lobby and another ground.** No screen set the series' world age, start,
  resources, Culture Victory and disasters, and none played the land its map script
  lays. `gene_screen --lobby ...,ground=league` does both (`docs/SERIES.md`).

## What the field does now

The marks of a table of ten (`RHAI_AMONG_TEN`) are what a simulated citizen has to
make for the field to make the filmed total, and from turn 60 on the five rivals
are drawn to the filmed distance from each other in Science, Culture and Tourism
(`SCIENCE_APART`, `CULTURE_APART`, `TOURISM_APART`). Whoever leads still leads, and
the field makes the same.

The mean of a rival, and in brackets the best rival over that mean. "Before" is the
old field on the old lobby and the stock ground (240 games, seeds 7400000 to
7400239), "now" this field on the series' own lobby and ground (192 games, seeds
7460000 to 7460191):

| | Turn | Filmed | Before | Now |
| --- | ---: | ---: | ---: | ---: |
| Science | 60 | 72 (1.47) | 58 (1.49) | 72 (1.48) |
| | 100 | 156 (1.43) | 135 (1.82) | 154 (1.40) |
| | 125 | 292 (1.64) | 265 (2.15) | 285 (1.60) |
| Culture | 60 | 47 (1.63) | 36 (1.53) | 48 (1.63) |
| | 100 | 124 (1.96) | 123 (1.95) | 125 (1.97) |
| | 125 | 255 (2.45) | 272 (2.27) | 259 (2.44) |
| Tourism | 60 | 17 (1.66) | 14 (2.46) | 18 (1.81) |
| | 100 | 68 (1.90) | 66 (2.86) | 67 (2.11) |
| | 125 | 218 (2.79) | 219 (3.22) | 211 (2.91) |
| Citizens | 60 | 51 | 38 | 42 |
| | 100 | 102 | 77 | 97 |
| | 125 | 134 | 108 | 135 |
| Cities | 100 | 15 | 12 | 13 |

## What it does to our win rate

The filmed line-up on the same 360 seeds (7400000 to 7400359), with this field just
before its last trim of up to 8%: CIVVIS won 97 games (27%) on the stock ground and
126 (35%) on the filmed one. On film it won six of thirteen. RHAI won 131 by Science
(median turn 152) and 103 by Culture (134); CIVVIS 75 by Religion (130) and 51 by
Science (154).

## Our own seats

44 filmed seats against the simulated ones that do not play for Religion. On the
stock ground a middle seat made 28 Science on turn 60, on film 40; on the filmed
ground 34, and from turn 80 to turn 100 both make the same (77 and 77, then 145 and
131).

## What is still off

- The rivals have one or two cities fewer than on film to turn 125, and fewer
  citizens until turn 100.
- Our own seats make about 15% less Science than on film on turn 60.
- Turn 150 rests on three films.
