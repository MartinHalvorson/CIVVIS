# Simulating the BBG Default victory preset

The simulator's `cpl_practice` ruleset uses the [victory settings measured
in Firaxis](CPL_VICTORIES.md). The [overlay](../mods/cpl-practice/parameters.json)
applies after the ordinary BBG balance changes. Games using the other
rulesets keep their own victory settings.

| Mechanic | Gathering Storm | CPL practice |
| --- | ---: | ---: |
| Tourism to attract a visitor in an eight-player game | 1,600 | 1,200 |
| Base tourism per world wonder | 2 | 5 |
| Turns before moving a newly created painting or sculpture | 10 | 2 |
| Earliest World Leader resolution | Modern | Medieval |
| Future Civic base cost | 3,500 | 5,250 |
| Science turns paid as culture by the Moon Landing | 10 | 5 |
| Computers tourism bonus | 25% | 50% |
| Cultural Hegemony tourism bonus | 0% | 25% |
| Writing tourism bonus from Opera and Ballet | 0% | 100% |
| Art tourism bonus from Steam Power | 0% | 50% |

Environmentalism still adds 25%. Printing still adds 100% to writing.
The simulator adds percentage bonuses to the printed value. Printing
and Opera and Ballet together give each writing six tourism before
city and empire modifiers. Great Works use [the resolved rates](CPL_VICTORIES.md#what-a-receipt-covers)
for city income, theming, tourism and trade valuation. A second work of
art by the same artist receives four culture and four tourism. The
simulator treats artifacts as pieces by era and origin. It has no
separate repeated-creator rule for artifacts.

## Religious victory in a four-player team

Each living opponent must have a strict majority of cities following
one religion founded by the winning team. Two opponents can follow
different religions. Two teammates can remain secular. A rival with
one city in each of two friendly religions still has no majority.

Four controlled scenarios in private Firaxis games tested the victory
event. The host used the Premier mods and the [shared RHAI rules](CPL_RHAI.md)
on the same Tilted Axis opening. Seats 0 and 3 founded separate religions
on turn 5. Seats 5 and 6 remained secular. On turn 8, seats 1 and 2 followed
the first religion and seat 4 followed the second.

| Seat 7 when the other three opponents converted | Later change | Team 0 won on turn |
| --- | --- | ---: |
| One city following the second religion | None | 8 |
| One secular city | Converted on turn 12 | 12 |
| Two cities, one following each religion | Both followed the second on turn 12 | 12 |
| Two cities, one secular and one following the second religion | Both followed the second on turn 12 | 12 |

For the two-city cases, establish the split on turn 6, before converting
the other opponents. Assigning both cities to one religion even briefly
can trigger victory during the setup. Read back the majority in each
city and civilization before the last conversion and record the host's
`VICTORY_RELIGIOUS` event. These scenarios force conversions and are
excluded from match results. They test when a team wins. Spread rates,
AI choices and the time it takes to win in ordinary play remain separate
questions.

## Verification

```sh
python3 -m unittest tools/test_cpl_victories.py tools/test_civ6_cpl_victory.py
cargo test --lib game::tourism::premier
cargo test --lib game::team_tests::premier_faith_victory
```

Set `CIVVIS_CPL_VICTORY_DATABASE` to a completed private game's
`DebugGameplay.sqlite` to compare the preset against the resolved host.
The Rust tests exercise the actual city, Great Work, policy tree, wonder
and project payment paths. The comparison covers these mechanics.
Congress scheduling, AI voting, historical saves and complete game
outcomes still require independent checks. A shared draft or map name
does not make the two games play identically.
