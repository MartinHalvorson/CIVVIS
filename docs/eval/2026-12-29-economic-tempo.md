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

Use Online speed, a 74 by 46 Continents map, nine city-states and 250 turns.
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
for the fraction of maps that flip, `q`, and the share of gains among flips,
`p`. Evaluate `100 × q × (2p − 1)` at the four corners and keep the extremes. Use the full range for `p` if nothing flips.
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
| Drop armed opening | Mixed | 1870000000 | 353 → 371 / 800 | 116 / 98 | +2.25 ± 1.83 | −2.24 to +7.27 |
| Drop armed opening | Science | 1870200000 | 402 → 402 / 800 | 0 / 0 | +0.00 ± 0.00 | −0.55 to +0.55 |
| Drop Trader purchase | Mixed | 1870400000 | 250 → 256 / 600 | 43 / 37 | +1.00 ± 1.49 | −3.11 to +5.51 |
| Drop Trader queue claim | Mixed | 1870400000 | 250 → 250 / 600 | 62 / 62 | +0.00 ± 1.86 | −5.09 to +5.09 |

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
In two 32-map Science pilots from 1862925000 on a local working build
with the new rule based on `765837a484`, the civic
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

### An earlier Campus or a lower construction price

Letting the Campus and Library pass other claims gained 1.21 ± 0.26
technologies by turn 60. By turn 100 the seat had 7.51 ± 1.60 fewer
citizens, 55.65 ± 19.91 less Production and 0.12 ± 0.37 fewer technologies.
The 72 assisted maps from 1862905000 at `5edb512d6e` gave 38 wins
without `science-campus-and-library-pass-the-claims` and 35 with it.

Herson's opening guide places a Commercial Hub, then returns to a Builder.
Check the ordinary Campus, Commercial Hub, Harbor and Industrial Zone
through turn 100. Match each unfinished foundation to a verified production
order for that city and district on the same or previous turn. All 569
foundations with prices on multiple turns kept their original price.
For 520 of 585 placements the host had offered the same site on an earlier
turn. In 432 the first quote was lower. In eight it was higher.

Choosing the site that early requires foresight. In a replay of the six
corrections below, take the first `produce_next` per city and district
through turn 90 with that site on the current menu and no placement or
investment. The host treats it as a hint for the next build. In the
recent sample 33 of 167 hints matched the district and site placed
within ten turns. In the earlier sample 30 of 251 matched. Even when
the recorded game gave the same hint for that city and district on
that turn, the counts were 27 of 136 and 21 of 177. The price lock
is real. A hint alone is too weak a reason to commit the slot.

### Which Trader priority earns the first route?

On 144 mixed starts from 1868900000, dropping the Gold rule cost six
wins and dropping the queue rule gained eight. On the fresh maps in
the table, dropping the Gold rule gained twelve wins in the first block
and lost six in the second. Dropping the queue rule gained five and
lost five. Keep the opposite rule in place for each removal.

Use the first ten-turn snapshot with an active route, from turn 10 to
100. Assign 110 if none shows one. Both removals left the timing of
the first route slot unchanged. Dropping the purchase delayed the
first observed route by 7.18 ± 0.64 turns. Dropping the queue claim
delayed it by 13.95 ± 0.84. With both, 424 of 600 had a route by turn
40. Without the purchase that fell to 329. Without the queue claim it
fell to 263. Filling capacity sooner did not reliably change who won.

### What does the armed opening cost?

Removing the armed opening can also change Oligarchy to Classical
Republic. In mixed play, removal gained 1.48 ± 0.21 Science by turn 60,
cost 15.01 ± 2.46 military strength and left six fewer seats with a city.
The standard combined score rated the opening harmful. On wins, removal
cost three in one block and gained 21 in the other. Among the 116 gains,
114 were Diplomatic. All 98 lost wins were Diplomatic.

One possible distinction is contact with a rival before turn 20. The
turn 10 observations and those early meetings matched in each pair.
Without prior contact, removing the opening gained twelve wins in 341.
With contact it gained six in 459. The gap was 2.21 ± 3.68 points,
too uncertain to support this distinction.

With the Science bonus no measured game changed. The bonus reduces
the combat difference below the rule's usual four-point threshold.
In the seven recorded Science histories, removing the rule changed
365 of 2,459 decisions. A quiet benchmark here gives no evidence on
the value of the decision.

