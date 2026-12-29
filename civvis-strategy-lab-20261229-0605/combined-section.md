### Six fixes on the same histories

Apply the six patches for [district capacity](https://civvis.ai/github/pull/12323), [Machinery](https://civvis.ai/github/pull/12352), [repairs](https://civvis.ai/github/pull/12365), [defending a breach](https://civvis.ai/github/pull/12380), [stacked garrisons](https://civvis.ai/github/pull/12470) and [land purchases](https://civvis.ai/github/pull/12492) to one fixed source tree. The base is `c2581a8335`, with the same tree as `30404f482a`. Both sides keep the new Feudalism preference off. Neither includes the Maya and Nubia correction or the private Magnus experiment. The combined patch in [bundle.patch](reproduce/bundle.patch) was made from the six reviewed changes. Later work on the main branch is outside the comparison.

Replay both builds against the same 104 recorded games twice, alternating which runs first, then reversing that order. Compare the multiset of proposed orders at the same position in the recording as well as the turn and frame. Two recorded frame labels appeared twice among the differences. Matching only by turn and frame would conflate them. Repeat decisions and input fingerprints agreed on the two passes.

| Sample | Histories | Decisions | Histories changed | Decisions changed |
|---|---:|---:|---:|---:|
| Recent | 40 | 14,404 | 26 | 235 |
| Earlier | 64 | 25,062 | 37 | 846 |
| All | 104 | 39,466 | 63 | 1,081 |

Among the first changed decisions, 39 included a plot purchase, ten changed only movement, seven included an improvement, three involved repair alone, two changed a route, one involved ranged combat and one changed research. Multiple orders can change in a decision. All 164 differences previously recorded in the narrower individual checks showed the same additions and removals when combined. These comprised 149 for purchases, nine for repairs, two each for garrison selection and route valuation, one for defending a breach and one for research. Their individual checks used different cutoffs and subsets of games. The full replay goes later, covers more games and allows changes in internal planning memory to carry forward. The additional differences cannot all be assigned to interactions between patches.

| Controller cost | Mean paired log change × 100 | Ratio of totals, % change |
|---|---:|---:|
| Retired instructions | +0.023 ± 0.011 | +0.034 |
| Processor cycles | −0.263 ± 0.374 | −0.064 |
| CPU time | −0.315 ± 0.311 | −0.321 |
| Elapsed time | +0.465 ± 0.549 | +0.562 |

The first pass timed each game. The second collected the hardware counters. Both versions read identical historical inputs even if their orders differed. Instruction use increased slightly. The other differences are small relative to shared-machine noise. Neither pass measures controller cost during an actual host match.
