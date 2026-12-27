# `--rival-war-pace`: a harness that goes to war like the live game

`gene_screen --rival-war-pace PCT` makes the rival chairs open wars on the
measured seats with the declaration hazard the live Firaxis AI shows against
ours. PCT scales the hazard's odds; 100 is the fitted model unchanged. The flag
needs `--rivals`. Without it nothing is wrapped and every game plays exactly as
before.

## Why

At Standard speed the calibrated harness (`--rivals firaxis-faithful
--handicap rivals --rival-chairs 5 --rival-rung -2 --rival-pace --difficulty
immortal --speed standard`) is close to a peaceful world:

| measure | harness, Standard, t220-250 (11-04 paired reads, 6 arms × 16) | live Gran Colombia, Standard Immortal (26 games, 11-04 10:44Z-18:30Z) |
|---|---|---|
| cities taken per game | 0.00-0.06 | 0.15 by t100, 0.69 by t250 |
| a war in the game | 3 of 16 trajectories, the first at t175 | 19% by t60, 59% by t100, 70% by t150, 96% by t250 |
| war starts per game | — | 0.67 by t100, 2.56 by t250 |
| cities lost per game | ~0.5 at the end | 0.46 by t100, 1.54 by t250 |

A Standard paired read therefore prices walls, deterrence, garrisons,
generals and siege genes in a game where nobody attacks: defence looks like
pure cost and the war genes barely act. Online reads (0.3-0.9 cities taken)
were closer to live.

## Model

