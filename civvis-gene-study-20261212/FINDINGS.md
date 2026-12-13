# CIVVIS gene results · 12 December 2026

**13 proposals · 10 merged, 3 withheld.** No default or force-list edits in these proposals. The live games predate the changes. [Open the interactive report](index.html) or [look up a gene](data/genes.html).

**Strongest result.** Finishing the turn after the opening volley raised wins from 40 to 52 in the same 299 enabled seats (+4.01 percentage points, paired 95% interval +1.36 to +6.73). Across all six players, CPU time per turn changed by +0.57 [−3.01, +4.11]%. The games took different paths. [Raw seat results](data/seat-changes.csv)

94 of 96 maps had both enabled and disabled seats. On those maps, the repair improved the win gap between enabled and disabled seats by +10.01 percentage points (95% interval +3.35 to +16.79). Of 40 changed winners, 15 moved to enabled seats and 3 moved away. The gap went from −8.21 to +1.81 (95% interval for the revised gap −5.31 to +9.06). The latter estimate alone is too uncertain to justify turning the gene on by default. The Firaxis adapter uses a separate execution path.

On the first and second 48 maps, the estimated improvements were +5.08 and +14.79 points. With all victories open, Diplomatic disabled, and both Diplomatic and Religious disabled they were +7.63, +7.76 and +14.34 points. These [descriptive checks](data/splits.csv) reuse the 96 maps. The comparison still needs independent seeds to measure how well it generalizes.

## Which genes to prioritize

The 23 historical tournament reports cover **88,554 games**. Of the 53 win signals in the first 20 reports, 49 kept the same direction and 10 passed the statistical correction in the next two reports. The three repeated negative results led to the turn, Builder and Culture changes below. [All original signals](data/both-checks.csv) · [Explore all versions](data/genes.html)

The [third check](data/third.csv) added 8,829 games with a separate seed range. Across all three follow-ups, 47 of 53 signals kept their direction and 9 passed all three corrected tests. The old turn and Builder rules again had large negative estimates. The Culture card signal was weaker and missed the third threshold. All reports used player code from before these changes.

The strongest positive signal, `lane-delegates-production-2`, was already selected. Its estimated win advantage was +6.85, +7.30, +6.92 and +6.39 percentage points across the four samples. The original defaults already selected a version of every positively flagged family and no negatively flagged family. The [same pattern](data/third-coverage.csv) held with the 350 defaults selected in #7152. A forced live configuration may make different selections.

All six negative signals on the original common force list stayed negative in the three follow-ups. Only the old Theater v2 in the second check and the old Neighborhood rule in the third passed a corrected test. The old Neighborhood estimate in the third check was −1.36 points (SE 0.36). The revised rules need their own comparisons.

Of 1,219 variable genes at #7152, 1,214 had standard estimates. [Five had small samples only](data/genes.html?scope=recentGaps). Three of those were on the live force list. They received assignments in the [clean 12-map pilot](experiments/publication/estimates.csv). The other two were each assigned in six games with five simulator rivals. An assignment can go unused during play.

## What the tests established

- **Turn execution.** The strongest historical negative signal came from the refusal-only player. In four diagnostic games the old player ended its turn after 198 of 200 opening volleys with more orders planned. Its discarded plans contained 246 production orders. The revised player stopped early in 0 of 202 cases. [Diagnostic](experiments/frames/diagnostic.json)
- **Builder safety.** On identical boards the strict retreat rule had dropped 41 safe last jobs. The change restored all 41 under the opt-in rule. The separate Barbarian rule added one Mine order on 47 saved live turns. The host can still refuse an order after the Builder gives up its retreat. [Builder comparison](experiments/charge/diagnostic.json)
- **Culture cards.** On four matched maps, the two cards occupied 217 turns with the creator funded but blocked by slots. That fell to 38. Combined Writer and Artist recruits went from 137 to 140. [Card observations](experiments/cards/diagnostic.json)

**Amphitheaters.** Moving a Builder job to another city changed 3 of 24 all-Culture maps. Average turn-150 Tourism changed by +2.08. On the last ten maps, only one changed. Tourism rose 0.41 but the player making the first different decision lost a game it had won. The measured Culture seat won 0 of 12 against a mixed field on each build. Two saved live replays displaced both planned Builder jobs and dropped one order. [What caused the differences](experiments/culture/ATTRIBUTION.md)

**Unit preservation.** Across 12 interleaved pairs, gameplay agreed for all 72 seats. The geometric mean change in CPU per turn was −6.50 [−7.23, −5.76]% and retired instructions changed by −5.98%. The gene was active on 71 seats and is off by default. Peak memory rose 0.013% on this host. [Per-game timing](experiments/unit/speed.csv)

**Battle solver.** Four game pairs with the solver enabled in every seat matched on every gameplay field. Across 708 turns per build the revised player used 2.47% less total CPU and retired 2.28% fewer instructions. These costs apply to separate experiments and cannot be added together. [Full games](experiments/performance/7108/summary.txt) · [112 controlled scenarios](experiments/performance/7108/fixture/summary.txt)

