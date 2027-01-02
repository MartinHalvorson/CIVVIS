# A Culture seat's Faith can wait for its Rock Bands

2027-01-02. A seat aiming at Culture already saves Faith for its Rock Bands: 1,500 at
Online speed, from Nationalism until Cold War (`culture-banks-for-the-bands`,
`culture-bank-opens-at-nationalism`). With those rules on, the rated Culture seat still
paid 42% of its Faith from turn 100 to something other than a band.
`culture-faith-waits-for-the-bands` holds all of it from turn 100. It is off by default and
no list names it. This note records what it is worth and what must stay outside it.

## What the rule does

With it on, for a seat that plays the planning rules and aims at Culture, from turn 100 at
Online speed (200 at Standard), before and after the band civic:

- the band bank is a sum no treasury reaches, so every pass that leaves the bank untouched
  buys nothing: Great People, worship buildings, the secondary religious campaign,
  Naturalists and Monumentality civilians;
- the Missionary holds of `culture-bank-holds-the-counterweight` start at that turn instead
  of at Nationalism, and keep their release at a rival faith's match point;
- the Rock Band pass does not ask for the bank, so the bands are bought as before.

Unchanged: the release while a city is under fire, the army's Faith, and the base
governor's Builders. Off, for a frozen rival chair, for a seat on another victory or for a
seat that has given its lane up, nothing changes. The code is
`AdvancedAi::culture_faith_waits_now` in `src/ai/advanced/culture_band_bank.rs`.

## Where the Faith went

Rated Culture seat, four and six players, Prince, Online speed, 300 games, Faith paid a
game from turn 100:

| Bought | Without the rule | With it |
|---|---:|---:|
| Rock Bands | 4,437 (58%) | 5,439 (77%) |
| Great People | 852 | 0 |
| Worship and other buildings | 615 | 49 |
| Missionaries, Apostles, Inquisitors, Gurus | 680 | 507 |
| The army | 765 | 858 |
| Builders | 163 | 211 |
| Naturalists | 66 | 1 |
| All | 7,591 | 7,064 |

In 50 real Culture games since 2026-12-26 the seat knew Nationalism at turn 117, Ideology
at 133 and Cold War at 137 (medians). Its Faith bought 6.6 other things a game from turn
100 to Nationalism (Missionaries 2.3, Builders 1.4), 3.3 from Nationalism to Ideology, 1.2
from there to Cold War and 2.4 after it. Over the 52 games of that period bands took a
median 73% of the Faith the seat paid from turn 100.

## What was measured

The same 300 maps and the same deal as the control, at a table where nobody answers the
Culture leader. The first three rows are a trial switch in the engine that gave the seat no
Faith price for the things held. The last three are the rule as written here, played from
the experiment branch (#13671), whose copy differs only in the two other start turns.

| Arm | Wins of 300 | Concerts a game | Visitors at turn 160 | Lost to a rival's Religion |
|---|---:|---:|---:|---:|
| Control | 105 | 16.3 | | 25 |
| Trial: nothing but bands from turn 100 | 110 | 19.7 | 1.10 | 45 |
| Trial: the same only after Cold War | 105 | 17.6 | 1.04 | 30 |
| Trial: units and worship buildings held, Great People free | 103 | 17.4 | 1.04 | 44 |
| **The rule, from turn 100** | **112** | **19.6** | **1.09** | **27** |
| The rule from turn 80 | 108 | 19.9 | 1.15 | 30 |
| The rule from turn 120 | 104 | 18.3 | 1.06 | 28 |

- Visitors are the arm's over the control's on the games both were still playing at that
  turn. For the rule from turn 100: 73.9 for 65.6 at turn 150 and 109.9 for 100.4 at turn
  160, sign test 0.0001 at both.
- The wins are not significant: 32 maps gained and 25 lost, sign test 0.43. Among six
  players 47 for 40, among four 65 for 65.
- The seat holds 3.4 bands at turn 140 for 2.7, and banks 1,638 Faith at turn 130 for 1,038.
- Only the whole hold pays. After Cold War alone it is too late, because the gain is the
  bands bought on the unlock turn. With Great People left free the Faith goes to them (24%
  of the Faith paid from turn 100, for 11%).
- Turn 80 holds more and gives 2% more visitors than turn 100, but part of what it holds
  goes to the base governor's Builders (552 Faith by turn 100, for 440) and it won four
  games fewer. Turn 100 was the start written beforehand and stays.

## Keep the religious defence out of it

The engine-side trial held everything, and a rival's Religious victory took 45 games of
300 where the control lost 25. Ten of the 28 games that trial lost against the control
ended that way, at turns 114 to 145. With the Religious victory switched off the trial won
42 games for 38 of 100; with it on, 68 for 67 of 200. The Missionaries, Apostles and
Inquisitors are what stops a rival faith.

The rule as written keeps them: 507 Faith a game from turn 100, and 27 Religious losses.
That is why bands take 77% and not all of the Faith. A later change that closes this
"leak" would repeat the trial's result.

## What it costs

| At turn 160 | Without the rule | With it |
|---|---:|---:|
| Faith a turn from the cities | 159 | 146 |
| Great Works | 46 | 43 |
| Tourism a turn, arm over control | | 0.98 |

The seat buys no worship buildings and patronizes no Great Person with Faith after turn 100.

## What this does not claim

- The wins are inside what 300 maps cannot tell from none. What is measured is a tenth
  more visitors at turns 150 and 160.
- The table had nobody answering the Culture leader, and the games were at Prince.
- No real game has played the rule.

## Next

The rule plays the live Culture list at Prince and King on maps no earlier round used,
five rivals racing Science, each against a control on the same commit. It joins
`deploy/lane-force-on/culture.txt` only if more maps are gained than lost with a sign test
under 0.05 and neither level is worse than its control.