The rival chair rolls once a turn for each measured seat it has met and is at
peace with, before its own AI moves. The roll uses -5f's 10-turn declaration
logistic, fitted on 68 live games and 119 wars (AUC 0.83, PR #4344):

```text
logit = −4.96
      + 1.53 · [one of its cities within 7 tiles of one of ours]  (8-10 tiles: +0.24)
      + 1.15 · min(n, 4) / 4    n = its land soldiers within 4 tiles of our cities
      + 0.24 · [a denouncement running either way]
      − 1.41 · [friends]
      + 0.13 · ln(its military power / ours)
      + 0.79 · [Standard turn 320 or later, on this speed's clock]
      + ln(PCT / 100)
p(turn) = 1 − (1 − sigmoid(logit))^(1/10)
```

Proximity and soldiers carry the model; the plain power ratio barely predicted
a declaration live. The hazard counts RAW turns, because live wars on our seat
landed on the same raw turn at Online and Standard (t42.5 against t43).

The draw is a hash of (seed, turn, rival, measured seat), never the game's own
RNG. Paired arms on one seed therefore see the same draws wherever their
states agree. A declaration is a plain `Action::DeclareWar`, which the engine
may refuse (for example while a peace treaty runs). After that the rival
chair's own AI prosecutes the war.

## The RHAI chairs roll their own fit (2026-12-26)

With `--rival-mod rhai-5-live` the chairs do not roll the model above. It was
fitted on Firaxis' own AI at Immortal, and RHAI v5 at Deity keeps another
distance: a city within 7 tiles is nothing special to it.

| Nearest city of the rival's that our seat has seen, in tiles from one of ours | Live rival-turns at peace | Wars opened | Wars per 100 turns |
|---|---:|---:|---:|
| 5 and under | 2,044 | 57 | 2.79 |
| 6 to 7 | 997 | 17 | 1.71 |
| 8 to 10 | 668 | 17 | 2.54 |
| 11 to 15 | 734 | 11 | 1.50 |
| over 15 | 2,701 | 11 | 0.41 |
| none seen | 3,972 | 32 | 0.81 |

47 six-player Deity games against RHAI v5 from 12-20 on, 145 wars on our seat.
The old model gave odds x3.6 across the line between 7 and 8 tiles; the live
games give x1.0. The higher count at 5 tiles and under belongs to the rival's
soldiers, which stand near our cities there: with them in the fit, 5 and under
is +1.21, 6 to 10 is +1.13 and 11 to 15 is +0.94.

The chairs roll this instead, once a turn (`rhai_logit` in
`src/rival_war_pace.rs`):

```text
logit = −4.93
      + 1.13 · [a city of its that we have seen within 15 tiles of one of ours]
      + 0.37 · [we have seen no city of its]
      + 2.06 · min(n, 4) / 4    n = its land soldiers in our sight within 4 tiles of our cities
      + 0.46 · [another major is at war with us]
      − 0.80 · [raw turn 76 to 150]
      + ln(PCT / 560)
p(turn) = sigmoid(logit)
```

Each term counts what the live log can count, so the chairs read the same
things: a rival's city from the turn our seat has revealed its tile, a soldier
while our seat sees it. The army ratio added +0.06 (error 0.11) and is left out.

**The fit reads the turns on which a rival could declare, and the chair rolls on
those.** A declared friend or ally opened no war in 1,980 live turns, and a rival
inside the ten-turn peace treaty of its last war on us none in 533. The engine
refuses both wars. A chair that rolled through its treaties lost 28 of 140 wars
it drew to them (48 maps to turn 100).

**The chairs' soldiers count three to one.** A chair keeps 0.79, 1.46 and 0.98
soldiers in our sight near our cities a turn in turns 1-30, 31-60 and 61-100 (48
maps); a live rival keeps 0.29, 0.42 and 0.43. Its Scouts never go home, and its
army stands closer. Rolled on its own count, 26% of seats were at war by turn 30
against 13% live. So `n` above is the chair's count divided by three
(`RHAI_SOLDIERS_SEEN`). Bring the chairs' armies home and this number goes to one.

**`--rival-war-pace 560` plays the fit as it stands.** It is the number every
profile and saved command line already carried, so none of them changes.

| 96 maps to turn 150 (942000000+) | Live, 47 games | Before (600 maps, `main` 4cf082a993) | **Now** |
|---|---:|---:|---:|
| Wars per 100 chair-turns at peace, turns 1-30 | 1.68 | 1.39 | **1.71** |
| turns 31-60 | 2.47 | 2.11 | **2.27** |
| turns 61-90 | 1.39 | 1.57 | **1.26** |
| turns 91-120 | 0.95 | 1.15 | **0.76** |
| turns 121-150 | 0.87 | 1.17 | **0.80** |
| Wars opened on our seat by turn 100, a game | 1.76 | 2.21 | **1.95** |
| A war on our seat by turn 30 / 45 / 60 / 100 | 13 / 37 / 59 / 87% | 16 / 45 / 67 / 90% | **21 / 46 / 72 / 88%** |
| Rivals met by turn 30 / 45 | 1.00 / 1.61 | 1.25 / 1.85 | 1.28 / 1.72 |

The rate a chair-turn is the live one in every band. More seats are still at war
early than live because the simulated seat meets its rivals sooner: 14 chair-turns
met and at peace a game by turn 30, against 10 live. That is a gap in contacts,
not in the odds.

`python3 tools/rhai_war_fit.py` reads the pulled ledger again, prints every live
number above and puts its fit beside the constants, with the error of each. Run
it after more live games against RHAI are in; it says when a term has moved by
more than two errors.

## A duel has its own clock (2026-12-27)

The live fit above is of six-player games. In a duel its chair rolled a fifth of
it (`--rival-war-pace 120`), so most wars came from the chair's own AI, which
opens them by turn 110 and few after. 64 live duels against RHAI v5 (Pangaea,
Duel size, Online, Prince to Deity, 12-16 to 12-22) have no such quiet time.
With two civilizations an RHAI chair now rolls `rhai_duel_logit`, fitted on those
duels (112 wars in 4,487 turns met and free to declare), and its AI's own
declarations on the measured seat are held. `--rival-war-pace 120` plays that fit
as it stands.

| Log-odds a turn | Duels | Six players |
|---|---:|---:|
| a city of the rival's seen, none of its soldiers near | -3.99 | -3.80 |
| no city seen | -5.63 | -4.56 |
| four or more soldiers near our cities | +1.23 (0.41) | +2.06 (0.29) |
| turns 76 to 150 | +0.18 (0.23), left out | -0.80 (0.18) |

Wars the rival opens on our seat per 1,000 turns of peace, and the share of
turns 110 to 200 at war:

| | T40-79 | T80-109 | T110-139 | T140+ | At war |
|---|---:|---:|---:|---:|---:|
| Live v5, 64 duels | 14.0 (2.6) | 25.4 (5.2) | 30.3 (7.0) | 25.9 (5.0) | 52-73% |
| Before, 24 King maps | 11.2 | 24.1 | 0 | 12.0 | 57% |
| Before, 24 Emperor maps | 13.1 | 29.3 | 16.6 | 21.5 | 43% |
| **Now, 100 King and 100 Emperor maps** | 14.6 | 17.2 | 27.1 | 22.9 | 55% |

The capital then falls when it does live. Per 1,000 turns at war at Emperor, in
turns 80-109, 110-139, 140-169 and 170 on: live 4.8, 8.5, 17.3 and 20.8 (28 duels,
both RHAI versions), now 2.3, 5.2, 18.7 and 22.3, before 0.8, 5.5, 30.6 and 14.7.
Our seat wins 61 of the 100 King maps (67 before) and 19 at Emperor (16 before).

## Peace at the live rate: `--rival-peace-rate PERMILLE` (2026-12-24)

Without it a rival chair answers a peace offer with its own AI. Since #9344 that
AI takes nearly any offer worth 15 to 60 Gold. Live RHAI does not. In 36
six-player Deity games against RHAI v5.222 (12-20 to 12-24) 41 of 96 wars ended in
peace, none before the tenth turn: RHAI sets `DIPLOMACY_WAR_MIN_TURNS` to 15, ten
turns at Online. From then on 2.9% of war turns ended the war, and 9.3% in the 5
games since our asks wait for the engine (#8450).

With the option a chair takes a measured seat's offer that often a turn, whatever
the terms, once the war is that old, and makes no offer of its own. The draw is a
hash, as for a declaration. **65 is the setting for `rhai-5-live`.** Same 48 maps
(seeds 957000000+, war rate 525, `--rival-live-yields`):

| | Wars still on after 12 / 15 / 20 / 30 turns | Peace a war turn from turn 10 | Peaces before turn 10 | Alive t80 | Alive t100 | Cities lost by t100 |
|---|---|---:|---:|---:|---:|---:|
| Live, all 36 games | 95 / 83 / 72 / 56% | 2.9% | 0 of 41 | 79-83% | 64-67% | 2.03 |
| Live, the 5 since #8450 | 73 / 73 / 41 / 14% | 9.3% | 0 of 10 | | | |
| The chair's own answer | 36 / 28 / 17 / 10% | 10.5% | 52 of 134 | 94% | 81% | 1.83 |
| **Rate 65** | 82 / 68 / 51 / 29% | 5.6% | 0 of 84 | 85% | 71% | 1.90 |

65 lies between the two live rates on purpose: the higher one rests on ten peaces.
Refit it once 20 more live games against RHAI are in. Live RHAI was offered Gold in
only 3 of 372 asks, so whether Gold makes it agree more often is not known, and the
option does not reward it.

## Rows

With the flag, or with `--trace`, each measured seat's row carries:

- `war_starts`: the turns the seat entered a war with another major, whoever
  declared it. This matches the live ladder's war census.
- `war_peaces`: `[start, end]` of each of those wars that ended in peace.
- `rival_war_turns`: the turns a rival chair declared on it through the knob.
- `cities_lost_100` and `cities_taken_100`: the live ladder's raw turn-100
  marks.

## Calibration

See the PR for the PCT that matches the live curve above.