Without the Science bonus, two further blocks of 150 maps from
1871100000 and 1871200000 changed 297 of 300 games. Remove
`--seat-cheat-level 2` from the Science profile's game arguments for
this check. Dropping the opening moved wins from one to three, with
three gains and one loss. On turn 60 the seat had 2.56 ± 0.43 more
Science and 12.23 ± 3.99 less military strength. Two fewer seats held
a city. On 1871200077 the winning Canada launched its satellite five
turns later and kept every city. The losing Canada dropped four cities
after turn 100. All four wins reached ten cities by turn 100, as did
three of the four losing versions.

### When a city cannot train an ordinary Archer

The [opening correction](https://civvis.ai/github/pull/12404) checks
the unit Maya or Nubia can train and guards nearly finished paid work
when it is safe. In eight earlier games all 132 added direct requests
through turn 60 had a current offer from that city. Across 40 recent
games playing other civilizations, all 5,129 decisions through turn 60
were unchanged.

Test the code on the tree at `30404f482a` with the rule on. For each
civilization take two blocks of 48 maps. Start Nubia at 1867000000
and 1867600000 without the Science bonus, and at 1867200000 and
1867800000 in mixed play. Add 100000 for Maya. On the first four
maps in each civilization's first block per profile, count the unique
Archers on turn 40. Fifteen of 16 corrected seats had four or more.
Only one control did.

Science without assistance lost 24 fewer cities by turn 100 in 192
pairs, a mean change of −0.125 ± 0.097. Neither version won. Mixed
play lost 22 more cities, +0.11 ± 0.08. Wins rose from 88 to 90,
+1.04 ± 3.91 points. The correction improved access to the intended
defence. Maya knew 0.84 ± 0.17 fewer
technologies by turn 60 in the unassisted sample. Nubia accounted
for 23 of the 24 fewer city losses. Track the civilizations separately.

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

### Six corrections together

Take the tree at `30404f482a`, with the Feudalism rule off. Apply just
the reviewed changes from #12323, #12352, #12365, #12380, #12470 and
#12492. Replay the same 104 histories through both versions. Repeat
with the binary order reversed. Both passes reproduced the same
changes in 1,081 of 39,466 decisions in 63 games. The first difference
in 39 games involved land purchases. Later changes include consequences
for the planner’s memory. All 164 changed decisions from the narrower
individual checks showed the same additions and removals.

For each history take 100 times the logarithm of the ratio of new cost
to old. On the timed pass CPU changed by −0.31 ± 0.31 and elapsed time
by +0.46 ± 0.55. On the second, retired instructions changed by
+0.023 ± 0.011 and cycles by −0.26 ± 0.37. These numbers approximate
percent changes. The evidence supports a small increase in instructions.

Play the same two versions on the following starts. The games use the profiles above. A different journal can be a change in wording alone. Count the games in which measured results changed beyond timing.

| Setting | First seed | Changed games / pairs | Wins | Gain / loss | Change (points, 95% interval) |
|---|---:|---:|---|---:|---|
| Mixed | 1870800000 | 7 / 64 | 27 → 26 | 0 / 1 | −1.56 (−9.56 to +9.32) |
| Science without bonus | 1870900000 | 6 / 48 | 0 → 0 | 0 / 0 | +0.00 (−8.72 to +8.72) |
| Science with bonus | 1871000000 | 12 / 48 | 24 → 23 | 0 / 1 | −2.08 (−12.57 to +12.26) |

On 1871000043 the first difference observed on turn 132 involved a
Trader's destination. Ulaangom already had three specialty districts
and six citizens. The original plan reached seven by turn 133 and nine
by 160. The new one stayed below seven through 165. A Science win
on 168 became a rival Culture win on 166. Losing the extra credit
for a district slot can still cost real growth.

On 1870800034 a Builder stayed close to damaged Cotton on turn 133.
The improvement worked again by turn 136 instead of 149. Babylon's
Diplomatic victory on 152 became a Religious defeat on 149. Arabia
converted Ugarit to reach six of eleven Phoenician cities. The two
games ended with Babylon holding ten cities and none lost.

A read-only observer reproduced both sides of both losses, matching
the original decision journals and game rows apart from timing.
The initial changes are visible. The later swings cannot be assigned
to one local decision. Two losses and no gains across these three
settings warrant further checks. There is no demonstrated increase
in wins from combining the corrections.

## What was decided

Keep Feudalism optional and off. Keep the existing Monument and Industrial
Zone priorities. The evidence for training Spies earlier is too weak to
change the default. Keep the two ways of getting a Trader.
Retain the armed opening for now. The next useful comparison separates
the choice of government from the number of Archers. Disabling the
whole rule trades away some protection.

For the next Science test, track the technology deficit by turn 60 and
the turn the third city appears. Check what production or protection a
faster research plan displaced. Retain wins on fresh maps and subsequent
live results as the tests of whether those gains convert.
