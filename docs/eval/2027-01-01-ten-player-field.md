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
- **Another lobby.** No screen set the series' world age, start, resources, Culture
  Victory and disasters. `gene_screen --lobby` does (`docs/SERIES.md`).

## What the field does now

The marks of a table of ten (`RHAI_AMONG_TEN`) are what a simulated citizen has to
make for the field to make the filmed total, and from turn 60 on the five rivals
are drawn to the filmed distance from each other in Science, Culture and Tourism
(`SCIENCE_APART`, `CULTURE_APART`, `TOURISM_APART`). Whoever leads still leads, and
the field makes the same.

240 games each on seeds 7400000 to 7400239, with the same five strategies. The
mean of a rival, and in brackets the best rival over that mean:

| | Turn | Filmed | Before | Now |
| --- | ---: | ---: | ---: | ---: |
| Science | 60 | 72 (1.47) | 58 (1.49) | 75 (1.50) |
| | 100 | 156 (1.43) | 135 (1.82) | 162 (1.40) |
| | 125 | 292 (1.64) | 265 (2.15) | 302 (1.63) |
| Culture | 60 | 47 (1.63) | 36 (1.53) | 47 (1.64) |
| | 100 | 124 (1.96) | 123 (1.95) | 125 (1.95) |
| | 125 | 255 (2.45) | 272 (2.27) | 256 (2.45) |
| Tourism | 60 | 17 (1.66) | 14 (2.46) | 17 (2.01) |
| | 100 | 68 (1.90) | 66 (2.86) | 70 (2.11) |
| | 125 | 218 (2.79) | 219 (3.22) | 246 (2.90) |
| Citizens | 60 | 51 | 38 | 42 |
| | 100 | 102 | 77 | 94 |
| | 125 | 134 | 108 | 130 |
| Cities | 100 | 15 | 12 | 13 |

"Before" is the old field on the old lobby, "now" the new field on the series' own.
CIVVIS won 78 of the 240 games before (32%) and 58 now (24%). On film it won six of
the fourteen.

## Our own seats

44 filmed seats against the simulated ones of the same strategies' tables. On the
old lobby a middle seat made 28 Science on turn 60, on film 40; on the series' own
it makes 31. From turn 80 on they match to turn 150, except at the top: the best
tenth of filmed seats made 287 Science on turn 100, and here 234.

## What is still off

- The rivals have two cities fewer than on film at turn 100, with as many citizens
  from turn 125 on.
- The land is a little poorer: 12 Hills within three tiles of a start against 16,
  3.5 bonus resources against 5.8 (on a New world before Abundant resources and
  Balanced starts were set), and 11% less land.
- Turn 150 rests on three films.
