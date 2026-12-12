# Science and Culture after the November gene cuts

## Which switches actually changed?

The control is main at `342f7659d859f774d910b0930709efd7103586d5`, the build
at the start of this investigation. A **live arm** here uses the deployment
defaults, the checked-in host list and the additions for the assigned lane.
The command-line decider resolves them together. A reported tag can still
have no work to do in a particular game.

Three changes stand out. The November 12 review (#5234, `fa29ddc336`,
merged November 13 at 07:19 UTC) reduced the default genome from 288 to 220.
The November 28 host change shortened the force list. Then #5994
(`28d24b3ee1`, November 28 at 02:44 UTC) cut the defaults from 267 to 199.
Only two names occur in both sets of 68. #6501 released six holds. A release
makes a tag eligible for selection again. It does not switch the tag on.

**The first review barely touched the live seats.** Among November 4–21
Deity games with a recorded genome, every one of the 480 before November 13
and 331 after the merge still reported the same 67 of those 68 names. Before,
none needed a force. After, the host forced 62–67 per game. The remaining
name, `strategic-wonders`, is a production switch outside this list. The
earlier November 9 tournament rotation (#4805) did change live arms. Of its
55 demotions, 54 were reported on November 4–8 and 23–24 on November 13–21.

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
* Restoring all 14 or 19 missing live treatments drops
  `capture-go-or-stand-down-2` and `city-campaign-3` from both reports.
  Culture lost three lane-specific tags that the Science pair misses,
  `culture-deck-seats-the-great-person-cards`, `culture-denial-heist`
  and `culture-seat-monuments-2`. The host already forces the original
  Monument policy. A normal lane addition cannot replace that version.

### Check the flags after the last setter runs

In a separate diagnostic build, read back the booleans after constructing
each seat, applying the ledger, re-applying the explicitly requested versions
in order and then withholding the requested exclusions. Ten reported tags
per seat had their principal field off. Four are in the November study.

| Reported on, field off | Version with the field on |
|---|---|
| `builder-before-the-army-2` | `builder-before-the-army-3` |
| `declaration-needs-the-edge` | `declaration-needs-the-edge-2` |
| `denial-spies-fill-every-slot-2` | `denial-spies-fill-every-slot-3` |
| `policy-deck-hysteresis` | `policy-deck-hysteresis-2` |

Two of the four are in each live difference. This leaves **218/234
Science** and **219/240 Culture** with the exact named field on. Across
the 292-name union the corresponding counts are 267 and 266, including
production. These are initial switch states. The game can still use a
shared branch, a higher-priority version or a separate condition for a
specific seat. For example, forcing the first `science-victory-drive`
can take version two out of the report while leaving its field on.

Keep the ordered force and withhold files. The hash printed by
`science_race` covers sorted reported names. The `full` test below asks
for all missing live names. `laneFields` also covers both default cuts,
asks for each missing field and explicitly removes its siblings. That
changes 20 fields on and 12 off in Science, 25 on and 13 off in Culture.
Some siblings also belonged to the cuts. This is a version swap on top of
restoration. All three historical lists run on the same December game code.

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
16 through T7 before, allowing all victory settings. The ledger counts
concessions. Excluding those, these figures are 0/330 and 4/85. There are
no concessions in the two tables above. Two of the wins came as Pericles,
one as Lady Six Sky and one as Peter. In the four wins the first observed
Cold War was t135–143 and the first concert t144–151. The winners averaged
51 concerts. All 28 T11 Culture games in the table above already carried
the three missing Culture policies. Only 20 reached Cold War, averaging
t155 among those that did. A rival took Science in 23 of the 28 games.
These timings suggest measuring the unlock and the first concert separately.

### Where did the time go?

For the same three cohorts, use the first state of each recorded turn.
Keep the last segment's reading when a save resumes on an earlier turn.
The summary marks above can differ slightly from these frames. A missed
deadline includes games lost before it.

| Science | Education by t90 | Chemistry by t125 | First Lab by t140 | Radio before Chemistry, both known | Median turns from Chemistry to Rocketry, both known |
|---|---:|---:|---:|---:|---:|
| T7 before | 72/93 | 25/93 | 37/93 | 3/71 | 19 (67) |
| T7 cut | 32/39 | 4/39 | 6/39 | 16/27 | 8 (27) |
| T11 restored | 76/83 | 6/83 | 16/83 | 68/69 | 4 (67) |

The first Library actually arrived earlier, averaging t70, t65 and t57
among games reaching one. Chemistry came later. Of the 39 cut games, 18
lost both `chemistry-before-the-rocket` and `research-building-catchup-3`.
None had a Lab by t140. The other 21 supplied all six early Labs.
But **every** T11 Science game above had both policies back. They also
all had `rocketry-before-the-landing`, absent in both T7 groups. The six
T11 winners also took Radio first. The order alone cannot identify a win.

All 83 T11 games precede the correction to the urgent Rocketry path
(#7007, `e59bcea468`). It keeps Chemistry on that path after
Industrialization if the Science seat already wants it as the next
Campus unlock. Our control and challengers all include that change.
That PR's 192 fresh proxy maps gained 6.86 Science at t150 among 189
pairs but went from 24 wins to 23. This is a reason to count wins
separately from improvements to research.

In Culture the four earlier winners first played a concert at t146.8 on
average. The 20 T11 concert players averaged t162.8. Of the 16-turn gap,
14.3 turns preceded the Cold War unlock. The winners had 16.5 observed
bands per game against 8.3, played 3.52 concerts per performing band
against 2.67 and scored 5,602 Tourism per concert against 3,471. These
ratios pool performances. Selecting winners also selects for lucky shows,
survival and time to tour. It cannot put a value on any one policy.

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

As a second check, compare 101 default genome snapshots from October 9
through December 11. This yields 305 distinct demotions including
version changes. Of the six positive findings in this wider test, just
one exact name is absent, `naval-recon`. Its +0.93 points (SE 0.15) and
the active `naval-recon-2`'s +0.85 (SE 0.23) both compare a version
with a mixture of other versions and no policy. These estimates cannot
resolve which version is better head to head.

**A separate tournament** (#7048, build `82055fde3b`) supplied 8,769 more
games on disjoint seeds. Leave these out of the rankings. Five of the
six positive results and nine of the ten negative results had the same
sign. The exceptions were `strategic-wonders` (−0.01) and
`open-city-is-the-objective` (+0.48). The Great Person card policy
scored −1.22 points (SE 0.37) and the original `naval-recon` scored
+0.86 (SE 0.33). Directions alone are a weak check. This batch rotated
the enabled victories and the same families still competed for seats.

The November 9 rotation merits a separate test. It removed
`culture-cold-war-window`, which changes the civic order, and
`lane-culture-spending`. Two more removals have strong evidence of
faster research at t150 but small effects on its scale. In the original
21 batches `chase-every-boost` added 0.194 technologies (SE 0.017)
with −0.45 points on wins (SE 0.18). `city-target-meets-the-map`
added 0.092 technologies (SE 0.013) with +0.17 points (SE 0.14).
These are all-seat averages.

### Which victories ended the tournaments?

| Standard six-seat batches | Games | Science ended game | Culture ended game |
|---|---:|---:|---:|
| Before #5994, batches starting November 19 onward | 19,682 | 45.3% | 23.0% |
| After #5994, before #6574 | 6,153 | 38.7% | 26.8% |
| First-contact rule (#6574) | 2,007 | 44.7% | 18.8% |
| Also count Inspirations for defense (#6608) | 52,495 | 48.2% | 12.0% |
| Rotating enabled victories | 5,767 | 65.6% | 17.4% |

Each game has six CIVVIS seats. A lower Culture share can coincide
with the same chance of winning across all paths for a particular seat.
The last row also changes the available ways to win. The sharp fall in
Culture came **after** an initial increase following the cut. #6574
stopped awarding passive Tourism for turns before contact. #6608 added
Inspiration progress to lifetime Culture, which increases domestic
tourists. Other game and AI changes landed in the same period.

## How to test a return

Keep three questions separate. A ledger change can leave the decider
unchanged. A decider change can leave a particular game's orders unchanged.
A changed game can end earlier and still be a loss.

### Paired maps

Use `science_race` at the benchmark's six-player Deity settings, with
both Diplomatic and Religious off. Seat 0 plays its assigned victory
without the AI handicap and moves first. The five rivals are the
[calibrated stand-ins](2026-11-28-science-race.md). They have the
handicap, a 62-tech floor for space and 175% space project costs.
Their city counts differ from Firaxis. Pair map, civilizations, seat,
rivals and code. Count the first actual winner, by assigned route and
by any route. Retain early eliminations.

* **Science** continues after a rival wins to measure the flight. Cap
  landings at t251, assigning 251 to unfinished and eliminated seats.
  A landing after the first result earns no win. Remaining-turn logic
  changes during play-on.
* **Culture** stops at the first result. Measure visitors as a percentage
  of the target at that point, which can change with the rival or end
  turn. Also count Cold War by t145 and targeted Tourism by t155 in all
  games. The latter includes concert spillover. The observer samples
  the start of a world turn, so it can miss a final-turn performance.
* Fixed-turn means compare pairs still alive with a mark on both sides,
  at or before the decision. These estimates condition on survival.
  First-result wins and deadline counts keep the entire denominator.

| Purpose | First seed | Maps per list | Comparison |
|---|---:|---:|---|
| Historical | 121280000 | 48 | Before, host cut, both cuts on identical game code |
| Early diagnostic | 121285000 | 24 | Stop after observing t125 with the original t250 horizon |
| Discovery | 121288000 | 48 | Each challenger against the same starting live list |
| Independent check | 121300000 | Chosen before the run | One leading challenger per supported lane against its own control |

The registration used two-sided exact McNemar tests of first **assigned**
wins for the independent check, with a threshold of 0.025 per lane. A gain
is a map the challenger alone won by the assigned route. A loss is the
reverse. Inspect any-route wins and survival for harm. Discovery maps,
other outcomes and later scenario checks are exploratory. Secondary
continuous intervals use the paired mean ±1.96 standard errors. The
binary difference intervals bound each discordant probability separately
with a 97.5% Clopper–Pearson interval and combine the extremes. This is
conservative even if no pair changed winners.

Two checks link these experiments. On five maps per lane the original
release and the instrumented release agreed on every original JSON field
except elapsed seconds. On two maps per historical list and lane, the
initial diagnostic build and the release agreed on every shared gameplay
field. The historical rows predate first-turn milestones and survival
at the first result. Do not use end-of-play-on survival in their place.

### What each list asks

| Label | Change to the starting live seat |
|---|---|
| `full` | Return the 14 Science or 19 Culture names still absent after the live cuts |
| `firstReview`, `defaults` | Return the remaining two or eight names from that November default change |
| `rotation` | Seat the 27 missing November 9 fields and remove five siblings |
| `laneFields` | Return missing fields from both November default cuts and this lane's live difference, replacing siblings |
| `quietFields` | Restore the four overridden fields in the study |
| `positiveFields` | Keep eight missing fields with positive raw and adjusted estimates and raw z above 0.5 |
| `withdraw` | Remove the recovered live names from the current seat |
| `support` | Withhold the five positive discoveries the live force list can control |
| `risk` | Withhold eight active negative discoveries, leaving the Campus policy in place |

These are interventions on the present code. Replaying a historical list
does not restore that month's game engine. A bundle can switch off siblings
or expose fallbacks. For example, `full` clears the fields for
`age-closer-2` and `city-campaign-3`. `withdraw` turns off 217 or 218
fields and turns four others on. See the ordered inputs and field changes
in the evidence for the exact resulting seats.

### Separate player strength from the share of games ending in Culture

Two additional experiments use six random Prince seats and all victory
types. Keep the control's civilizations and targets on every map. Count
each ending once. A game that switches from Culture to Science tells us
which path won. It can leave the winning seat unchanged.

1. Vary **only the scoring rules** on identical seat genomes. Compare
   backfilled Tourism without Inspiration credit, contact-gated Tourism
   without credit, and current rules. The tests change these two mechanisms
   in the December engine. They do not reconstruct any complete older
   engine. Use all 192 maps from seed 121810000. The diagnostic switches
   live in an offline patch in the evidence.
2. On current rules, compare **the probabilities of drawing a policy**.
   Start with the 311 deployment defaults. Add missing families from #5994
   alone or both reviews. Move 64 or 106 independent policy or family
   probabilities from 25% to 75%, across all six seats. Keep the five
   low-frequency cost caps. This tests a tournament returning to those
   defaults. It cannot measure a single restored player against five
   unchanged opponents.

For the second experiment, keep the current version in every already-on
family. Where two absent versions qualify, choose the one with the higher
win estimate from the 21 batches. This can select different versions
for the two interventions. A naive union of lists failed a three-map
check. Some unpriced families changed their preferred version and
displaced existing selections. Exclude those maps from the probability
comparisons. Use 189 further maps, nine blocks of 21 starting at 121810003.

Hold every original on-bit fixed. For a newly selected family, assign its
additional probability to each version in proportion to the increase in
that version's marginal probability. Use the original draw to do this
without advancing the random stream for any unrelated family. Check the
result one seat at a time.
