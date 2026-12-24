# The battle solver (cut 2026-12-16)

Genes `battle-solver` and `solver-plays-the-host`, cut in #8164. The code is
in history at `c44b2728e8`, `src/ai/advanced/battle_solver/`. What other genes read
of it stays in `src/ai/advanced/fight_model/`: the dice, the host AI's fitted
habits, and the board `assault_forecast` plays a siege on.

It played every local fight forward for a few rounds on a compact copy of the
battle and chose the joint turn by how the fight ended.

## Why it was cut

**It won fights and not games.**

| Reading | Result |
| --- | --- |
| Mirror bench, kills per loss, solver against the live stack (300 seeds a row) | ranged heavy 2.60 / 0.39; combined arms 1.76 / 0.57; with siege 1.66 / 0.60; melee only 1.14 / 0.88 |
| 50 paired Deity games (2026-11-09) | no seat won; cities lost +0.02, taken +0.12 (z 0.9), score -9.2 (z -0.5) |
| Prince self-play, 31,705 games through 2026-12-11 | -0.35 pp ± 0.20 win rate, +4.11% ± 0.12% CPU a turn |
| Prince self-play, the last three batches of 10,000 games | -2, -4 and -5 wins per 10,000 seats |

It was armed on no live seat. `solver-plays-the-host` shipped on and did
nothing without it; on the mirror bench it made the solver worse.

## What to keep from it

- **The assumed enemy mattered most.** A greedy, always-swinging enemy read
  -100 on the bench and one that acts half the time +262. Looking further ahead
  made play worse (two rounds +216, six +104), because the enemy model was
  wrong and its errors compound. A deeper search needs a better enemy first.
- **A better exchange is not the binding limit.** Of 765 live Lv 7 military
  losses (2026-11-04), 580 died to one hit, and the healthy ones were mostly
  archers and spearmen beside Line Infantry and Machine Guns. Damage is
  exponential in the strength gap, so no order of attacks recovers a
  30-strength deficit. Being there with comparable units comes first.
- **Sieges need their own scoring.** Scoring material alone took units and
  walked past cities. Solver-run sieges took 6 of 24 live replays, the siege
  train 5 of 24.
