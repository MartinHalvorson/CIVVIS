# Science and Culture after the November gene cuts

## Which switches actually changed?

The control is main at `342f7659d859f774d910b0930709efd7103586d5`, the build
at the start of this investigation. A **live arm** here uses the deployment
defaults, the checked-in host list and the additions for the assigned lane.
The command-line decider resolves them together. A reported tag can still
have no work to do in a particular game.

There were three changes. The November 12 review (#5234, `fa29ddc336`)
removed 68 defaults. The November 28 host change shortened the force list.
Then #5994 (`28d24b3ee1`, November 28 at 02:44 UTC) removed 68 defaults.
Only two names occur in both sets of 68. #6501 released six holds. A release
makes a tag eligible for selection again. It does not switch the tag on.

The ledger captures the gap between the host change and #5994. The two
Culture games on either side of #5994 have **identical 422-tag host lists**.
The seat lost 67 reported treatments and gained `siege-is-progress-2`.
For Science the reference pair is the pair used by the
[November Science study](2026-11-28-science-race.md). Its intervening game
also has 67 of the 68 still seated. The Science snapshots include some
other changes, so the separate 68-tag test matters.

| Assigned lane | Before | Host cut only | After | Lost, before minus after | Back on the control |
|---|---|---|---|---:|---:|
| Science | 767 | 606 | 544 | 234 | 220 |
| Culture | 779 | 608 | 542 | 240 | 221 |

Counts are the decider's treatment lists, after resolving forced versions.
The losses are set differences. The post-cut lists also gained 11 and 3
names respectively. Comparing the outer force lists alone gives 203 and
210 losses. Every dropped name is still registered. On the control the
Science seat reports 876 treatments and Culture 872.

* Of the first 68, 65 are on both lists. The production default
  `strategic-wonders` also runs, outside the reported live list. The two
  missing names are `boosted-bargain-first-2` and
  `capture-go-or-stand-down`. Both also appear in the later host cut.
* Of the second 68, 60 are already on both lists. The remaining eight are
  `age-closer`, `diplomatic-lane-forecast`, `doomed-blow-veto`,
  `early-cities-keep-their-distance`, `industry-before-the-army-2`,
  `pingala-follows-research-2`, `research-building-catchup` and
  `walls-release-the-one-blow`. Several have a different version in play.
* Restoring all 14 or 19 missing live treatments would displace
  `capture-go-or-stand-down-2` and `city-campaign-3` on both seats.
  Culture lost three lane-specific tags that the Science pair misses,
  `culture-deck-seats-the-great-person-cards`, `culture-denial-heist`
  and `culture-seat-monuments-2`. The host already forces the original
  Monument policy. A normal lane addition cannot replace that version.

## What happened against Firaxis

Ledger `7d682d80dcabce28d395ad43c11832cada64c123`, one finished game
per `live_status.games` key. These are Deity, six majors, nine city-states,
Small Continents, Online, 250 turns, no rival mods, own victory enabled
and Diplomatic off. Science includes both settings of Religious. Culture
here has Religious off. Wins count the assigned victory. The fixed-turn
columns use games with a reading at that turn. The denominators after
the means matter because losses can end a game before the mark.

| Science | Wins | Lost to Science | Population t100 | Science t100 | Techs t150 | At least 45 techs by t150, all games |
|---|---:|---:|---:|---:|---:|---:|
| T7 before | 0/93 | 71 | 45.0 (82) | 71.6 (82) | 44.5 (82) | 41/93 |
| T7 cut | 0/39 | 31 | 41.5 (33) | 64.0 (33) | 41.9 (35) | 11/39 |
| T11 restored | 6/83 | 62 | 45.7 (76) | 74.0 (76) | 44.1 (75) | 27/83 |

| Culture | Wins | Lost to Science | Culture t100 | Faith/turn t150 | Cold War by t145 | Concert by t155 | Mean concerts per game |
|---|---:|---:|---:|---:|---:|---:|---:|
| T7 before | 1/28 | 22 | 50.4 (28) | 73.7 (25) | 6/28 | 8/28 | 12.9 |
| T7 cut | 0/59 | 49 | 49.4 (56) | 69.9 (53) | 3/59 | 8/59 | 10.0 |
| T11 restored | 0/28 | 23 | 50.0 (27) | 61.7 (24) | 5/28 | 7/28 | 13.3 |

T7 before covers launches November 22–28 before the host cut. T7 cut
covers November 28–December 4 launches with fewer than 90 of the lost
treatments still on (observed 0–67). Partial returns on December 4 are
kept separate. The December 4–12 T11 restored group has over 200 back.
The separate 290-tag host on December 10 played different victory settings.
T12 played against modified rivals. Neither enters these tables.

For the same leader **and** Religious setting, weighting each shared group
by `n_before * n_after / (n_before + n_after)`, Science went from 44.85
to 42.27 technologies at t150 (54 and 24 readings in 16 shared groups).
The later cut-to-T11 comparison has different common support and moves
only from 43.57 to 43.89 (27 and 39 readings). Culture at t150 went from
120.7 to 91.4 per turn in the first comparison (21 and 33 readings in
13 shared groups). Maps, rivals, code and the days played also changed.

The earlier Culture wins were scarce. There were zero in 334 Deity games
on November 6–15, including longer clocks, then four in 117 from November
16 through T7 before, allowing all victory settings. Two came as Pericles,
one as Lady Six Sky and one as Peter. In the four wins the first observed
Cold War was t135–143 and the first concert t144–151. The winners averaged
51 concerts. All 28 T11 Culture games in the table above already carried
the three missing Culture policies. Only 20 reached Cold War, averaging
t155 among those that did. A rival took Science in 23 of the 28 games.
These timings suggest measuring the unlock and the first concert separately.

## What the randomized screens can tell us

The 21 clean standard batches started after #5994 through the control
revision have disjoint seed windows, 66,422 games and 398,532 seats.
Each is six-player Prince self-play, each seat with its own random genome.
Pool each gene's within-batch win difference in percentage points using
inverse squared `win_se_pp` weights. The screen clusters errors by game.
This measures winning by any route, averaged across targets and backgrounds.
Versions of the same family compete for one slot.

Across the union of both default cuts and both live differences (292 names),
six positive and ten negative estimates pass a 5% Benjamini–Hochberg
screen on two-sided normal tests. **All six positive policies already run**
on both seats. They are `builders-cover-the-worked-backlog`,
`builders-improve-the-worked-for-production`, `scout-first-opening`,
`deterrence-trusts-a-friend`, `naval-recon-2` and `strategic-wonders`.
The strongest three by absolute z also pass a Bonferroni correction among
the positive estimates when testing all 292 names.

Among the missing tags the only discovery is the Great Person card policy,
−0.70 points (SE 0.14, adjusted difference −0.65). It still warrants a
direct Culture test. `science-opening-band` illustrates the need to read
the implementation. Its +0.34 points (z 2.51) come from a compatibility
switch whose field is no longer read by the decision logic.
