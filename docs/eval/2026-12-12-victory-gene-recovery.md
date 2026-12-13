# Science and Culture after the November gene cuts

## Decision

**Keep the current lists.** Restoring every missing November host
policy produced four more Science wins and 29 fewer Culture wins
on 2,560 paired maps per lane. Neither of the two individual changes
cleared the win threshold set before opening those results. Leave
the existing Holy Site policy on. The most promising further test
is to **withhold** one already restored Campus priority in Science
alone. No live settings change with this study.

| Question | Finding |
|---|---|
| Did Science regress? | The [rated win rate](#the-science-drop-across-difficulties) fell from 16.49% to 7.48%. At Emperor or harder it was 7.69% and 7.48%. Losing the Prince and King assignments explains the apparent fall. Recent Deity finishes are still poor. |
| Why are fewer games ending in Culture? | In [self-play](#how-much-of-the-drop-can-scoring-reproduce), changing only contact and Inspiration accounting took Culture endings from 58 to 32 on 192 fixed maps. Removing a further automatic Tourism payment took that to 27. [Live wins](#what-happened-against-firaxis) are too rare to identify a change of similar origin. |
| Which cut matters? | The first review left 67 of 68 names playing. Of the later host losses, only 14 of 231 Science and 19 of 237 Culture fields were still absent at [integration](#which-fields-are-still-missing). Some older versions would displace newer ones. |
| What can still help? | [Withholding the Campus priority](#independent-results) freed early Production, improved survival and saved 4.91 turns. The Cold War policy improved visitor progress. Both left substantial uncertainty about wins. The [live Science flights](#the-december-losing-streak) also point to reaching Offworld Mission with time and resources for acceleration. |

The [evidence archive](2026-12-12-victory-gene-recovery.evidence.tar.xz)
includes the protocols, inputs, projections, code and replay instructions.
The analysis below uses six-player Deity simulations for the policy tests
and reports actual Firaxis games separately. Start with the
[independent results](#independent-results) or
[repeat the analysis](#repeat-the-analysis).

## Which switches actually changed?

The starting control is main at `342f7659d859f774d910b0930709efd7103586d5`, the build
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
other 45 records in the window lack a genome. The earlier November 9
tournament rotation (#4805) did change live arms. Of its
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
210 losses. Every dropped name is still registered. All 18 Science names
singled out in the November study have their fields on in the starting
Science seat. On the control the Science seat reports 876 treatments
and Culture 872.

The default list changed again during the experiment. After #7048,
main at `d1c22dd1de` had 328 deployment defaults, up from 311.
The live lists reported 882 and 878 names. Each added eight fields and
lost two, including the return of the original Science victory drive in
place of version two. The count of recovered fields in each November
live difference stayed the same.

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

### Which fields are still missing?

Repeat the readback at `52c42b5353`, including #7083. This revision
has 350 defaults and reports 881 Science and 877 Culture treatments.
Every reported field is on in these two starting seats. Both also
use five production fields. Counting the fields themselves, each
seat gained 17 and lost two since the start of the investigation.
One gain, `settler-brake-counts-the-wanderer`, restores a missing
November policy. `every-pad-holds-its-queue` also returned on both
seats through defaults during the study.

Reconstruct each of the two historical seats on each build and
compare their **field states** after applying all overrides. All three
builds in the table give the same set of losses in each lane.

| Lane | Names missing from the post-cut header | Fields actually lost in both reconstructions | Back at `342f7659d8` | Back at `52c42b5353` | Back at `6de84ad3c1` | Still absent at `6de84ad3c1` |
|---|---:|---:|---:|---:|---:|---:|---:|
| Science | 234 | 231 | 216 | 217 | 216 | 15 |
| Culture | 240 | 237 | 217 | 218 | 217 | 20 |

The denominator changed for three reasons. In both reconstructions
`age-closer` and `builder-before-the-army-3` were already off in
the earlier seat. `commercial-hub-and-traders` stayed on in both.
These are replays of the historical lists. The original logs alone
cannot recover every field of the running programs.

This matters for the direct tests at `52c42b5353`.

* **Repeat the original request** (`full`). One requested policy is
  now on and the return of `industry-before-the-army-2` clears the
  newer version three. The change enables 13 fields on Science and
  18 on Culture. Each list clears three fields.
* **Restore the actual missing switches** (`resolved`). Leave
  `age-closer` alone. Recover `declaration-needs-the-edge` and
  `denial-spies-fill-every-slot-2` too. This adds 14 and 19 fields
  and drops `city-campaign-3`, `denial-spies-fill-every-slot-3` and
  `industry-before-the-army-3`. All the originally lost fields
  are then on.

The order matters even with the same names. In the historical
Science list the second declaration rule is set first, then
the original. Both end up on. With those setters reversed, only
the second remains. The [comparison tool](../../tools/victory_gene_recovery.py)
preserves the historical order for this case. By default it checks
that the two historical headers can be reproduced exactly. With
`plan --resolve-current` it reports every difference and uses the
new build's resolution. On this revision comparing headers alone
gives one extra apparent loss per lane, the Commercial Hub policy.
The separate field probe checks both sides.

The deployment has continued to change. By `474d46bbe2`, #7170 had
added `doomed-capture-reads-the-host` and #7177 had replaced the
original `pass-picket` with version two in the shared force list.
The original was among the losses in both November host cuts. The
direct version-two advantage on any win was +0.40 points (SE 0.24)
in the first 21 screens and +0.01 (SE 0.39) in the next three.
This gives little reason to return to the original. Keep the pinned
versions when repeating a comparison. A new plan created against
today's deployment can answer a different question.

The primary comparison uses `6de84ad3c1` (#7189). It includes both host
changes above and `retainers-leads-an-amenity-crisis`. It still has 350
defaults. The Science and Culture controls now report 883 and 879
treatments, with the same five extra production fields. The resolved
lists therefore return **15 and 20** missing fields. The additional
change in each lane is the swap from `pass-picket-2` to `pass-picket`.
The individual challengers change the same fields on both builds.

At `b85bbe9d4c`, the standard-mode check has 354 defaults. The two
controls report 887 and 883 treatments, with 892 and 888 fields on.
Each added five fields and lost one relative to the primary control.
One addition is `declaration-needs-the-edge`. Both versions are now on.
This brings the number of missing fields back down to **14 and 19**.
The list differs from the earlier 14 and 19 by one substitution.
The two single changes still switch exactly one field apiece.

A final check of the integrated tool uses `a32eef8559` with the
observer from this change. The deployment list has 365 defaults.
The Science and Culture seats start with 895 and 891 fields on.
They still lack 14 of 231 and 19 of 237 lost fields. The planned
Science removal and Culture return still change exactly one field
each. This check verifies what the switches would do at seat setup.
The paired win estimates belong to the earlier builds in the table
of experiments.

### Which rules actually left the code?

Reading all 893 revisions of the gene registry on the first-parent
path to `52c42b5353` finds 70 names that disappeared. None is back
under that exact name. The last disappearance was `requisitions` on
September 14 UTC (#3258). This makes a November change in the
deployment lists a separate question from deleting code. The older
[removal table](../GENE_RANKING_EVIDENCE.md#removed-from-the-code)
lists 64 names, including 18 gone before this registry and omitting
24 other removals. The two sources cover **88 distinct names**.

Three old ideas warrant a direct check on the newer build. In the
screens named by the removal table, only `suzerain-cards` gained
more than 1.96 standard errors on wins (+0.84 percentage points,
SE 0.36). That evidence is weak after searching 64 names. The
four-card rule moves Raj, Wisselbanken, Collective Activism and
International Space Agency to the end of the desired list while
the player has no suzerainties. It can also add a card to the list.

Two more directly target the reported problems. The last *listed*
screen gave small positive estimates for `research-grants-first`
and `culture-coverage` (+0.10 and +0.01 points). The ledgers
immediately before #2426 and #2471 had both off with negative
estimates (−0.18 and −0.15). These are different readings.

* The original Research Grants rule increased a Campus project's
  value by a quarter when the city already had a Campus building
  with no further dependent Campus building.
* The older Theater rule continued to pay for Theaters once half
  the cities had one. It added up to 240 points towards a missing
  Theater in a city with another specialty district, tapering near
  the turn limit.

A separate diagnostic build adapts these three rules at the
corresponding scoring sites, retaining later priorities and vetoes.
Test one rule per seat on the same 128 maps as the direct return
checks. Only the designated seat gets the rule. None competes for
the independent test. Even a useful rule here would predate the
November slowdown by months.

## What the recent win rate measures

Use the dashboard definitions from #6986 (`8de8568736`) on the same
ledger as the rest of the study. The newest rated start was December
12 at 06:01 UTC. Separate the 2, 7 and 30 day windows into disjoint
intervals. Use all 872 rated six-player games, starting November 22.
All 75 Science wins and the single Culture win came on seats assigned
to the corresponding lane.

### The Science drop across difficulties

| Science assignment | Before the last week | Last seven days |
|---|---:|---:|
| Prince | 23/35 | No starts |
| King | 17/41 | No starts |
| Emperor | 18/54 | 3/14 |
| Immortal | 5/42 | 2/18 |
| Deity | 1/216 | 6/115 |
| Emperor and up | 24/312 (7.69%) | 11/147 (7.48%) |
| All levels | 64/388 (16.49%) | 11/147 (7.48%) |

**The easiest two levels supplied 40 of the earlier wins.** Applying
the earlier overall rate to the 147 recent assignments predicts 24.25
wins. Applying the earlier rate at each difficulty to the actual
14, 18 and 115 starts predicts **7.34**. The observed count is 11.
The changing mix can account for the entire apparent drop. This
doesn't establish that play improved on Deity or held up on Emperor.

Stratifying further by the three Diplomatic and Religious settings
leaves 128 recent assignments with earlier comparisons. Those cells
predict 3.10 wins and saw seven. The other 19 were Emperor and
Immortal games with both paths disabled. **Culture** went from
1/104 to 0/51 across levels. Just 28 of those 51 starts have a
matching earlier difficulty and victory setting. Many earlier cells
have zero or one win. Treat the reweighting as a check on the
denominator, without assuming comparable opponents or skill over time.

**How surprising is the drop?** Keep the total wins in both periods
fixed. If all assignments were interchangeable, the middle 95% of
allocations would put 14–28 Science wins in the recent week. Keep
each difficulty's total fixed instead and that range becomes **5–13**,
covering the 11 we saw. Match on victory settings too and the range is
1–8 for the 128 comparable starts, covering the seven wins. For Culture
the only win in a comparable group came among 102 earlier and 24 later
Deity starts with both paths off. The chance of zero recent wins under
that allocation is 102/126, or 81%. These exact counts illustrate the
effect of the mix. Live assignments and opponents can still change
within a group.

### Within Deity

All three Diplomatic and Religious settings count. Wins in each of
the last two columns require both the assignment and its victory.

| Period before newest start | All wins | Diplomatic wins | Science | Culture |
|---|---:|---:|---:|---:|
| Most recent 48 hours | 4/64 | 4 | 0/26 | 0/32 |
| Previous five days | 26/125 | 19 | 6/89 | 0/15 |
| Earlier games in 30 days | 42/396 | 29 | 1/216 | 1/102 |

The share of assignments going to Culture rose from 15/125 to **32/64**.
All 22 Culture assignments with Diplomatic enabled fell in those last
48 hours. In the seven days, Science seats won 25/115 by any route, 19
of them Diplomatic. Five of the six Science victories came with
Diplomatic off and Religious on, the sixth with both off.

This gives 30/189 in the rolling week. Running
`python3 tools/live_status.py --ref 7d682d80dc --no-genes` gives 33/200
on Deity, including 26 Diplomatic and five Science victories. That
report uses calendar dates starting December 6 and its own setup filter.
The dashboard restricts to rated tournaments, reads the opponents and
victory settings, and counts back 168 hours from the latest start.
The next comparison fixes more of the game settings.

**A later live check still shows a weak finish.** At ledger
`2583244390451581d663b11738a0a72259de2a89` through December 13 at
04:29 UTC, `tools/live_status.py --no-genes --victory-settings` with
that `--ref` reports 20/158 on Deity from December 7. Fourteen of
the 15 victories in 93 Science assignments were Diplomatic. With
Diplomatic off, Science had one win in 64 and Culture had none in
20. Culture also lost all 22 with Diplomatic enabled. All 158
settings were available. The window lost a full day when UTC rolled
over. These counts overlap the earlier check and give no estimate of
a treatment effect.

## What happened against Firaxis

Ledger `7d682d80dcabce28d395ad43c11832cada64c123`, one finished game
per `live_status.games` key. The broad check covers 1,389 six-player
Deity games on Continents with these targets, from November 4 up to the
December 12 snapshot. Of these, 1,344 have a summary. Keep Small,
nine city-states, Online, 250 turns, no rival mods, assigned victory
enabled and Diplomatic off. The resulting 466 games have 466 different
map seeds. Wins in this study count the assigned victory.

| All matching settings, including both Religious settings | November | December to date |
|---|---:|---:|
| Science | 3/199 | 6/92 |
| Culture | 2/125 | 0/50 |

Dropping concessions changes November to 3/165 and 2/110. December
has none. The 45 missing summaries are all Science losses from
November 4–6. The ledger tree itself lacks their final summaries.
Even if every one qualified, November Science would move from 3/199
(1.51%) to 3/244 (1.23%). December is 6/92 (6.52%). The cutover falls
inside November, so these rates cannot identify the effect of the cut.

The Culture drought is real in this sample but small counts leave a
wide range of plausible rates. With 0/50, a two-sided exact binomial
95% interval extends to 7.1% under independent games with a stable
win probability. November's 1.6% lies comfortably inside it.

For the narrower comparisons below, restrict to the specified periods
and hosts. In Culture also require Religious off. The fixed-turn
columns use games with a reading at that turn. The denominators after
the means matter because losses can end a game before the mark.

| Science | Wins | Lost to Science | Population t100 | Science t100 | Techs t150 | At least 45 techs by t150, all games |
|---|---:|---:|---:|---:|---:|---:|
| T7 before | 0/93 | 71 | 45.3 (86) | 72.9 (86) | 44.3 (82) | 41/93 |
| T7 cut | 0/39 | 31 | 40.7 (35) | 62.5 (35) | 41.8 (35) | 11/39 |
| T11 restored | 6/83 | 62 | 46.1 (80) | 75.9 (80) | 43.8 (75) | 27/83 |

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

For fixed turns, take the first board **on that turn** from the last
segment that played it. Checks covered 606 openings from the 330 games.
Some final segment summaries use the first board
*at or after* the requested turn. Six Science games restarted
after t150. Five overstated technology counts, once by 17. For example, the December
8 game that finished two light-years short had 62 technologies at t150
and 70 on resuming at t168. The exact openings also recover ten missing
Science readings at t100. The t150 means from summaries alone would have
been 44.5, 41.9 and 44.1 in order. The counts reaching 45 are unchanged.

For the same leader **and** Religious setting, weighting each shared group
by `n_before * n_after / (n_before + n_after)`, Science went from 44.85
to 42.20 technologies at t150 (54 and 24 readings in 16 shared groups).
The later cut-to-T11 comparison has different common support and moves
only from 43.53 to 43.86 (27 and 39 readings). Culture at t150 went from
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

### How far did the concerts get us?

Older boards omitted the visitor target. On boards showing domestic
tourist counts for all five rivals, take the highest count plus one,
as the controller does for separate teams. It agrees with the reported
target on 19/19 t150 readings, 20/20 at t170 and 22/22 last readings
with both. One final board showing only three rivals would have implied
107 against the reported 119. Leave such boards out.

| First board at t170 | Games used | Concerts before t170 | Tourism per turn | Visitors | Target | Mean progress |
|---|---:|---:|---:|---:|---:|---:|
| T7 before | 21/28 | 6.8 | 118.1 | 28.8 | 421.5 | 7.3% |
| T7 cut | 42/59 | 4.0 | 92.7 | 18.2 | 428.2 | 4.7% |
| T11 restored | 23/28 | 5.8 | 80.7 | 26.8 | 395.4 | 7.0% |
| Earlier winners, for scale | 3/4 | 27.0 | 329.3 | 119.7 | 308.3 | 38.7% |

The winner row overlaps T7 before. The fourth game had already won.
Progress averages the ratios game by game. Among games with coverage,
the mean visitor count largely recovered. The t170 target did not get
harder. Tourism per turn remained low. Even the seven T11 games
that started concerts by t155 averaged only 28.6 shows and 129.7 visitors
on the last recorded turn, against a mean target of 484. Final boards
can precede the actions that win. Only the ledger decides a win.

### A live comparison within the restored period

The T11 label hides a second comparison. In these 111 games, 43 forced
names moved together and **36 reported names** have exactly the same
on/off pattern. Use `city-target-meets-the-map` to identify the group.
All 53 seats in the larger group shared 42 reported policies present on
at most six of the other 58 seats. Of those 58, 52 had none of the 42
and six had six each. The starting control has six. This lets us test both
completing the group (`ranked`) and removing the remainder (`noRanked`).
The former adds 36 fields and also clears `opportunistic-war` in favor
of its second version.

| Within T11 | Group off | Group on |
|---|---:|---:|
| Science wins, all | 3/41 | 3/42 |
| Science t100, within date and settings | 87.4 (34) | 68.7 (38) |
| Technologies t150, same comparison | 45.5 (34) | 43.1 (33) |
| Culture wins, all | 0/17 | 0/11 |
| Concerts per game, within date and settings | 21.2 (15) | 3.0 (11) |

Use the weighting in `tools/live_factor_ab.py` on the same day, lane and
victory settings, initially allowing a single game on each side. The
weights use the whole stratum, the means use the available readings.
At the tool's usual minimum of three per side, the Science t100 gap is
still −18.3 in four strata. Culture falls to a single stratum of 12
games. The 42 policies include several never in the November cuts.
These comparisons cannot separate any one member or other changes to
the same live seats.

### The short deployment on December 10

There was a more recent loss of policies on one host. **21 of the 22**
recent rated Culture assignments with all victory types open came from
a machine using the repository's old 290-name force list. Another game
on the same setup had Diplomatic off. All 22 summaries match that file
at `96832a2414` in order. All reported the same 469 treatments, with
only 96 of the 240 November losses back. The games had no deal sessions
in their final summaries. #6922 updated both the list and the host
settings. The final Culture seat in the sample forced 726 names.

| Culture | Short list, 22 games | Restored, both victories off, 28 games |
|---|---:|---:|
| Eliminations | 9 | 4 |
| Population at t100 | 32.1 (21) | 37.0 (27) |
| Culture at t100 | 35.4 (21) | 50.0 (27) |
| Faith per turn at t150 | 41.1 (18) | 61.7 (24) |
| Cold War by t145 | 1 | 5 |
| Concert by t155 | 2 | 7 |
| Concerts per game | 5.3 | 13.3 |
| Culture victories | 0 | 0 |

The shorter list left out both newer Cold War priorities. It also
differed in hundreds of other fields. Fifteen of the 22 games have
multiple segments. The rival settings, host, negotiations and time
period all limit a direct comparison.

For an isolated check, replay both the short and current lists on the
discovery maps in Culture with all victories available as well as with
Diplomatic and Religious off. Within the all-open setup, also restore
just the 123 fields missing from the 219 recovered November policies.
This clears one sibling, `siege-is-progress-2`. Leave the other
differences alone. In Science, check the control on the same seeds
with Religious enabled and with both enabled. These five extra lists
test the effects of the settings and the recent deployment. None
enters the selection of a challenger.

#### Restoring the November policies to the 290-name host

On 48 paired maps with every victory available, reinstating just the
missing 123 fields increased the number reaching Cold War early. The
lead in civics left little trace in visitor progress. Compare the
same short list with the full starting deployment and Faith stands
out. The two estimates in each column share their short-list control.

| All victories available | Short | Short with the 123 | Starting deployment |
|---|---:|---:|---:|
| Cold War by t145 | 8 | 19 | 16 |
| Targeted Tourism by t155 | 7 | 11 | 22 |
| Faith per turn at t150, change from short | — | −1.39 | +37.68 |
| Visitor progress at decision, change in points | — | +0.40 | +9.96 |
| Wins by Culture | 1 | 0 | 3 |
| Alive at decision | 47 | 44 | 47 |

The visitor change compared with the short list was −5.2 to
+6.0 points for the partial return and +2.8 to +17.2 for deployment
(paired 95% intervals). The target can change across arms.
Three fields missing even after the partial return affect the
[Culture Faith economy](../../src/ai/advanced/culture_faith_sources.rs).
They are `culture-faith-site-per-theater-3`,
`culture-faith-opens-at-the-theaters` and
`culture-faith-braves-the-barbarians`. Test all three on the short
host and on the partial return, just the first on the short host,
and all three withdrawn on the starting deployment. Keep those
checks on the same 48 maps and outside selection.

#### Which policy brought the Faith back?

**Keep the Holy Site policy.** On the short list, just
`culture-faith-site-per-theater-3` recovered the Faith economy and
much of the earlier touring. All three later builds have the three
Faith fields on. Reinstating the November cuts on an old host
would miss this source of Faith.

| All victories available, 48 maps | Faith per turn t150 | Targeted Tourism by t155 | Wins by Culture |
|---|---:|---:|---:|
| Short list | 76.07 | 7 | 1 |
| Short plus Site version three | 127.92 | 18 | 2 |
| Short plus all three | 124.79 | 19 | 2 |
| Short plus November returns | 74.49 | 11 | 0 |
| Short plus November returns and all three | 117.07 | 16 | 2 |
| Starting deployment minus all three | 58.83 | 21 | 1 |
| Starting deployment | 113.73 | 22 | 3 |

The Faith column uses the same 42 maps with a t150 reading in
all seven runs. The other columns use every map. With just the
Site rule on the short list, 14 maps gained early targeted Tourism
and three lost it. Mean visitor progress gained 5.60 points
[+1.40, +9.79] in 48 decisions. Adding the other two policies on
top of that yielded six earlier touring successes and five losses,
with one Culture win gained and one lost. The larger Faith budget
also has a smaller effect on early touring on the full deployment.
Adding all three there gained six early touring successes and lost
five. The biggest increase in wins in any of these direct comparisons
was two gains with no losses (p = 0.50).

### The December losing streak

Monthly rates hide a real run without a win. Among the same 83 T11
Science games, all six wins came by December 7. On the 40 maps since,
a rival won by Science 35 times. The median ending turn for those
rival wins moved only from 188 to 189.

| T11 Science | Through December 7 | From December 8 |
|---|---:|---:|
| Religious enabled | 5/25 | 0/8 |
| Religious disabled | 1/18 | 0/32 |
| Mean reported policies back out of 234 | 220.02 | 219.65 |
| Technology count at t150 | 44.38 (37) | 43.18 (38) |
| Four launches completed | 8/43 | 8/40 |

The settings mix changed sharply. If we held this date split fixed
and allocated the six wins uniformly across the games, the chance
that all six fell in the earlier group would be 1.6%. Hold the wins
in each Religious setting fixed too and that chance becomes 8.1%.
Most winners have few later games with the same leader and settings.
The date follows the last win, so neither figure is a test for a
change in performance. All 797 policies common to the six winners
still appeared on at least one of the 40 later rosters.

**What changed after getting into space?** The eight earlier expeditions
launched on average at t181.0 and the eight later ones at t183.4. Six of
the first eight accelerated beyond one light-year per turn. All six won.
None of the later eight accelerated. Four never reached Offworld Mission,
the technology for stations. Three first showed it on the final board
or one turn earlier. In those seven games the earlier need was to reach
that technology with time to use it.

The exception is `civvis-t11-20261208T163606Z`. The first observed
expedition was ours at t155, the first visible rival's at t169. We had
Offworld Mission at t161, but the final t177 board showed 23 of 25
light-years at a speed of one against a rival speed of eight. In one
Spaceport city the reported power requirement rose from nine to 44,
while the city stayed short of power. The fleet already had the hidden
research goal policy on all 83 seats. It had
`every-pad-holds-its-queue` on none. The new comparison tests whether
protecting additional Spaceports would still help.

### Could a restored switch have saved that flight?

At t161 the seat had 11 Aluminum, no income and only the ground station
in the menu. By t162 the first city had paid 208 of 300 Production but
supplied eight Power against nine required. The ground station itself
adds five to the demand. The orbital alternative costs 30 Aluminum up
front on Standard, 15 on Online. Across the flights below, the minimum
stock on any frame offering it was 15. See the shipped
`DLC/Expansion2/Data/Expansion2_Projects.xml` rows 34–35, 78, 102–104,
127–139 and 193–201, and `src/ai/advanced/science_endgame.rs`.

* The actual log shows three requests for Coal, at t163, t167 and t172.
  All three were declined. A rival advertising a resource need not sell.
* Feed the first board of each turn from t161 through t167 back to the
  starting decider, independently resuming each prefix. Every buy, sale
  and station order, including amounts, matched for the live list,
  `full` and `every-pad-holds-its-queue`. Historical orders can differ
  from a resumed December build. These are conditional decisions, with
  no replay of their consequences.

Widen the sample to **all 66** completed expeditions in the broad
Science sample with Online speed, a 250-turn clock, Science enabled and
unmodified rivals, including games with Diplomatic on. All 17 Science
wins showed acceleration. Of 49 losses, nine also accelerated and two
lacked a flight frame. In the whole games there were 81 submitted Coal
requests with no goods offered and no matching sent close in the log.
For Aluminum all 32 requests offered goods and nine closes were sent.
From the launch turn these figures were 19 and zero, six and one. The
goods, sellers and reasons for each request differ. A sent close is
still short of proof the resources changed hands.

Five games had a power deficit, a slow flight and an apparent Aluminum
supplier while the orbital station was missing. Just two also had time
under a simple production estimate to try another station once a
ground station was underway. One already won. The other was this game.
That leaves little evidence for changing trade terms across the fleet.
The eligibility assumptions and per-turn observations are in
`stations.py` and `market/`.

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
faster early research but small effects on its scale. The tournament
field `techs_150` uses the duration of 150 Standard turns, **turn 99
on this Online clock**. It takes the final count if the game ends
earlier. Live and paired-game t150 readings use turn 150. In the original
21 batches `chase-every-boost` added 0.194 technologies (SE 0.017)
with −0.45 points on wins (SE 0.18). `city-target-meets-the-map`
added 0.092 technologies (SE 0.013) with +0.17 points (SE 0.14).
These are all-seat averages.

### Version against version

The family tables separately report head-to-head results and their
game-clustered errors. Compare each missing version with its one active
sibling, or the family-off cell when none is active. Deduplicate shared
comparisons across lanes. The first 21 batches give a direct estimate
for 18 of 19 November contrasts and 53 of 56 in the full search. None
passes the 5% false discovery screen in either set. A tag with no
reported direct comparison stays out of that test.

| Proposed switch | Pooled points (SE) | Separate batch, points (SE) |
|---|---:|---:|
| Naval recon 2 to original | −0.11 (0.25) | +0.32 (0.48) |
| Never an empty queue 2 to 3 | +0.58 (0.22) | +0.63 (0.48) |
| Science victory drive 2 to original | +0.00 (0.14) | +0.43 (0.38) |

Against the family-off group, the original naval policy scored +1.37
points and version two +1.48. There is a reason to keep reconnaissance.
There is little here to pick the original. The queue switch has the
strongest positive version contrast, with adjusted p = 0.20. Version
two responds to a single idle turn and can accept a last-resort civilian
order. Version three waits for a persistent stall. The targeted Science
seat [already has the delayed fallback](../../src/ai/advanced.rs) even
with version three off. For Science the swap takes away the immediate
response. A live bridge can also require every city to select something.

### Did the signals persist with different victory settings?

Pool the three disjoint batches added between the starting and newer
builds (#7048, #7112, #7152). Together they supply **24,173** games,
including the 8,769 in the separate check above. All three predate
the Culture card change. Keep the initial rankings fixed. These tests
are exploratory, including the combinations with the original 66,422.

| Any win, percentage points | Three later batches (SE) | All 24 batches (SE) | Combined adjusted p |
|---|---:|---:|---:|
| Naval recon 2 to original | +0.16 (0.29) | +0.00 (0.19) | 0.999 |
| Queue 2 to 3 | +0.44 (0.29) | +0.53 (0.17) | 0.045 |
| Science victory drive 2 to original | +0.38 (0.23) | +0.10 (0.12) | 0.847 |
| Denial spies 3 to 2 | −0.90 (0.48) | −0.75 (0.25) | 0.045 |
| Settler guard to 2 | −0.39 (0.23) | −0.41 (0.12) | 0.030 |

None of the 53 measured head-to-head comparisons passed the 5%
false discovery screen on the later batches alone. The combined
queue result merits scrutiny, as does the *cost* of replacing Denial
spies 3 when we try to restore every missing field.

Of the 439 comparisons of each tag with the seats lacking that tag,
three passed on the later data. They were
`builders-cover-the-worked-backlog` (+1.29 points, SE 0.22),
`naval-recon` (+0.75, SE 0.20) and the Great Person cards (−0.99,
SE 0.22). In the 8,059 games with both Diplomatic and Religious off,
only the Builder policy passed (+1.68, SE 0.38). It is already on.
No difference in effects between those games and the all-open games
passed the same correction. Victory availability and a seat's own
assignment are separate. The tables give effects across all assigned
lanes within each setting.

### The two finalists in later tournaments

Two more batches with rotating victories supplied 18,804 games on
disjoint seeds. #7187 appeared before the two challengers were
selected. #7230 appeared afterward. Compare the named version with
the whole family off. Use any victory on any assignment and combine
by inverse variance. A negative number favors switching the rule off.

| Rule on versus off, percentage points | #7187, 9,142 games | #7230, 9,662 games | Pooled (SE) |
|---|---:|---:|---:|
| `campus-claims-the-free-slot-2` | −0.54 | −1.17 | −0.87 (0.33) |
| `culture-cold-war-window` | +0.39 | −0.03 | +0.18 (0.26) |

Both batches favor withholding the Campus rule in that population.
The civic window has little support in the second batch. A live
Science seat already has several complementary district policies.
The paired tests below check the marginal effect on the specific
seat with all those policies in place.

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

The average domestic tourist count per seat at the end of a game went
from 101.0 just after the cut to 115.9 with the contact rule and 161.5
with Inspiration credit. Average visiting tourists went from 31.4 to
29.0 to 33.0. These are final positions, affected by game length.

Three later batches report both assigned and winning routes. They span
14,536 games including #7048. When all victories were open, Science seats
won by Science in 709/4,007 cases (17.7%) and Culture seats by Culture
in 679/4,147 (16.4%). With Diplomatic and Religious both off the counts
were 979/4,248 (23.0%) and 845/4,193 (20.2%). These are ratios of seats,
with multiple seats per game. Mixing victory settings changes the
answer even if the policy is unchanged.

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
| Direct restoration at `52c42b5353` | 121290000 | 128 | Original and resolved returns plus the revised Culture card policy, outside selection |
| Earlier build at `52c42b5353` | 121300000 | 288 | First 288 independent seeds, for comparison across builds only |
| Independent check at `6de84ad3c1` | 121300000 | 2,560 | One individual challenger in each lane plus a secondary resolved return in each lane |
| Standard mode at `b85bbe9d4c` | 121300000 | 288 | Repeat the same choices after #7194 on the first 288 maps |

The first update, `52c42b5353`, includes the correction to self-play
turns after the opening volley (#7077), a change to release the wildcard
slot once a blocked Great Person is fully funded (#7117) and the forced
version reporting change (#7083). Discovery predates the funding change.

**Why repeat the same seeds?** Before reading any of the reserved
outcomes, #7189 removed an automatic Tourism payment worth 15% of city
Culture. It had let ordinary civic yield attract visitors even without
a qualifying source. This directly changes the Culture race. Move the
primary comparison to that revision, keep the same 2,560 seeds per lane
and run every control again. On the earlier build, keep the 288 reserved
control maps and test the same candidates there too. The fully resolved
return on each build depends on which fields are still missing. The
difference between builds includes other changes to play and deployment.
Those 288 maps never add independent observations.

A second change, #7194, removed Gold, Tourism and other benefits of
Monopolies and Corporations from standard games. The live games run
without that optional mode. Repeat the first 288 maps on this revision
as a further check on transfer. Keep the original build and threshold
for the primary tests. The later check includes the deployment changes
from #7187. For example, a change in win counts between these two builds
cannot be assigned to Monopoly income alone.

The registration used two-sided exact McNemar tests of first **assigned**
wins for the independent check, with a threshold of 0.025 per lane. A gain
is a map the challenger alone won by the assigned route. A loss is the
reverse. Inspect any-route wins and survival for harm. Discovery maps,
other outcomes and later scenario checks are exploratory. Secondary
continuous intervals use the paired mean ±1.96 standard errors. The
binary difference intervals bound each discordant probability separately
with a 97.5% Clopper–Pearson interval and combine the extremes. This is
conservative even if no pair changed winners.

At a planning value of 10% of maps changing assigned win status,
2,560 pairs have 81.9% power to detect a two-point increase. For 5%
discordance the power is 98.9% and for 15% it is 62.8%. This comes
from enumerating possible discordant counts and the exact rejection
rule before selection. It leaves smaller improvements hard to resolve.

Three checks link these experiments. On five maps per lane the original
release and the instrumented release agreed on every original JSON field
except elapsed seconds. On two maps per historical list and lane, the
initial diagnostic build and the release agreed on every shared gameplay
field. On two early diagnostic maps per lane, every mark through t125
agreed with a full-length run. The historical rows predate milestones and survival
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
| `trimEcon` | Withhold four of those eight, covering the Plaza, expansion and housing |
| `returnCampus`, `returnDeterrence` | Add just the Campus or deterrence policy to `withdraw` |
| `no_`, `swap_` | Withhold specified tags or put the named version in place of its siblings |

These are interventions on the present code. Replaying a historical list
does not restore that month's game engine. A bundle can switch off siblings
or expose fallbacks. For example, `full` clears the fields for
`age-closer-2` and `city-campaign-3`. `withdraw` turns off 217 or 218
fields and turns four others on. See the ordered inputs and field changes
in the evidence for the exact resulting seats.

The two per-lane deployment files have their own history. Since their
creation each has dropped one policy still absent from its starting seat.
Test these separately from the 439 tournament candidates.

* Science dropped `every-pad-holds-its-queue` in #6125. It protects the
  construction of later Spaceports. The original estimate of 0.2 turns
  saved was uncertain. The lane file called for another test after the
  fix for hidden future technologies. The policy appeared in 20 of the
  first 21 tournaments with an estimated +0.33 points on any win (SE 0.14).
* Culture dropped `parity-upgrades-before-it-buys-3` in #6930. The host
  already selected the original, so a lane request normally had no
  effect. Test the actual version substitution.

Two policies get a second check. Only two of the six positive tournament
discoveries were in both host losses. With the recovered group withdrawn,
`naval-recon-2` reverts to an older version, while
`deterrence-trusts-a-friend` has no such fallback. Test that policy and
`campus-claims-the-free-slot-2` individually on both backgrounds. On a
given map compare the seat with the single switch on to the same seat
with it off, then repeat with the rest of the recovered group removed.
The difference between those effects measures how much the value of
returning the switch depends on the other policies.

### Separate player strength from the share of games ending in Culture

Two additional experiments use six random Prince seats and all victory
types. Keep the control's civilizations and targets on every map. Count
each ending once. A game that switches from Culture to Science tells us
which path won. It can leave the winning seat unchanged.

1. Vary **only the scoring rules** on identical seat genomes. Compare
   backfilled Tourism without Inspiration credit, contact-gated Tourism
   without credit, and the rules at `342f7659d8`. The tests vary these mechanisms
   in the December engine. They do not reconstruct any complete older
   engine. Use all 192 maps from seed 121810000. The diagnostic switches
   live in an offline patch in the evidence.
2. On the starting rules, compare **the probabilities of drawing a policy**.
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

Keep every originally selected policy in the second experiment. For
each newly selected family, assign its additional probability to
each version in proportion to the increase in
that version's marginal probability. Use the original draw to do this
without advancing the random stream for any unrelated family. Check the
result one seat at a time.

For a final scoring check, remove only the 15% addition from city
Culture as in #7189. Use the same 192 maps and seat genomes as the
other scoring checks on `342f7659d8`. This isolates a change in how
the simulator counts visitors. No Firaxis result uses that formula.

### How much of the drop can scoring reproduce?

**The simulator changes alone reduced Culture endings from 58 to
32 in 192 games.** All 1,152 seat assignments and all their policy
draws are identical across the four conditions. Each row adds one
scoring change to the preceding row.

| Scoring rules on 192 maps | Culture endings | Culture wins on 158 Culture assignments | Science endings | Science wins on 171 Science assignments |
|---|---:|---:|---:|---:|
| Credit pre-contact turns, omit Inspirations | 58 | 51 | 82 | 35 |
| Require contact | 48 | 44 | 84 | 34 |
| Count Inspirations for domestic tourists | 32 | 31 | 88 | 32 |
| Remove automatic Tourism from city Culture | 27 | 27 | 85 | 31 |

Contact cost 15 Culture endings and gained five (paired p = 0.041).
Adding Inspiration credit cost 18 and gained two (p = 0.00040).
Together, the first two changes cost 27 and gained one (p < 0.000001).
On the assigned path, the corresponding change was 21 losses and
one gain on the same 192 maps. The Science changes were smaller.

Average final domestic tourists per seat rose from 103.11 to 144.63
when Inspirations counted. Visiting tourists rose too, from 28.87
to 31.35. These are end-of-game means, including eliminated seats.
It is possible for Culture to win less often even as the average
visitor count goes up.

Removing automatic Tourism cost another nine Culture endings and
gained four (p = 0.27). Mean visiting tourists on Culture assignments
fell from 105.98 to 95.75. Keep the size of this last change tentative.
These comparisons explain a mechanism behind the historical self-play
rates. They cannot establish why a real Firaxis opponent won.

### What happened when all six seats drew more of the old policies?

Restoring both sets of probabilities added an average of **52.96**
active rules per seat. It did little to reverse the fall in games
ending in Culture. The two restored settings had identical counts
of Science and Culture endings, but reached them on different maps.

| Draws on 189 games | Initial | Return #5994 | Return both |
|---|---:|---:|---:|
| Additional policies per seat | 0 | 31.97 | 52.96 |
| Science ended the game | 86 | 91 | 91 |
| Science victory on a Science assignment (169 seats) | 31 | 33 | 35 |
| Culture ended the game | 32 | 26 | 26 |
| Culture victory on a Culture assignment (155 seats) | 31 | 26 | 25 |
| Mean decision turn | 199.43 | 201.47 | 202.22 |
| Mean game thread CPU seconds | 47.21 | 52.37 | 52.13 |

For both reviews together, an assigned Science victory appeared on
19 maps and disappeared on 15 (exact p = 0.61). An assigned Culture
victory appeared on ten and disappeared on 16 (p = 0.33). The winner
can switch from one Science seat to another without changing this
outcome. For Culture endings regardless of assignment, switching from
one return to the other changed **28 maps**, 14 each way. Score each
test on maps, even when a map has several seats on the same path.

Compared with the initial draws, the geometric mean CPU cost per turn
rose 9.75% for the late return and 7.91% for both. Median increases
were 8.75% and 10.16%. These are paired game-thread measurements
under changing system load. The probability trials used a diagnostic
sampler, so the comparison includes run conditions and differences in
the builds. There is little evidence here to justify the cost of
raising the selection rates across the board.

## Repeating the November experiment

The [original study](2026-11-28-science-race.md) used a pre-cut host
force list with the defaults of its own binary. That combination
reported 738 names, whereas the actual earlier live roster had 767.
Both reconstructions are useful. They answer different questions.

Rebuild `97a6dbd1acca1cc2eddc0295038c5f2c6dac1d64` and repeat the
original comparison on seeds 61129001–61129020. Specify the oldguard
rivals, space floor 62 and project cost 175% explicitly and read them
back. The old binary's default field differs. All four cells reproduce
the November win counts, landings and early Science.

| Original 20 maps on November code | Wins | Landed by t250 | Median finish, capped | Science t100 |
|---|---:|---:|---:|---:|
| Before, 738 reported | 4 | 19 | 208 | 116.7 |
| After, 544 | 2 | 17 | 216 | 93.2 |
| After plus 18 Science policies, 562 | 1 | 18 | 214 | 110.8 |
| Defaults alone, 241 | 1 | 17 | 217.5 | 88.4 |

The original defaults-only entry gave t217. That is the median for
the 19 surviving seats. Keeping the eliminated seat at 251 gives
217.5. The two middle values are 217 and 218.

The cut cost 6.89 turns averaged over the 19 pairs without an elimination.
Keep all 20 and the penalty is 8.25 turns [1.37, 15.13] with a t251 cap.
One new win and three lost wins give exact p = 0.625. Bringing the 18
back gained 17.58 Science per turn at t100 but lost 10.36 Production.
The capped landing change was −4.30 turns [−10.96, +2.36]. The seat
gained one win and lost two. The original timing regression is
reproducible. The few changed wins are weak evidence of its size.

### What changes when we repeat it today?

Use the same seeds and require both builds to report the same
sets of treatment names for each of the three lists. On December's
game the cut *shortened* the capped landing time by 10.25 turns
[−16.83, −3.67] on those 20 seeds. The t100 population difference
moved from −7.00 to +4.05 and the Production difference from −2.43
to +29.02. The Science seats won four games before and five after
the cut on December's code. Three wins gained and two lost give
p = 1.00.

Putting the 18 policies back on December's reconstruction of the
post-cut seat raised t100 Science by 12.72 [+6.59, +18.84]. It cost
19.55 Production [8.41, 30.69] at the same turn. The landing time
went up by 9.15 turns [+3.27, +15.03]. Five wins fell to two, with
three losses and no gains (p = 0.25). **This test adds the policies to
a short seat.** To measure their present value directly, withhold
exactly those 18 fields from the full deployment. Compare each
background with and without the group on each of the same seeds.

On the same 20 seeds, using the actual 767-tag pre-cut roster instead
of the 738-tag reconstruction gives three wins before and five after.
The cap still falls by 8.85 turns. On December's **full deployment**
with all 18 fields on, the Science seat won six games. Without them
it won four. Two gained and none lost give p = 0.50. All 20 flights
landed on each side. The group added 2.20 Campuses by t75 and 6.04
Science by t100. It cost 8.65 population and 31.49 Production at t100.
Mean landing moved 3.70 turns later [−0.84, +8.24].

On three of the five maps where returning the 18 flipped a win
across these two comparisons, **the winning flight landed later**.
For example, on seed 61129008 the deployment without the 18 landed
at t187, one turn after another civilization won. With them it arrived
at t188 and won. The other players respond to a different game. A
fixed deadline alone cannot predict the result.

Two checks help separate the causes of the timing reversal between
the November and December engines.

1. **The map changed.** All civilizations matched across versions on
   the original 20 and a second set of 48 seeds. None of the 68
   matched on the combination of terrain, hills, features, resources,
   river edges and cliffs. Starting units and positions also differed
   on all 68. Pairing by seed within either build still holds the
   starting world fixed.
2. **Six fields changed under identical printed names.** On each list,
   December lacked `battle-planner-3` and `first-granary-reserve-3`
   and gained `first-granary-reserve`, `opportunistic-war`,
   `solvency-first-trade-slot` and `strategic-wonders`. The difference
   from before to after the cut was the same set of switches on both
   versions. The *background* for that change differed.

To isolate these effects, save every November game before the first
decision. All 68 saves load and serialize byte for byte in December,
including the research layout and random generator. In a diagnostic
build of December, apply the original six settings after resolving
each list for our seat. The resulting principal fields match November
exactly, 734, 543 and 561 respectively. Leave the opponent logic alone.
Play the three lists on both sets of starting worlds. A comparison
on the original worlds still includes changes to rules, AI and
opponents between revisions. The 48 additional seeds are the ones
used in the next section. Keep those observations together.

### What moved the result on the original 20 seeds?

Read down the table, changing one condition each time. Use the same
six background settings on all three November lists within a row.
Positive changes in capped landing turns mean a slower flight.

| Engine, starting worlds, background fields | Wins before → after → add 18 | Cut, turns | Add 18 to short list, turns |
|---|---:|---:|---:|
| November, November, November | 4 → 2 → 1 | +8.25 | −4.30 |
| December, saved November, November | 6 → 3 → 4 | +3.55 | −3.15 |
| December, December, November | 4 → 5 → 2 | −10.55 | +9.35 |
| December, December, December | 4 → 5 → 2 | −10.25 | +9.15 |

Holding the old starts and fields fixed, later play moved the estimate
of the cut's cost by −4.70 turns [−13.73, +4.33]. Switching to the new
starting worlds then moved it by **−14.10** [−22.65, −5.55]. The six
fields moved it by +0.30 [−0.76, +1.36]. On the short list, the same
change of starting worlds moved the estimate for adding the 18 by
+12.50 turns [+4.05, +20.95]. These differences compare the two
within-world policy effects on each seed. The breakdown depends on
the order of the changes. It includes the entire starting state
such as the hidden technology tree and the state of the random
generator.

### Does the change of starting worlds matter on the other 48 seeds?

| Engine, starting worlds, background fields | Wins before → after → add 18 | Cut, turns | Add 18 to short list, turns |
|---|---:|---:|---:|
| November, November, November | 5 → 2 → 0 | +1.71 | +1.23 |
| December, saved November, November | 5 → 4 → 4 | +2.56 | +0.42 |
| December, December, November | 4 → 3 → 2 | −7.71 | +4.79 |
| December, December, December | 4 → 3 → 2 | −7.21 | +4.69 |

The change of starting worlds again accounted for the largest shift
in the cut estimate, **−10.27** turns [−17.42, −3.12]. The change to
later play contributed +0.85 [−5.45, +7.16] and the six fields +0.50
[−0.57, +1.57]. Switching to December starts moved the estimate for
adding 18 back by +4.38 turns [−2.26, +11.01]. That part was less
consistent. Across all four rows, returning the 18 failed to increase
the number of wins on these 48 maps.

### What did the 18 do on the deployed background?

The other 48 maps reverse the win count from the original 20.
Adding the 18 to the otherwise complete starting deployment went
from eight Science wins to three. One was gained and six lost
(exact p = 0.125). The mean capped landing moved **5.77 turns
later** [+2.12, +9.43]. Landings fell from 46 to 40, including
play-on. With the same return in both samples the early tradeoff
went in the same direction.

| Return of 18 on December deployment | Original 20 | Other 48 |
|---|---:|---:|
| Campuses t75 | +2.20 | +2.62 |
| Science t100 | +6.04 | +3.77 |
| Population t100 | −8.65 | −6.08 |
| Production t100 | −31.49 | −22.59 |
| First Science wins | 4 → 6 | 8 → 3 |

The two largest research signals in the group are
`campus-claims-the-free-slot-2` and `campus-before-the-army-2`
(z = 55.9 and 20.3 for technologies in the 21-batch screen).
To separate their effects, run all eight combinations of these
two policies and the other 16 as a group. Reuse the original two
lists and verify the resulting fields. This is a diagnostic prompted
by the 48-map result. Keep it out of the independent comparison.

### Which of the 18 slowed the flight?

**The free-slot Campus rule explains most of the production loss.**
On each of the 68 maps, start with the 18 policies off and restore
the two Campus rules and the other 16 in each of the six possible
orders. Average the change at the step where each group enters.
These three contributions add to the effect of all 18 on each map.
Keep the two samples separate.

| Contribution to the change | Free-slot Campus | Campus before army | Other 16 together |
|---|---:|---:|---:|
| Campuses at t75, original 20 | +1.77 | +0.14 | +0.29 |
| Campuses at t75, other 48 | +2.34 | +0.23 | +0.06 |
| Population at t100, original 20 | −9.90 | −0.10 | +1.35 |
| Population at t100, other 48 | −6.19 | −0.30 | +0.41 |
| Production at t100, original 20 | −32.90 | −1.41 | +2.82 |
| Production at t100, other 48 | −20.16 | −2.41 | −0.01 |
| Science at t100, original 20 | −1.62 | +3.16 | +4.50 |
| Science at t100, other 48 | +0.20 | +2.05 | +1.51 |
| Capped landing turn, original 20 | +6.18 | −0.13 | −2.35 |
| Capped landing turn, other 48 | +5.60 | −0.40 | +0.57 |

The free-slot rule added Campuses with little change to Science at
t100. Its estimated delay was +6.18 turns [+2.68, +9.67] and +5.60
[+2.60, +8.60]. The other early Campus priority had a much smaller
population cost and contributed more Science at t100 in both samples.

A separate comparison asks exactly what happens when we turn off
only the free-slot rule with all 17 others on. Capped landings
moved 4.75 turns earlier on the original 20, with six wins either
way. On the other 48 they moved 4.29 turns earlier [0.84, 7.75].
Four maps gained a Science victory and two lost one, for three
wins with the rule and five without (p = 0.69). The discovery
comparison below uses the same binary, ordered inputs, active
switches and opponent settings on 48 different seeds. The explicit
oldguard settings match the `calibrated` preset. All three samples
point toward faster landings with this rule off. Discovery helped
select the rule, so keep these observations separate from the
independent test.

## Replaying the historical lists

### The early tech lead came with lower production

On the 48 historical Science maps, the first and last lists each won
three games. They agreed on two winning maps and each won one the
other lost. Every first winner was a Science winner. All fixed-turn
means below use the maps shared by all three lists. The timing rows
include every game, assigning 251 to a missing milestone.

| Science | Before | Host cut | Both cuts | Both minus before, paired 95% interval |
|---|---:|---:|---:|---:|
| First Science wins | 3 | 2 | 3 | 1 gained, 1 lost |
| Campuses t100 | 6.06 | 4.48 | 3.65 | −2.98 to −1.85 |
| Science t100 | 103.6 | 87.0 | 80.0 | −32.0 to −15.1 |
| Technologies t150 (47) | 42.6 | 40.4 | 40.2 | −3.8 to −1.1 |
| Boosted techs t150 (47) | 19.1 | 22.3 | 22.0 | +1.7 to +4.0 |
| Production t150 (47) | 255.2 | 320.3 | 299.0 | +23.1 to +64.7 |
| First Spaceport | 166.6 | 162.8 | 162.7 | −8.8 to +1.0 |
| Expedition launch | 205.5 | 199.6 | 200.5 | −9.3 to −0.6 |
| Landing, capped | 223.2 | 217.4 | 219.3 | −7.7 to −0.03 |
| Landing minus first result | 35.2 | 36.8 | 34.9 | −6.4 to +5.7 |

The early research regression reproduced. The host change accounted for
16.6 of the 23.5 lost Science at t100. The later lists also had more
production and more boosted techs. By t150 Science output was similar,
230.5 against 225.7, and the post-cut seat launched sooner on average.
It landed within the horizon on 46 maps versus 42 before. The rival
clock moved too. Restoring the old list did little for the mean gap
between the landing and the first result. The project timings include
play-on, and the intervals are descriptive across many outcomes.

**Most of the time saved was late.** Through t188, near the median
rival Science win in the live sample, the early list had no landings.
The post-cut list had one, after a rival had already won. By t200
the counts were seven and five. Only two in each list were wins.
Sum the difference in the shares already landed at each turn to
locate the mean gain of 3.88 turns. Through t200 the cut cost 0.58
turns. It saved 1.56 in turns 201–225 and 2.90 in turns 226–250.
The earlier target for improving performance is getting flights
into contention while opponents are still playing.

One of the removed policies, `campus-claims-the-free-slot-2`, is back on
all 83 T11 Science seats and all 28 Culture seats in the live tables.
It has a large t99 research signal in the tournaments (z = 55.9) and
a negative overall win estimate (−0.54 points, SE 0.18). This motivates
a separate check with that policy withheld.

The distinction matters for a deployment decision. In the 21 batches,
version two added 0.96 technologies by turn 99 and 0.82 by the end
(SE 0.02 and 0.05). Final Science from cities rose by 3.32 per turn
(SE 0.79). CPU time per turn fell by 0.83% per enabled seat (SE 0.11%).
Those contrasts compare against seats without version two, including
seats with version one. The direct version-two win comparison is
−0.56 points (SE 0.18) against neither policy and −0.42 (SE 0.23)
against version one. A seat can research faster, simulate faster and
win less often in the same set of games.

In the three later batches the t99 lead persisted (+1.14 techs,
SE 0.03). The win estimate against neither policy remained negative
(−0.59 points, SE 0.30). The comparison against version one moved to
+0.61 (SE 0.38). Switching versions is a different test from making
the slot available to a different district.

### Culture lost population, with little change in early Culture

The assigned seat won by Culture on **1, 2 and 2 of 48 maps**. The first
and last lists won on different maps (two gains, one loss, exact p = 1).
Rival Science won 46, 46 and 44 times. Two post-cut seats were eliminated
before a result and count as losses. Including eliminations at a result,
the totals were 0, 2 and 4. The visitor comparison includes only the 46
maps with three results, so it misses two of the worst post-cut outcomes.

| Shared maps | Before | Host cut | Both cuts | 95% interval, both minus before |
|---|---:|---:|---:|---:|
| Population t100 (47) | 46.6 | 43.4 | 41.7 | −8.4 to −1.3 |
| Theater Squares t100 (47) | 5.68 | 5.91 | 5.83 | −0.46 to +0.76 |
| Culture t100 (47) | 77.4 | 79.5 | 78.2 | −8.0 to +9.4 |
| Culture t150 (45) | 190.3 | 207.4 | 194.3 | −21.4 to +29.4 |
| Faith per turn t150 (45) | 104.6 | 111.5 | 96.9 | −21.7 to +6.4 |
| Tourism t150 (45) | 142.4 | 181.3 | 167.3 | −8.1 to +57.9 |
| Visitors as % of target at decision (46) | 23.6 | 30.2 | 29.3 | −2.1 to +13.5 |

Culture was far from the visitor threshold when the average race ended.
The earlier live group's stronger t150 Culture did not reproduce on these
matched maps. Turning back the whole list also changes survival, population
and rival timing. It gives a poor estimate of any one Culture policy.

## Early changes on the starting lists

The first 456 short games cover 24 more maps, ten Science lists and
nine Culture lists including their controls. They retain the t250
planning horizon and stop at t125. All 24 pairs supplied both marks
in each comparison below. The table shows differences per turn, with
descriptive paired 95% intervals.

| Treatment | Output | At t100 | At t125 |
|---|---|---:|---:|
| `clock` | Science | +4.6 [−2.9, +12.1] | +12.2 [+0.9, +23.5] |
| `culture-cold-war-window` | Culture | +2.4 [−0.8, +5.6] | +8.9 [+0.6, +17.2] |
| `culture-deck-seats-the-great-person-cards` | Culture | +1.8 [−2.3, +5.8] | +6.1 [−4.4, +16.7] |

The Science list combines `boost-unlock-research`,
`one-capped-city-calls-engineering`, `first-launch-keeps-research` and
`spaceport-surplus-veto`. Only the last was a November 9 removal.
The tech count at t125 moved by +0.79 [−0.28, +1.86]. Five other Science
lists reproduced all 24 control trajectories through t125, including
`science-multiplier-payoff`. A policy for late projects may simply
have no early decision to change.

After seeing the Science change, run another 72 games on those same
maps. Separate the two early policies from the two space policies.

| Change to the starting list, read at t125 | Science per turn | Production per turn |
|---|---:|---:|
| Give credit for unlocking boosts | +0.9 [−11.7, +13.5] | −2.9 [−16.6, +10.9] |
| Pursue Engineering for one capped city | +9.9 [−3.0, +22.8] | +13.3 [+4.0, +22.5] |
| Both together | +12.2 [+0.9, +23.5] | +5.9 [−7.7, +19.6] |

The last row reproduced the four-policy list on all 24 maps through
t125, down to every recorded field except treatment metadata and time.
**The removed Spaceport policy cannot explain this early gain.**
The earlier policies adjust the value of a research choice. The
November cut had removed `engineering-for-capped-fresh-water`. It
already runs again, calling for Engineering for two eligible cities.
The single-city rule is a separate opt-in. Test both removing the
recovered rule and extending it to one city on the full discovery maps.
Isolate the Spaceport policy both on the starting list and alongside
the other three changes in `clock`.

The Culture window is another November 9 removal. None of the four
historical winners or the 28 T11 Culture games above reported it.
It brings Cold War forward in the civic goals after Conservation. In
this build it can also seek Cultural Heritage after the unlock with
eight government slots and at least three housed art or artifact works.
At t125 the treatment added 11.0 Tourism per turn [+2.9, +19.1] and 4.0
Faith per turn [−4.6, +12.6]. Eight trajectories were identical.
The [September comparison](2026-09-10-culture-cold-war-window.md)
reported a 4.5-turn delay on four maps where **every** player got it.
Here the rivals keep their original policies.

These are selections from multiple tests. They make the window worth
checking on completed races. They cannot establish a change in wins.

## Which policies changed orders in recorded games?

The native check selects all **73 single-segment T11 games** in the
restored cohort with both Diplomatic and Religious off, 46 Science and
27 Culture. A single segment avoids ambiguity about memory after a
reload. For the first four in each lane, start a separate copy of the
decider on each list at turn one. Feed each the actual state and host
responses through every request. It retains memory between calls.
Repeating the control in the first game of each lane gave exactly the
same orders at all 674 requests.

| Policy change | Science, out of 1,821 requests | Culture, out of 1,744 |
|---|---:|---:|
| Return all missing names | 507 | 347 |
| Wait for a persistent stall, queue 3 for 2 | 0 | 0 |
| Remove Campus 2 | 223 | 25 |
| Put the original Campus policy in its place | 64 | 11 |
| `clock` in Science or the earlier Cold War window in Culture | 42 | 11 |
| Restore the policy removed from the lane file | 7 | 27 |

Count requests with a different set of orders including multiplicities,
ignoring differences only in previews and combat policy. These requests
span 1,392 game turns. Consecutive requests can repeat a decision. In
particular, all 11 Culture changes for the window were civic choices
in just two games. Protecting additional Spaceports changed production
in three games. The queue version changed no orders even if we include
previews, combat policy and order sequence.

Each request conditions on what happened in the real game. A different
order at t80 cannot change the t81 board in this test. The comparison
identifies a point of influence. Only a played game can price the result.

### What can the older civic policy add?

Check all 73 games again. At each selected turn, give a fresh decider
the log through its first board and use the resumed-game path. Select
the first turns from t40 and t145, free policy changes from t60 and
t100, and up to two opportunities specific to each lane. For Science
look for a research choice after Industrialization but before Chemistry,
and a board with Rocketry. For Culture look for a civic choice after
Humanism but before Cold War, and a board with a Rock Band. Select at
most one marker per turn, giving 260 Science and 145 Culture decisions.
These include some of the same turns as the continuous replay.
The 44 Science lists and 38 Culture lists include the respective
controls. The 101 repeated control decisions all matched.

* Restoring the missing live names changed concrete orders at 67 Science
  and 68 Culture decisions. The two missing names from the first review
  changed none. The queue version again changed none.
* The Science list `clock` changed 28 research or civic choices across
  23 games. In Culture, the Great Person card switch changed 50 policy
  decks across 22 games.
* Calling for Engineering with a single capped city changed 11 research
  decisions in eight games. Nine switched to The Wheel, two to
  Engineering. The Spaceport veto changed none. Protecting later
  Spaceport builds changed two orders.
* Withholding Campus version two changed 26 decisions in 18 Science
  games and five decisions in five Culture games. Switching to the
  original changed five and zero respectively.
* In Culture, the Monument version change altered nine construction
  decisions in eight games. Restoring the denial heist or the Culture
  spending rule changed none of the 145 decisions sampled here.
* **The earlier Cold War window changed 25 civic choices in 17 games.**
  All 25 were in Classical Republic, from t81 to t124, after Humanism
  and before Conservation or Cold War. The new choice was Mercantilism
  24 times, including 16 in place of the Enlightenment. The other
  choice was Conservation.

All those governments had four slots (23) or five (2). The
[`cold-war-before-conservation` priority](../../src/ai/advanced/cold_war_before_conservation.rs)
takes precedence starting at six. It and `cold-war-then-heritage`
were on in 28/28 pre-cut Culture games, 0/59 after the cut and 28/28
in T11. The older window can influence the *approach* to six slots
even with the newer priorities restored. To test their interaction,
repeat the discovery maps with the newer pair off, both with and
without the window. Keep those two additional lists out of selection.

### Do those orders persist after the deployment changes?

On both `52c42b5353` and `6de84ad3c1`, all 26 changes from withholding
the Campus rule recurred on the same boards. So did all 25 changes
from the civic window. Each retained the same order types and the
same construction or research labels in the difference. The 101
control repeats per build all agreed.

With the Monopolies fix and later defaults (`b85bbe9d4c`), those
same 51 changes and all 101 repeat checks still held. Two more
Culture boards changed, bringing that count to 27 across 18 games.
Both new cases had five slots. The older window called for
Mercantilism in place of the Enlightenment at t88 and Divine
Right at t102.

On the primary build, the Science change affected 25 production
decisions. Across the affected boards, it removed 17 instructions
to build a Campus and added one. The added orders included three
Granaries, three Builders and a Settler. These are instructions.
A city can continue its old queue without a new instruction. A
board can also include several cities.

The broader changes in the resolved lists affected decisions on
114 of 260 Science boards and 84 of 145 Culture boards on this build.
Only 16 and 52, respectively, changed city, research or policy
decisions. Counting all order changes can overstate how often the
seat changes its development plans.

## How much can one map matter?

An unusual Science win on discovery seed 121288001 illustrates the
problem. The control knew just 13 technologies when it started t61,
researching Celestial Navigation. It claimed its fourth tribal village
and gained Rocketry that turn. The [village reward](../../src/game/goody_huts.rs)
can draw from [all unlearned technologies](../../src/game/boosts.rs).
The discovery observer first saw Rocketry on t62 and a Spaceport
on t96. Replaying the game with a before-and-after trace preserved
every field of the original gameplay output.

| Same starting map | First observed Rocketry | Landing | Science win |
|---|---:|---:|---|
| Starting deployment | 62 | 209 | Yes |
| Restore all missing names | 143 | 203 | Yes |
| Withdraw the recovered names | 149 | 225 | No |
| Withhold the Campus policy alone | 138 | 194 | Yes |

A shared seed fixes the start. Choices can change village access and
random rewards. The two other winners reached Rocketry over 75 turns
later and both landed earlier. Keep the map. The evidence includes
the range of each comparison's win and pace difference when dropping
any one map in turn.

## What survived discovery?

All 3,456 plays completed. The 35 Science challengers produced 20
increases in target wins and 15 ties. The 33 eligible Culture challengers
produced six increases, 12 ties and 15 declines. Two further Culture
lists tested interactions. **No eligible comparison had an exact p
below 0.25.** The exercise chooses candidates for independent tests.

The apparent abundance of Science improvements depends heavily on the
control's single win. Of 35 challengers, 28 retained it. Just one map,
121288029, accounts for 14 of the 42 newly won Science results summed
across lists. In Culture seed 121288025 accounts for 13 of the 36 gains.
Do not pool the 48 maps across candidates to make larger samples.

| Change from starting control | Science wins | Landing change, turns | Culture wins | Visitor progress change, points |
|---|---:|---:|---:|---:|
| Control | 1 | — | 4 | — |
| Return missing November host names | 1 | +0.88 | 1 | −4.47 |
| Withdraw recovered November names | 1 | −1.88 | 2 | −3.62 |
| Return first review | 1 | 0.00 | 4 | +0.09 |
| Return second review | 1 | +1.21 | 1 | −1.77 |
| Return November 9 rotation | 2 | +1.90 | 2 | +2.20 |
| Both reviews and lane, using fields | 3 | +0.23 | 2 | −4.38 |
| Return eight positive estimates | 1 | −1.04 | 3 | −1.57 |
| Complete the 42-name group | 2 | +2.96 | 3 | −3.64 |
| Remove the remaining six of 42 | 3 | −0.52 | 6 | +1.30 |

Faster flights have negative changes. Visitor progress is the percentage
of the rival target reached by the first decision. This table gives a
few policy groups. `paired/pilot/comparisons.csv` in the evidence gives
all groups and counts, including the denominator for each progress
estimate. Four Science and two Culture changes left every trajectory
identical. Switching the idle queue fallback from two to three was among
them on both lanes. Its encouraging tournament estimate has little
backing from the specialized seat.

### The Science candidate

Withhold only **`campus-claims-the-free-slot-2`**, one November return
already playing. It changes orders on real boards and had a negative
direct win comparison against the family being off in both tournament
samples. It was also the biggest improvement in mean flight time on the
48 discovery maps. The original version won four games, as did four other
lists. Their mean timing gains ranged from 0.27 to 1.52 turns.

| Science | Starting control | Withhold the Campus rule |
|---|---:|---:|
| Cities at t100, paired on 46 | 7.80 | 8.74 |
| Population at t100 | 46.89 | 53.52 |
| Campuses at t100 | 5.98 | 5.65 |
| Production at t100 | 120.62 | 141.08 |
| Science at t100 | 94.83 | 99.10 |
| Chemistry by t140, all 48 | 29 | 34 |
| Rocketry by t150 | 23 | 31 |
| Mean landing, cap 251 | 225.40 | 218.81 |
| First Science wins | 1 | 3 |

Without the priority, the seat spent less early capacity on Campuses.
On 45 maps with all four t100 readings the rule cost 19.4 Production
per turn with the other recovered policies present and 20.3 without
them. Withhold the second early Campus rule too and the landing gain
was similar at 6.5 turns. The single change is simpler to interpret.

Only 0.38 of the 6.58 turns saved came by t200. At that mark all six
control landings and five of the seven challenger landings came after
the result. And in Culture removing this same rule took wins from four
to one. These are reasons to check first wins and keep the comparison
specific to Science.

### The Culture candidate

Return **`culture-cold-war-window`** from the November 9 rotation.
It changed recorded decisions in 17 games. On the discovery maps
it gained three Culture wins and lost one, moving from four to six.
Both lists survived the first result in 46 of 48. The one list with
seven wins, `returnDeterrence`, withdrew most of the recovered policies
and survived in only 42 games.

The window moved the count reaching Cold War by t145 **down** from
18 to 16. Targeted Tourism by t155 rose from 18 to 23. On the 45
shared t150 readings, Faith per turn went from 99.1 to 105.4 and
Tourism from 207.4 to 232.2. Mean progress at the first result went
from 30.9% to 32.9%. The older window can change the approach to
touring even when fewer seats hit the civic deadline. With the two
newer priorities removed, both versions won six games. That smaller
test gives no reason to remove the newer pair.

The earlier build's protocol locks both individual choices and the
later build, sample size and test. The choice was recorded at 19:53 UTC
on December 12, after checking the discovery counts and before reading
any of the reserved outcomes.

## Restoring the missing policies on 128 separate maps

These tests use `52c42b5353`. They were outside selection and use
different seeds from both discovery and confirmation. All changes
within a lane share one control. Compare assigned first victories.
The any-route counts were identical on these maps.

| Lane and change | Wins on control → changed | Gained | Lost | Exact p | Change in pace |
|---|---:|---:|---:|---:|---:|
| Science, original request | 17 → 10 | 6 | 13 | 0.17 | −1.59 turns |
| Science, all missing fields | 17 → 10 | 5 | 12 | 0.14 | −1.70 turns |
| Culture, original request | 4 → 7 | 6 | 3 | 0.51 | +1.25 points |
| Culture, all missing fields | 4 → 7 | 6 | 3 | 0.51 | +1.26 points |
| Culture, revised Great Person cards alone | 4 → 6 | 3 | 1 | 0.63 | −1.06 points |

The two broad Culture requests produced identical game records on
127 maps and identical assigned win results on all 128. The Science
requests produced identical records on just four maps. On 14 maps they differed
on whether the assigned seat won by Science, even though the totals match.

**Science won less often despite reaching Rocketry sooner.** With
all missing fields on, the number at Rocketry by t150 went from 78
to 89. Mean capped landing improved from 221.92 to 220.23 (difference
−1.70, interval [−4.22, +0.83]). By t200 only 11 had landed, down
from 17. Ten of the 11 landed after the game had been decided,
compared with seven of 17 on the control.

Across the 106 maps where neither side won by Science, the restored
list saved 300 turns in total. Across the 22 where at least one won
by Science, it took 83 extra turns. This accounts for the entire
217-turn saving. A faster losing flight can make the average look
better without helping the result.

On Culture, the resolved list gained 1.26 points of visitor progress
[−3.81, +6.33] on 126 paired decisions. The revised Great Person cards
lost 1.06 points [−5.43, +3.30] on 123. The win counts are compatible
with a useful return or a loss. Neither comparison can resolve a
small gain. In eight matched blocks of 16, the geometric mean CPU
cost per turn for the resolved lists changed by +1.41% in Science
and −2.22% in Culture. These timings include the cost of the changed
game as a whole.

### What about the three rules deleted in August?

On the same maps, apply one historical rule to the assigned seat.
A separate control with the diagnostic code present and all three
rules off matched the original game digests on the first 16 maps
of each lane. Check the counter at the affected decision site
separately from the digest of the recorded game.

| Rule and lane | Maps reaching rule | Changed records | Assigned wins | Gained | Lost |
|---|---:|---:|---:|---:|---:|
| Research Grants first, Science | 106 | 0 | 17 → 17 | 0 | 0 |
| Theater coverage, Culture | 8 | 1 | 4 → 4 | 0 | 0 |
| Suzerain cards, Science | 128 | 67 | 17 → 16 | 1 | 2 |
| Suzerain cards, Culture | 128 | 53 | 4 → 6 | 2 | 0 |

**Leave Research Grants and Theater coverage out.** Both reached
the relevant code, yet neither changed a win. The older suzerain
rule still has influence. Its two extra Culture victories came with
no clear change in average visitor progress (−0.23 points on 125
paired decisions). Two gains and zero losses give p = 0.50. Given
that it was picked for having the strongest win result among dozens
of deletions, this is weak evidence for restoring it. Its Science
estimate points the other way.

## Independent results

**No individual change cleared the assigned-win threshold.** Each
comparison uses all 2,560 maps, including early losses. The three
lists in each lane share maps and civilizations, with 15,360 completed
plays in all. Only the first two rows have a prespecified decision rule,
two-sided exact p < 0.025 each. The two group returns answer the
broader question about the cuts. They share the same controls.

| Change on `6de84ad3c1` | Assigned wins | Gained | Lost | Difference in points [conservative 95% interval] | Exact p |
|---|---:|---:|---:|---:|---:|
| Science, withhold free-slot Campus 2 | 240 → 261 | 160 | 139 | +0.82 [−1.30, +2.94] | 0.247 |
| Culture, restore Cold War window | 123 → 129 | 49 | 43 | +0.23 [−0.99, +1.45] | 0.602 |
| Science, restore 15 fields | 240 → 244 | 154 | 150 | +0.16 [−1.98, +2.29] | 0.863 |
| Culture, restore 20 fields | 123 → 94 | 68 | 97 | −1.13 [−2.73, +0.47] | 0.029 |

Science won only by Science. The Culture control had 124 wins by any
route, the window 129 and the group return 96. The primary gains are
small compared with the number of maps that change winners. Withholding
the Campus priority helps in 160 places where the current choice loses,
yet reverses 139 existing wins. Removing any one map leaves a net
gain between 0.78 and 0.86 points. That rules out a single lucky map
explaining the result. Sampling uncertainty over many maps remains.

### The Campus choice costs expansion

| Science, paired observations | Control | Withhold free-slot Campus 2 |
|---|---:|---:|
| Cities at t100, 2,534 pairs | 7.93 | 8.69 |
| Population at t100 | 47.82 | 54.13 |
| Campuses at t100 | 6.17 | 5.64 |
| Production per turn at t100 | 120.51 | 139.88 |
| Science per turn at t100 | 97.77 | 100.36 |
| Chemistry by t140, all 2,560 | 1,836 | 1,992 |
| Rocketry by t150 | 1,493 | 1,689 |
| Alive when the game was decided or ended | 2,483 | 2,527 |
| Mean landing, cap 251 | 222.38 | 217.47 |
| Science wins by t188 | 33 | 55 |
| Science wins by t200 | 127 | 154 |

Fewer Campuses coincided with **more** Science at t100. The seat
had 6.31 more population [5.96, 6.67] and 19.37 more Production per
turn [18.30, 20.45]. It gained 63 survivors and lost 19. The net
survival gain was 1.72 points [0.60, 2.83]. The recorded orders give
a plausible mechanism for this advantage. The freed queue can build
a Granary or Builder. The test changes the queue priority, so it
cannot assign the benefit to a particular replacement.

A landing came 4.91 turns earlier on average [4.42, 5.39]. Only
0.47 turns of the gain accrued by t200. Of the 12,560 turns saved
in total, 10,474 came on maps that neither seat won by Science.
Of 406 landings by t200 with the priority off, 252 were already too
late. Even the control had 159 late landings among 286. Raising the
chance of an early finish is more valuable than shortening a flight
that ends after a rival has won.

The full restoration saved 0.31 turns [−0.22, 0.84] and lost five
survivors on balance. It left the free-slot Campus rule on.

### The civic window helps more seats start touring

| Culture, paired observations | Control | Restore Cold War window |
|---|---:|---:|
| Cold War by t145, all 2,560 | 962 | 915 |
| Targeted Tourism by t155 | 1,056 | 1,191 |
| Alive when the game was decided or ended | 2,461 | 2,466 |
| Faith per turn at t150, 2,465 pairs | 107.34 | 109.41 |
| Tourism per turn at t150 | 155.12 | 177.86 |
| Mean share of visitor target at decision, 2,518 pairs | 27.89% | 30.28% |
| Reached at least half of target at decision | 437 | 492 |
| Reached at least three quarters | 227 | 237 |

As in discovery, fewer seats reached Cold War by t145, yet 135 more
produced targeted Tourism by t155. The window gained 2.39 points of
progress [1.62, 3.17]. Of this, 2.15 came from the visitor count and
0.25 from a change in the target, subject to rounding. The improvement
falls away near the winning threshold. The two lists had identical
game records on 747 maps. Count all of them in the win comparison.

Restoring the whole group took progress down by 1.61 points
[−2.68, −0.53] on 2,500 common decisions. Seats at three quarters
of target fell from 227 to 177. That agrees with the direction of
the loss in wins. The p-value of 0.029 for the group is exploratory
and does not justify attributing the harm to any individual policy.

### Time and computing cost

Pair the same blocks of 32 maps with equal worker counts. All 80
blocks matched in each comparison. The table gives geometric means
of trial divided by control, expressed as percentage changes. Measure
process CPU time over the whole simulation. Turn counts include
Science play after the first victory.

| Change | CPU per game | CPU per simulated turn | Median change per turn |
|---|---:|---:|---:|
| Science, withhold free-slot Campus 2 | +0.56% | +2.26% | +1.79% |
| Culture, restore Cold War window | +1.06% | +1.15% | +0.88% |
| Science, restore 15 fields | +0.12% | +0.23% | −0.07% |
| Culture, restore 20 fields | −0.24% | −0.39% | +0.20% |

The Science seat with the rule off manages a larger empire and
finishes sooner. Both can affect these numbers. Contention and a
pause make elapsed time especially unreliable. These measurements
include the cost of playing different positions and all five rivals.

### Do the results travel across builds?

Only the **same first 288 maps** of the independent sample appear
below. Each entry counts assigned first victories. The single change
is always withholding the Campus priority or returning the civic
window. The group restores the missing fields on each build.

| Build | Science control | Single | Group | Culture control | Single | Group |
|---|---:|---:|---:|---:|---:|---:|
| Earlier, `52c42b5353` | 29 | 35 | 25 | 26 | 25 | 14 |
| Primary, `6de84ad3c1` | 29 | 32 | 22 | 17 | 15 | 9 |
| Standard mode, `b85bbe9d4c` | 19 | 29 | 32 | 17 | 14 | 6 |

The Science single change saved 3.34, 4.26 and 4.93 turns on these
maps. Its win estimate stayed positive. The whole Science group
went from seven fewer wins to 13 more in the last comparison.
That change of 6.94 points [1.55, 12.34] deserves attention. The
last build also lost ten control wins and changed the group itself.
It shows how sensitive the result is to deployment and game rules.
Restoring the group on that build saved only 0.01 turns, and 25
of its 32 landings by t200 happened after a rival won. Repeated
maps and many exploratory comparisons make the 23 gains against
10 losses (p = 0.035) weak grounds for deploying that group.

The Culture group lost wins on all three builds. The individual
window also lost one to three wins on these particular maps, despite
its small positive estimate over all 2,560. Pooling the repeats would
give these maps extra weight.

### What to optimize against Firaxis

The restored T11 games with the same victory settings put a rival
Science win at median t188 on Science assignments and t186 on Culture
assignments. The primary simulator controls give t186 and t185.
The closeness of these deadlines hides an important difference.
At t100 the Science controls averaged 120 Production against 86
in the live cohort. Culture controls averaged 37 Faith per turn
against nine. The largest known rival by city count averaged under
six cities in both simulations and nearly nine in the live games.
These differences limit how well a win estimate transfers.

* **Science** has the better individual lead. Test freeing the
  Campus slot only on this assignment, tracking t100 Production,
  Rocketry by t150, time from launch to the first acceleration and
  first Science victories. Count any-route victories and survival
  alongside them. Removing the line from
  [the Science list](../../deploy/lane-force-on/science.txt) alone
  would leave the rule on through the
  [shared list](../../deploy/live-force-on.txt). Removing it globally
  would change other seats, including Culture.
* **Culture** should retain the existing Holy Site priority. Track
  first concerts, the visitor gap to the leading defender and how
  often a seat already halfway there closes the gap. The window
  helped the middle of the race. There is little evidence yet for
  making it the default. Keep the broad group out.

The simulation pins precede later changes including Space Race
project accounting (#7264) and concert venues (#7126). This study
makes no claim of a win gain on those builds or in a live game.

## Repeat the analysis

From a checkout containing the [archive](2026-12-12-victory-gene-recovery.evidence.tar.xz),
run the following with Python 3.11 or later.

```sh
tmp=$(mktemp -d)
tar -xJf docs/eval/2026-12-12-victory-gene-recovery.evidence.tar.xz -C "$tmp"
E="$tmp/victory-gene-recovery"
export PYTHONPATH="$PWD/tools:$E"
python3 -B "$E/audit.py"
python3 -B tools/victory_gene_recovery.py compare \
  "$E/paired/confirm/science/base.jsonl" \
  "$E/paired/confirm/science/no_campus-claims-the-free-slot-2.jsonl"
```

Read `$E/README.md` for source verification and replay instructions.
`$E/design.md` records the sequence of choices and the distinct map
sets. `$E/paired/confirm/comparisons.csv` gives the four main rows.
The archive SHA-256 is
`e593f68a57c9ec002432f32f6377010a2c6a710440b3febddf50fe9ceb65acf6`.