## Prince self-play

Each comparison changes one rule on two frozen builds. The figures show the difference between enabled and disabled seats within a map, in percentage points. The last column is the change in that difference with a paired 95% bootstrap interval. A positive change favors the revision. Uniform draws carry no weight.

| Revision | Maps | Mixed | Changed winner | Before | After | Change [95% interval] |
|---|---:|---:|---:|---:|---:|---:|
| [Finish ordinary orders](experiments/frames/screen.csv) | 96 | 94 | 40 | −8.21 | +1.81 | +10.01 [+3.35, +16.79] |
| [Final Builder job, strict safety](experiments/charge/screen.csv) | 24 | 24 | 7 | −6.01 | −12.57 | −6.56 [−22.34, +9.38] |
| [Strict safety, fresh maps](experiments/charge-holdout/screen.csv) | 24 | 23 | 9 | −0.58 | +2.89 | +3.47 [−10.71, +18.75] |
| [Final Builder job, Barbarian safety](experiments/charge-risk/screen.csv) | 24 | 24 | 3 | +0.56 | +0.56 | 0.00 [−9.84, +10.00] |
| [Culture wildcards](experiments/cards/screen.csv) | 24 | 24 | 8 | −9.64 | −9.64 | 0.00 [−14.93, +15.08] |
| [Defensive Theater priority](experiments/theater/screen.csv) | 48 | 46 | 8 | −1.99 | −1.99 | 0.00 [−6.88, +6.84] |
| [Neighborhood timing, first version](experiments/housing/screen.csv) | 24 | 24 | 2 | −2.15 | −5.38 | −3.23 [−9.94, 0.00] |

The strict Builder test transferred two wins to enabled seats and four away. The repeat on fresh maps transferred three to them and two away, changing the contrast by +3.47 points. The condition for withholding was a second drop. Civilian losses changed by −0.05 and −0.38 in the two tests, with both intervals spanning zero. The changes in score share and idle share reversed direction. Keep the last-job fix and leave strict safety off. The Barbarian-only test uses another flag and separate maps. Its win gap was unchanged. Its estimated advantage in civilian losses fell from 0.28 to 0.11 per seat (change in the loss contrast +0.18, 95% interval −0.51 to +0.85). [Builder follow-up plan](reproduce/charge-followup-plan.txt)

A new winner on the same side makes no difference to the win estimate. Small trials can miss infrequent triggers. A zero-width interval can mean no changed win contrast. Intervals here are exploratory and do not adjust for the number of comparisons. [Map-level results](data/seeds.csv) · [Precision and single-map sensitivity](data/precision.csv)

## Science races

| Revision | Maps | Wins before → after | Gained / lost | Δ Spaceport | Δ landing [95% interval] |
|---|---:|---:|---:|---:|---:|
| [Defensive Theater priority](experiments/theater/race.csv) | 64 | 9 → 7 | 2 / 4 | −1.69 | +0.14 [−0.83, +1.16] |
| [Theater, fresh maps](experiments/theater-holdout/race.csv) | 96 | 9 → 8 | 4 / 5 | +0.07 | −0.66 [−1.82, +0.50] |
| [Neighborhood timing, first version](experiments/housing/race.csv) | 32 | 1 → 1 | 0 / 0 | −0.22 | +0.03 [−0.78, +0.81] |

Earlier is better for Spaceports and landings. We assign turn 251 to misses. Play can continue after a rival wins. Only the first result counts toward wins. We chose first-result wins as the primary follow-up measure after seeing the first Theater comparison. [Original follow-up plan](reproduce/theater-holdout-plan.txt)

**Withhold the Theater change.** On the 96 new maps, production on turn 150 rose +9.25 [+4.15, +14.92] and Science rose +6.77 [+0.54, +13.42]. But first wins declined in both samples. In the follow-up, four wins were gained and five lost. Spaceport timing changed by +0.07 [−0.73, +0.92] turns, and one fewer expedition landed. The average finish was slightly earlier when play continued. Its interval includes slower finishes. The results leave a win benefit uncertain. On seed 812121024 Russia won despite arriving 13 turns later. On 812121075 Rome lost despite arriving two turns sooner. Rival timing matters.

With Diplomatic and Religious victories disabled, the live Science seat won **1 of 51**. The first simulated control won **9 of 64**. The median turn-100 city counts were six versus eight live and eight versus five in simulation, comparing CIVVIS to its strongest known Science rival. Of 42 live losses to Science, 21 ended without a finished Spaceport. These differences limit what simulator gains can establish about Firaxis games. [Match settings](data/field-check.csv) · [First-result counts](data/race-progress.csv)

## Housing follow-up

