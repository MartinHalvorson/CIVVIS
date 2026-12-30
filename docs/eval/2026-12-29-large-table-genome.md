# The rules the ten-player table plays

2026-12-29. A follow-up to `2026-12-29-large-table-rules.md`, which took 52 live
rules off at a free-for-all of eight players or more. This round asks which rules
of the decider's own genome to change at that table as well. It turns 29 more off
and 14 on. The seats make 4% more Production and 6% more Science at turn 100. Wins
did not fall, and whether they rise is not settled.

## How the rules were chosen

The gene tournament's ten-seat CPL free-for-all games: 23,970 seats, each with its
own draw of 858 rules. Every rule was compared on and off, with map, strategy and
civilization taken out, on Science at turns 100 and 125, Production at turn 150
and cities at turn 60. A rule changes sides when the combined reading is 1.5
standard errors or more against the way it plays today, and wins do not say the
opposite. Of a numbered family at most one version stays on. Switches that belong
to one strategy were left alone.

One rule at a time means little at this size. The list was tested only as a whole,
on a different table and new maps.

## Test

`gene_screen` at the Series 5 table (`2026-12-29-ten-player-field.md`): Large
Pangaea, Online speed, BBG, five CIVVIS seats on Prince with one of each strategy,
five RHAI chairs on Emperor that open wars as the filmed ones do. Both arms play
the same maps. Yields are a CIVVIS seat's mean at turn 100.

| Block | Maps | CIVVIS wins | Production | Science | Culture |
| --- | ---: | ---: | ---: | ---: | ---: |
| To turn 100 only, seeds 5720000 on | 120 | | 216 to 227 (z +3.1) | 93 to 101 (z +4.6) | 58 to 60 (z +1.7) |
| Whole games, seeds 5730000 on | 240 | 101 to 118 (z +1.9) | 218 to 228 (z +3.5) | 93 to 101 (z +5.9) | 58 to 61 (z +3.5) |
| Whole games, seeds 5750000 on | 240 | 113 to 115 (z +0.2) | 218 to 227 (z +3.2) | 95 to 100 (z +3.9) | 58 to 60 (z +2.7) |

Both blocks of whole games together: 214 to 233 wins of 480 (z +1.5). By strategy:
Jack of all trades 41 to 29, Culture 39 to 41, Domination 23 to 35, Religious 78 to
93, Science 33 to 35. Jack of all trades is the one to watch: it lost 11 wins in
the first block and one in the second, while its Science rose in both (z +1.0 and
+2.4).

`claimed-holy-site-keeps-its-queue` is a fifteenth rule on the list. It came later
and has its own evidence (`src/ai/advanced/claimed_holy_site_keeps_its_queue.rs`):
it changed 37 of 120 games and moved nothing but Faith, by +1.4%.

`friendship-asks-the-embattled` is the sixteenth. It asks a rival that is at war with
another of our seats for a friendship every few turns: in Series 5 Game 7 such a
rival took 10 of 17 asks while it read Neutral, and no other Neutral rival took one
of 22 (`src/ai/advanced/friendship_asks_the_embattled.rs`). It also asks a
rival in the turn its war with us ends. In Games 7 and 8 that rival read Unfriendly
on the first board after 40 of 44 peaces, and by its next turn it had denounced us
22 times and attacked again 4 times.

## What this does not show

- No single rule on either list is shown to help. Take one off only with a test of
  the whole list.
- Filmed RHAI seats make up to half as much Science again as the simulated ones by
  turn 100, so a filmed game is harder than these.
