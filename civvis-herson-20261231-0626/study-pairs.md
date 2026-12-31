
Two hosted runs at the same revision tested **existing** rules. Neither
the purchase patch nor a Lua deal session is exercised by these games.

* [Mixed targets](https://civvis.ai/github/actions/runs/52936331798) used
  `rhai-5-live-whole`, the common 631-rule baseline and no seat bonus.
  Begin at seeds 1973100000 and 1973200000.
* [Science](https://civvis.ai/github/actions/runs/52934509068) used
  `rhai-5-live-science`, the 643-rule Science baseline, the Emperor seat
  bonus and Diplomatic victory disabled. Begin at 1973400000 and 1973500000.

Use 150 consecutive seeds per block. On every map play the baseline and
three single-rule changes against five simulated Deity rivals, to a limit
of 250 turns. Check build, settings and active rules on readback and match
seed, civilization, seat, assigned target and starting land. This gives
2,400 games on 600 maps and 1,800 paired comparisons sharing their baseline.

| Label | Switch | Mixed baseline | Science baseline |
| --- | --- | --- | --- |
| Chemistry | `chemistry-before-the-rocket` | Off | Off |
| Buildings | `campus-building-claims-the-queue` | On | On |
| Power | `power-the-laboratory-2` | Off | On |

The switches adjust the technology path, the priority of buildings in
the Campus queue, and the value assigned to yields available with Power.
Both baselines also have `science-victory-drive`, which can route to
Chemistry independently. A switch measures the extra effect on top of
the other rules in that profile.

Count any win as the primary endpoint. Show Science wins separately.
Compare off to on even when the baseline had the rule on. Use the exact
two-sided sign test on pairs with a changed win outcome and Holm correction
across six tests. Report paired means with one standard error. A snapshot
needs both sides at that turn. The sample can miss small win effects.
