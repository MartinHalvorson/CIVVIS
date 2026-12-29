# When can a Science opening afford another investment?

_2026-12-29 · six-player Deity on Continents_

## What was asked

Can the seat earn more Builder charges by reaching Feudalism earlier?
Should its most productive city give the queue to an Industrial Zone?
How much early defence and Culture can it trade for faster research?

The timing ideas come from Herson's [opening](https://www.youtube.com/watch?v=L86-YHkfxbQ&t=4363s)
and [midgame](https://www.youtube.com/watch?v=z2IctrOY0sU&t=514s) guides
and [discussion of growth](https://www.youtube.com/watch?v=UfRggDDyj7o&t=70s).
The [opening notes](https://www.youtubesummary.com/summary/L86-YHkfxbQ),
[midgame notes](https://www.youtubesummary.com/summary/z2IctrOY0sU) and
[indexed transcripts](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate examples. The guides use multiplayer balance changes. The
tests use the costs, abilities and offers of the game being played.

## How it was measured

At ledger `05096164` through 05:24 UTC on December 29, the seat won 23 of 42
six-player Continents Deity games. Rivals won 13 by Science. Of seven
Science assignments the seat won one by Diplomacy and lost all five with
Diplomatic victory disabled. Five faced RHAI and two faced other opponents.
The builds and active rules varied.

Use `python3 tools/live_status.py --ref 05096164`. Of those 42 games, 40
had histories available. The second sample uses 64 earlier six-player
Continents Deity games started December 15 through 22 with at least 90
turns, excluding continuations. For economic measures use the first
observation of a turn. For orders replay the history frame by frame as in
`tools/live_decisions.py`, with the checkout's live rules for the recorded
target. A new order can change what the planner remembers. The next host
observation stays fixed.

In the simulator, keep the same map, game index, civilization, seat, target
and five RHAI v5 opponents in each pair. Check the actual rules in the
returned rows. The mixed profile uses the common rules, all victories and
no seat bonus. The Science profile uses the Science rules, no Diplomatic
victory and the profile's level 2 seat bonus. Religion stays on in both.
A separate check removes the Science seat bonus.

The table gives two blocks per comparison on maps fresh for that test.
The second block starts 100,000 seeds after the first. Use the indicated
commit. Set `PROFILE` and `GENOME` to `whole` and `live` for mixed, or
`science` and `live-science` for Science. Set `RULE` to the rule below,
`N` to half the number of pairs, `SEED` to the first seed and `DIR` to
an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile "rhai-5-live-$PROFILE" --baseline-genome "$GENOME" \
    --games "$N" --start-seed "$SEED" --genes "$RULE" \
    --confirm-blocks 2 --block-stride 100000 --work-dir "$DIR"
```

## What it measured

### The deficit was visible by turn 60

The seven recent Science seats already trailed the best rival they had
met by a median 14 technologies. Four knew only one rival and three knew
two. The twelve earlier Science seats trailed by 12. For each game compare
the seat to the largest technology count visible to it before taking the
median. Unmet rivals could put the lead further out of reach.

The following medians use games still in progress with at least one city.
The simulated rows use the Industrial Zone controls and two 32-map Science
pilots from seeds 1862920000 and 1862925000 at `5edb512d6e` and `765837a484`.
The pilots omit `--seat-cheat-level 2` from the Science game arguments.

| Turn 100 | Seats | Cities | Citizens | Production | Science | Culture |
|---|---:|---:|---:|---:|---:|---:|
| Recorded, all targets | 37/40 | 7 | 39 | 105.7 | 43.3 | 36.8 |
| Simulated, mixed | 516/600 | 6 | 37 | 91.1 | 41.6 | 31.4 |
| Recorded, Science | 6/7 | 7.5 | 47.5 | 122.5 | 68.3 | 45.5 |
| Simulated, Science without bonus | 55/64 | 5 | 38 | 95.1 | 47.5 | 26.4 |
| Simulated, Science with bonus | 596/600 | 9 | 82 | 529.9 | 189.9 | 118.7 |

A priority that pays when the empire makes 530 Production per turn can
be unaffordable at 123. The assisted tests supply many close Science races.
Check where the same choice occurs in actual play before changing defaults.

### Wins on fresh maps

The comparison runs from the current choice to the named change.
A gain is a defeat that became a win. A loss is the reverse. The change
is 100 times gains less losses divided by pairs. Each ± is one standard
error of the paired differences. The intervals are conservative 95%
intervals for individual comparisons. Take 97.5% Clopper–Pearson limits
for the fraction of maps that flip and for the fraction of gains among
flips. Bound their product after transforming the latter fraction to twice
its value less one. Use the full range for the latter if nothing flips.
The intervals allow for sparse changes. Testing many ideas still makes
chance findings likely.

| Change | Profile | First seed | Wins / pairs | Gains / losses | Change (pp ± SE) | 95% interval (pp) |
|---|---|---:|---:|---:|---:|---:|
| Earlier Feudalism | Mixed | 1863800000 | 264 → 262 / 600 | 5 / 7 | −0.33 ± 0.58 | −2.75 to +1.89 |
| Earlier Feudalism | Science | 1863600000 | 391 → 387 / 800 | 65 / 69 | −0.50 ± 1.45 | −4.54 to +3.38 |
| Drop Industrial Zone priority | Mixed | 1863200000 | 264 → 270 / 600 | 26 / 20 | +1.00 ± 1.13 | −2.28 to +4.78 |
| Drop Industrial Zone priority | Science | 1863400000 | 296 → 293 / 600 | 28 / 31 | −0.50 ± 1.28 | −4.48 to +3.26 |
| Repeat on fresh starts | Science | 1868500000 | 488 → 474 / 1000 | 40 / 54 | −1.40 ± 0.97 | −4.41 to +1.08 |
| Earlier Spies | Mixed | 1866300000 | 358 → 357 / 800 | 13 / 14 | −0.12 ± 0.65 | −2.41 to +2.08 |
| Earlier Spies | Science | 1866500000 | 400 → 406 / 800 | 45 / 39 | +0.75 ± 1.15 | −2.41 to +4.21 |
| Drop both Monument triggers | Science | 1868700000 | 310 → 292 / 600 | 61 / 79 | −3.00 ± 1.97 | −8.73 to +1.86 |

Use `science-feudalism-for-builders` at `e1489a49eb`,
`industrial-zone-claims-the-producer-queue` at `5edb512d6e` for the
first two Industrial Zone comparisons and `e70964e73e` thereafter.
At that revision the other tests use `science-denial-trains-spies`,
`outgunned-seat-opens-armed`, `gold-buys-the-idle-trader` and
`trader-fills-the-idle-route`. The Trader comparisons share controls.

### Why the earlier civic failed to pay

In the six recent Science games that reached Feudalism, Recorded History
and Divine Right were already complete. Feudalism came 21 to 33 turns
after Defensive Tactics. In that interval, 26 new Builders with three or
four charges appeared on a city training one at the preceding turn's last
observation. The timing suggested a chance to earn Serfdom's two extra
charges.

[The optional rule](https://civvis.ai/github/pull/12289) advances Feudalism
after Political Philosophy with three cities, no immediate threat and no
recovery plan. It looks for a free policy change and a Builder due soon.
In two 32-map Science pilots from 1862925000 at `765837a484`, the civic
arrived earlier on 20 assisted maps and 18 unassisted. During the turns
gained, only 7 of 74 and 15 of 73 newly seen Builders matched the previous
queue. Counting charges at first sight through turn 100 across every map,
the change was +1.09 ± 2.04 assisted and −0.38 ± 0.84 unassisted. Natural
Philosophy lost 2.12 ± 1.12 and 3.28 ± 0.99 turns of Campus adjacency.
The earlier unlock often came without a Builder ready for the card.

### Early Culture and productive cities

Two rules can give a Monument the same place in a Science queue.
At `e70964e73e` test all four combinations of `science-seat-monuments`
and `adaptive-and-diplomat-monuments` on two blocks of 300 Science maps
starting at 1868700000 and 1868800000. Repeat the first rule's test using
a baseline file without the second. With either or both on, all game and
rival records agreed apart from the genome and timing. Dropping both
changed 201 of 2,459 decisions in the seven Science histories at
`c823e493a1`. In simulation, completed civics fell by 0.72 ± 0.04 by turn
60. By turn 100 the seat knew 0.45 ± 0.14 more technologies. Culture
defeats rose from 68 to 85. The two blocks disagreed on wins, down 21
and up three.

Removing the Industrial Zone priority looked especially costly for an
empire with three cities and 35 Production by turn 20. This split emerged
while looking at the first 600 Science pairs. The difference in win
changes between fast starts and the rest was −7.2 ± 2.5 points. Keeping
that definition on 1,000 fresh maps gave +0.2 ± 1.9. Production fell
by 4.81 ± 2.05 by turn 100 across those maps. The split failed to repeat.

{{DEFENCE}}

### What changed on the board

[Land purchases](https://civvis.ai/github/pull/12492) now account for
comparable, idle plots the same city already owns. For plain land with
Food and Production of 1 and 2, 1 and 3, or 2 and 2, check the next ten
turns after a verified purchase. With two or more spares, 30 of 31
purchases went unworked in the recent sample and 24 of 26 in the earlier
one. Without a spare the counts were 12 of 59 and 15 of 98. The check
keeps resource plots, extra yields and land for a district available.
At Aduatuca on turn 21 of `civvis-t12-20261216T195718Z`, a 40 Gold plot
gave way to an 80 Gold Trader. The host offered the Trader. The tape
cannot show whether that purchase would have succeeded.

[Food from trade](https://civvis.ai/github/pull/12323) gets credit for
opening a district slot only when the next population threshold frees
one. A city of six with three districts already placed needs ten citizens.
[Machinery](https://civvis.ai/github/pull/12352) now requires every
prerequisite for the two-Archer shortcut. [Builders](https://civvis.ai/github/pull/12365)
can continue a safe repair. In 43 paired waits with comparable follow-up
the repair came sooner eight times and later twice, counting a site still
damaged after ten turns as eleven. [Garrisons](https://civvis.ai/github/pull/12380)
can stay at a breach instead of chasing a Missionary. The
[stacked unit check](https://civvis.ai/github/pull/12470) kept the
stronger soldier in Lixus and Ziz. These are order changes. Whether either
city would have held is unknown.

{{COMBINED}}

## What was decided

Keep Feudalism optional and off. Keep the existing Monument and Industrial
Zone priorities. The evidence for training Spies earlier is too weak to
change the default. {{DECISION}}

For the next Science test, track the technology deficit by turn 60 and
the turn the third city appears. Check what production or protection a
faster research plan displaced. Retain wins on fresh maps and subsequent
live results as the tests of whether those gains convert.
