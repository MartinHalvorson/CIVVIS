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
