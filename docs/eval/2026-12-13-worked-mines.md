# Starting the Apprenticeship Mines earlier

## What was asked

Should a Builder put a Mine under a citizen earlier to help earn the
Apprenticeship Eureka? Only six of 40 recorded Deity Science games had
three Mines standing before Apprenticeship. The Science planner already
rewards completing the set when the technology is close and enough
charges are available. The trial gave the same reward earlier on worked
tiles, deducting any reward the planner already paid.

## How it was measured

The control was `056426bf60`. The [trial checkpoint](https://civvis.ai/github/pull/7461)
was `ae18720bd9` on that base. It changed only the existing worked
Production rule for active Science and Culture assignments with Diplomatic
and Religious victories disabled. The Mine had to be on an unimproved
worked tile already eligible for that rule. The extra value expired when
the three Mines, boost or technology were in hand.

* The ledger at `b0d645ac77` supplied 40 stock Science and 15 stock
  Culture games at Deity from December 6–11. All six victory switches
  came from the seat. For the count above, compare the first observed
  turn with three owned Mines to the first turn with Apprenticeship
  known, using the first frame of each turn. This counts standing
  improvements. Other sources can grant a boost.
* Replay the recorded frames through turn 90 with both versions of
  `civvis_orders --serve --fresh-board`, each given the same event prefix
  and the repository live settings. The proposed Builder orders differed
  in 23 Science and 13 Culture games. Most changes involved movement.
  These proposals cannot establish what a changed order would earn on
  the following turn.
* Build `science_race` with `--locked --profile ci --features developer-tools`
  on each revision. Use seat zero, six players on 74×46 Continents,
  nine city-states, Online speed, 250 turns and first victory. Set
  `--field calibrated --stop-at-first-victory --strict-arm` and
  `--victories science,culture,domination,score`. Use each combination
  of Science and Culture with Immortal and Deity, seeds 613704001 through
  613704032. Run both profiles from
  [race_ladder.settings](../../tools/race_ladder.py) on both builds.
  The live profile uses the checked-in list plus lane additions. The
  recommended profile uses deployment for Science and the smaller
  Culture list on top of deployment for Culture.
* Verify the settings, civilization order, resolved treatments and
  first-victory record in each pair. The table reports the change in
  win percentage points with a 95% percentile interval from 10,000
  resamples of whole map seeds. Each draw keeps both levels, assignments
  and profiles together.

## What it measured

Each row contains 64 pairs. All 512 simulations completed.

| Assignment | Profile | Treatment hash | Control wins | Trial wins | Change in points (95% interval) |
| --- | --- | --- | ---: | ---: | ---: |
| Science | Live | `a92749bcafccba7f` | 15 | 15 | 0.0 (−6.3 to +7.8) |
| Science | Recommended | `f26148450302ab11` | 23 | 22 | −1.6 (−7.8 to +4.7) |
| Culture | Live | `5031a390831844bd` | 8 | 6 | −3.1 (−10.9 to +4.7) |
| Culture | Recommended | `729d67105693ea6e` | 15 | 17 | +3.1 (−6.3 to +12.5) |

The trial gained 14 games and lost 15. Overall wins went from 61 to
60 of 256 (−0.4 points, −4.7 to +3.9). On-target wins went from 60
to 59 (−0.4 points, −4.3 to +3.5). Deity wins went from 17 to 16
of 128. Immortal stayed at 44 of 128. Eliminations fell from seven
to five. Mean elapsed time per simulation changed by −0.07 seconds
(−0.34 to +0.19) on a shared machine.

Among 252 pairs with both seats alive at turn 100, Production changed
by +0.03 per turn (−2.20 to +2.37), population by +0.14 (−0.39 to
+0.69) and Science by −0.31 per turn (−1.32 to +0.73).

## What was decided

Keep the existing Builder priorities. The extra reward moved Builders
without a measurable increase in Production or wins. The sample still
allows a small gain or loss. The trial code is preserved in the pull
request history and excluded from the merged strategy.
