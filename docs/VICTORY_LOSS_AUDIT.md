# How CIVVIS loses each victory

A rival Science win, a rival taking our original capital, and our civilization
running out of cities are different endings. Treating them all as a generic
defeat loses the point at which each could still have been prevented. Use the
live ledger to count the endings, then use native replays to find that point.

```sh
# Deity, six-player Continents, latest ledger window; keep switch settings separate.
python3 tools/live_loss_audit.py --tag civvis-t7- --tag civvis-t8-
# A separate Deity benchmark. Expect only Domination and Score to be enabled.
python3 tools/live_loss_audit.py --setup duel --tag civvis-t9- --since all
# Full turn readings for an older Diplomatic loss.
python3 tools/live_loss_audit.py --since all --tag civvis-20261118T084012Z --json
# Compare only recorded arms within each matching setup; read live_screen for design.
python3 tools/live_loss_audit.py --gene denial-spies-cover-every-racer --tag civvis-t8- --json
```

Use `--ref` to freeze the ledger revision and `--runs` to prefer files on a
host. `--replay-per-loss 0` skips replay downloads. Each rate uses all games
verified to allow that victory as its denominator, including our wins. The loss
share instead uses all losses in the same cohort. Unknown settings have no
enabled-game rate. A confirmed elimination or harness concession is listed as
its own ending, not assigned to a rival victory. The report keeps the settings,
speed, ruleset, turn cap, modes and game family separate. It counts a resumed
game once using the benchmark's best-ending rule, and reads the summary and
replay for that ending.

The replay sample spans endings by turn. It does not estimate a change's
effect. Marks are exact opening boards, with the final observed board
separate. A continuation shows only the recorded portion of the game, so a
missing early turn or mission is not evidence that it never happened. An
unmet rival is unknown, not zero. Old six-player logs name the winning team
but not its member, so a matching player index in a solo setup is marked as an
assumption. Duel winners are identified by the sole rival. Diplomatic ballot
readback tells us what was cast, not whether that choice changed the outcome.

## What to test

| Loss | Evidence and the next change to isolate | Readout before promotion |
| --- | --- | --- |
| Science | The tech deficit is often present before Rocketry. Some successful disruptions hit a nonwinner, and other missions hit the winner only after its expedition launched. Separate early city and Campus payoff from denial targeting. Test the existing `denial-spies-cover-every-racer` arm before creating a new policy. | At t100 compare the tech and production gaps. Compare how many eventually winning rivals were successfully disrupted before launch and when their expeditions landed. Also record our wins and rival wins of every type. |
| Culture | In several sampled losses our domestic pool was far below another defender's. In those games slightly more domestic tourism from us alone would not raise the winning rival's bar. Separate matches where we could set the bar from matches where reducing the leader's tourism is the direct lever. Test earlier Theater Square investment against earlier disruption of the actual tourism leader. | Our domestic tourists and the leader's visiting tourists against the highest other observed domestic count at t100 and t150. Read the rival's finish and check Science and early-elimination losses for regressions. |
| Domination and elimination | In the early Macedon duel the first invasion preceded the first city loss and the capital fell later. Some later duels reached similar city counts at t100 but gave the rival a large tech and military lead. Use the original-capital tile, not the moving capital marker. Compare early frontier garrison and walls on the one hand, and upgrade timing and city retention on the other. | Holding the original capital, first city loss, and army trade against the strongest nearby major. Separate 2P and 6P survival. |
| Religious | In the sampled Byzantium loss the winning faith held eight of our nine cities on the last observed board. Find the turn when our majority changed and check unit purchases and legal interception before it. Don't pull troops off a front for a victory the host switched off. | Our cities following the leading religion and majority flips before the finish. Watch war losses and religious wins as well as rival religious wins. |
| Diplomatic | Historical games with the switch on show opponents gaining several points in one session even when our ballots registered. France went from 18 to 22, Sweden from 17 to 21. Use the ballot price and vote split to test whether earlier participation denial or more Favor could change the result. A final ballot with no affordable path is not a targeting bug. | Winner's points before and after the session, points from the targeted resolution versus matching ballots, and whether the host registered our votes. Do not count disabled games as successful defense. |
| Score | Both sampled Deity duel Score losses were already well behind before the turn cap. Against India our city counts tied at t150 but our score was less than half theirs. Expansion alone is not enough. Test yield growth and safely taking or retaining cities earlier, before resorting to a last-turn build sprint. | Score ratio, population, production, and cities at t100/t150 and the cap. A smaller final score gap bought by more Domination losses is a regression. |

Start with [Science](ROADMAP.md) on the six-player benchmark and with
original-capital survival on the duel. Fresh evidence can reorder those
priorities. For a behavior change, replay the decision against its control
first, then use one interleaved treatment per setup. Keep seeds, map, speed,
ruleset, turn cap, leader, assigned lane and other arms matched where possible.
Record the code revision and confirm the actual treatment in the recorded
genome. Use the [live screen](LIVE_SCREEN.md) to measure the change and its
uncertainty. Tens of games per arm can price a change in an intermediate
readout. Use at least a full benchmark block per arm as an initial win-rate
read, and extend it for the size of win-rate change you intend to claim.

A smaller share of one kind of loss is not by itself an improvement. Read
its enabled-game loss rate alongside the overall win rate and every other
ending. If losses merely move to another cause, keep the experiment open or
drop the treatment.
