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