The 24 Prince pairs and 32 Science pairs tested the first timing rule. The later version leaves priority alone for replacement districts and Public Transport, which can change food supply. One map accounted for the entire decline in the original Prince win contrast. We selected that case for diagnosis. [Follow-up design](reproduce/housing-food-plan.txt)

The control, first rule and revised rule produced these winners on 812145004 in order — Kongo, Vietnam, Kongo. The update changed 0 of 54 archived turns relative to the first rule. The selected maps cannot estimate the updated win effect. [All five maps](experiments/housing-followup/maps.csv) · [Order comparisons](experiments/housing-followup/orders.csv)

The narrower rule at `5644d89ac3` reproduced all 30 seat records in the five-map check. On the remaining 19 maps the revision changed gameplay on 1 and winners on 0 relative to the first rule. Across all 24 maps relative to the control, 0 wins moved to enabled seats and 0 moved away. All seeds had been seen. The last edit to #7085 concerns games that continue after the result and was tested separately. [Regression plan](reproduce/housing-regression-plan.txt) · [Map results](experiments/housing-followup/regression.csv)

## Integration decisions

Pull request status was checked at 18:53 UTC on 12 December. The [hosted timings](COSTS.md) cover the reviewed branches. The [post-merge checks](data/main-checks.json) identify the exact squash commits. An operator halt was active during the handoff check. The spectator reported `cdc8080ed5`, which predates these changes. Live performance remains unverified.

| Proposal | Status | Evidence and decision |
|---|---|---|
| [#7071](https://civvis.ai/github/pull/7071) · Shared city rosters | merged `3582f7a76b` | All 10 game pairs agreed. Clearing the roster took 92.85% fewer instructions in isolation. Full-game instructions fell 0.09% overall. |
| [#7073](https://civvis.ai/github/pull/7073) · Chopping for Settlers | withheld | The revised player gained three wins, but both fresh samples reversed the early production gain. Two replays showed one-turn Settler delays. |
| [#7074](https://civvis.ai/github/pull/7074) · Finish paid Amphitheaters | withheld | Both alternative city assignments on saved live turns were overridden. One control Builder order was lost. The proxy field was 0 of 12 in both builds. |
| [#7075](https://civvis.ai/github/pull/7075) · Defensive Theater priority | withheld | First wins went from 9 to 7 in the first 64 games, then from 9 to 8 on 96 new maps. Turn-150 production still rose 9.25, but Spaceports were 0.07 turns later. Withhold the rule. |
| [#7077](https://civvis.ai/github/pull/7077) · Ordinary orders after a volley | merged `4a8b3da55a` | Missed follow-ups fell from 198 of 200 to 0 of 202. The paired win contrast improved 10.01 percentage points on 96 maps. This opt-in remains off. |
| [#7079](https://civvis.ai/github/pull/7079) · Neutral healing locations | merged `5ab7713a70` | All 10 game pairs agreed. Instructions fell 0.39% overall. CPU time was sensitive to the first control. |
| [#7083](https://civvis.ai/github/pull/7083) · Actual live settings and replay | merged `52c42b5353` | Removed ten superseded listings in each of five forced settings, with no change to the 341 unforced entries. Checked 1,460 version orderings. |
| [#7085](https://civvis.ai/github/pull/7085) · Housing before the growth deadline | merged `23846a8945` | The updated timing rule changed 17 city orders on 54 saved turns. The 32 Science and 24 Prince pairs measured the first version. The update retains priority for replacements and Public Transport. |
| [#7090](https://civvis.ai/github/pull/7090) · Unit preservation | merged `3bf6aabf17` | All 72 seat records agreed. CPU per turn changed by −6.50% and retired instructions by −5.98% with the gene heavily sampled. |
| [#7099](https://civvis.ai/github/pull/7099) · Complete the last Builder job | merged `7b960b38f1` | Restored 41 of 41 missed jobs. Separate 24-map strict-safety samples gave −6.56 and +3.47 points. Keep the mechanical fix and leave strict safety off. Barbarian safety broke even and added one Mine order on 47 saved turns. |
| [#7108](https://civvis.ai/github/pull/7108) · Battle solver | merged `9073164b0d` | Matched all 112 decisions and forecasts. Standard cases used 9.86% fewer simulations. Four matched games saved 2.47% CPU and 2.28% retired instructions overall. |
| [#7117](https://civvis.ai/github/pull/7117) · Writer and Artist wildcards | merged `e937969a6a` | Funded cards blocked by slots fell from 217 to 38 observations. The longest stretch fell from 32 turns to three. Disabled traces matched. |
| [#7121](https://civvis.ai/github/pull/7121) · Compare gene revisions | merged `e545ab316c` | The two-build comparison reproduced all 84 independently enumerated seat pairs on 11 mixed maps. Its 40 focused tests passed normally and under Python optimization. |

[Local validation](data/validation.csv) · [Hosted checks](data/hosted.json) · [Review patches](review/sources.csv) · [Rerun a trial](README.md)
