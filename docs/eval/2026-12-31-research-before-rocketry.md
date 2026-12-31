# Research before Rocketry

_2026-12-31 · Online speed, six players on Continents_

## What was asked

In [Mastering the Midgame](https://www.youtube.com/watch?v=z2IctrOY0sU&t=3643s),
Herson weighs Research Labs against Tanks. If the empire can defend itself,
he wants the Labs working early enough to help with the rest of the tech
tree. He also checks whether more Labs will exhaust Coal and considers
switching a plant to Oil. His [Oxford example](https://www.youtube.com/watch?v=z2IctrOY0sU&t=4564s)
uses two free technologies to save turns. The
[indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate these examples. The demonstration uses BBG. The measurements
below use the rules and offers of each game.

Where does the Science seat lose research? Does it reach Chemistry late,
wait to build the Labs, or leave them without Power? Can the seat buy fuel
without giving up a good sale? Which of its existing rules win more games?

## How it was measured

### Recorded games

Take every original recording in ledger `d5a06633` from December 1 through
30 UTC with six players on Small maps, Online speed, Deity rivals
and Science as the assigned target. The map script was `Continents.lua`.
Keep the 67 starts from December 11 through 30 for development and the 151
from December 1 through 10 for a separate check. Exclude continuation files.
Keep the available turns from two unfinished starts in the first set and
nine in the second. Two early exits contributed no boards from turn 32 on.

Use the first nonterminal frame zero per turn from turn 32 onward for
milestones and Power. Count a Lab once per city per turn while unpillaged.
A powered Lab is one in a fully powered city. For the yield comparison,
match the same city ID and coordinates on consecutive turns where Power
changed. Keep the building list, pillage, district status, population,
established governor types and happiness multiplier fixed. Read the Lab
line from the host's Science breakdown on both turns. Repeat visits to
one city are correlated. The comparisons measure the value of having
Power and cannot say which purchases would deliver it.

The recorded seats span several builds and settings. Diplomatic victory
was available in 22 and 52 starts respectively. Of the 11 and 29 recorded
wins, only one and seven were Science victories. Compare proposed orders
on identical boards to isolate the code change.

### Planner and trade controller

Build the same `civvis_orders` at `8957220169670fe442c36248a532fc669348b05b`
three ways. Keep the original, try billing every unit of recurring Coal at
the usual trade priority, then defer only the extra requests until the
market has had its turn. Use one chronological process per recording per
build with the same live Science rules. Feed each the events through the
current decision, including later frames in the turn. Compare ordered
requests with prior order receipts filtered out. Replay uses the original
next board regardless of the orders proposed.

Separately, link plain Coal requests to the responding rival and request
turn. A verified buy order can mean the controller opened a session. Count
a close separately. Run recorded response terms through the Lua 5.1
session fixture before and after the change. Only in a second step inject
a matching adjusted reply to exercise the acceptance path.

### Paired games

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

## What it measured

### When the Science seat gets the Labs

Each cell counts starts reaching the milestone and gives the median turn
among those starts. The groups shrink at different rates. In particular,
subtracting two column medians would give the wrong delay.

| First observed | Dec 11–30 · 67 | Dec 1–10 · 151 |
| --- | ---: | ---: |
| Education | 59 · 77 | 146 · 75 |
| University or Madrasa | 51 · 96 | 128 · 91.5 |
| Chemistry | 41 · 144 | 101 · 143 |
| Research Lab | 31 · 150 | 82 · 148.5 |
| Powered Lab | 25 · 150 | 71 · 148 |
| Rocketry | 32 · 150 | 90 · 146.5 |
| Spaceport | 21 · 162 | 58 · 157 |
| Earth Satellite | 20 · 164.5 | 50 · 160 |
| Moon Landing | 14 · 167.5 | 42 · 166.5 |
| Mars Base | 12 · 176.5 | 30 · 174 |
| Exoplanet Expedition | 7 · 182 | 15 · 186 |

Within games, Chemistry to the first Lab took a median five and six turns.
Universities followed Education by 16 turns in both sets. Oxford appeared
in the build menu in five and 15 starts. At the first offer, the quickest
city quoted a median 21 and 19 turns. No first frame showed it under
construction or completed. A blanket Oxford order would commit a busy
city for a substantial part of the remaining race.

### Power on the board

| Observation | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Observed turns | 8,981 | 20,649 |
| Lab city-turns | 3,783 | 12,441 |
| Unpowered Lab city-turns | 1,833 | 5,311 |
| Turns with any dark Lab | 657 | 1,863 |
| At least two dark Labs within six tiles of one active Coal plant | 250 | 618 |
| Low stock and a recurring shortfall missed by counting only unmet Power | 33 | 114 |
| Also a peaceful seller listing at least 10 Coal | 28 in 4 games | 114 in 20 games |
| Same two or more Labs still dark three turns later | 21 of 27 seen | 81 of 99 seen |

The recurring shortfall and seller filters require at least 100 Gold, nonnegative income and
fewer than 10 Coal. Coal income must be positive and cover the remaining
shortfall but fall short of the recurring load. Count each covered city
once, even under two plants. Subtract free Power and skip a city powered
by its project. Round each city's remaining demand up in units of four
Power per Coal. The game's `Expansion2_Resources.xml` gives Coal four
Power and `Expansion2_Buildings.xml` gives the Lab five powered Science.
All 126 follow-up boards with a reading at three turns still had fewer
than 10 Coal. These windows overlap. A seller's inventory gives no price.

In 102 and 247 matched changes of Power, the Lab's own contribution
was higher with Power every time. The median gap was 5 Science in both
sets. Median whole-city differences were 5.5 and 5.25. Of these changes,
52 and 53 involved a project supplying Power. City output can change
for other reasons. In Longxi in `20261229T042750Z`, leaving Industrial
Zone Logistics for a Settler between turns 154 and 155 coincided with
the Lab falling from 14 to 9 and city Science from 35.75 to 30.25.
A powerless city may need a plant, grid coverage or a project. Only
a fraction of the outages met the Coal purchase test.

### What changed in the orders

In `20261216T081546Z` on turn 146, the treasury held 376 Gold, Coal
stock was zero and four Coal arrived per turn. Four would have covered
only the remaining shortfall. Keeping all covered cities powered would
have taken seven. Three Labs were dark in range. The revised planner
asked a peaceful rival for the 15 Coal it listed, up to 495 in trade value.

The first attempt let extra requests compete with existing trades. On
turns 146, 149 and 170 of `20261229T042750Z` they replaced two offers
of Niter and one of Salt. On those turns the recorded
host sent acceptance for sales of those resources valued at 176, 325 and 150
Gold. The original and final planners both kept all three offers.

[The revised planner](https://civvis.ai/github/pull/13295) keeps the
ordinary priority for an immediate shortfall. Only the extra requests
wait until other deals, including the market, have had their turn.
An active Oil or Nuclear plant keeps the conservative shortfall test
because the source of each delivery is ambiguous. The late check for
an identical refused order stopped three further requests that would
have bypassed the cooldown.

| Decision comparison against the original | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Decisions replayed per build | 27,833 | 64,369 |
| First attempt, added Coal requests | 4 | 22 |
| First attempt, omitted sales / Coal requests | 3 / 0 | 0 / 2 |
| Final, added Coal requests | 1 | 13 |
| Final, omitted sales / Coal requests | 0 / 0 | 0 / 1 |
| Games with a final difference | 1 | 9 |

Every final addition was on the first frame with two to four unpowered
Labs in reach of one plant. Each seller was at peace and listed enough
for the requested 15–20 Coal. In `20261204T084335Z` two earlier requests for 20
to rival 4 appeared on turns 155 and 158. One later identical request
on turn 164 disappeared. Removing just the named Coal differences left
every ordered list identical. The 669 active rules also matched across
all recordings and both builds.

For 12 of the 14 proposed purchases there was a recording three turns
later. All 12 had zero stock, 11 still had two or more of
the same Labs dark and all 12 had at least one. Historical play follows
its own orders. This is a check on which shortages persisted.

Turning explanations off reproduced all 5,002 decisions in the ten
changed games and the game with the protected sales. On the 397-frame
sales recording, six alternating pairs of whole processes gave a change
of −0.03% ± 0.06% in retired instructions and −1.06% ± 0.82% in cycles
(mean log ratio times 100, one standard error). This sample shows no
clear change in compute cost.

The first attempt also exposed a bad range check. On turn 158 of
`20261205T033921Z`, Knossos had a pillaged Coal plant in an intact
Industrial Zone. Its reach included Rhodes and Sparta. Each working
plant could reach only one dark Lab. The revised market priority had
already prevented that purchase. [The plant check](https://civvis.ai/github/pull/13338)
now excludes the damaged plant itself. Both Coal and Oil tests requested
20 units while damaged before the fix. They now wait for repair. Adding
this guard changed no outgoing orders across the same 92,202 decisions,
including 11,006 in the 23 recordings with a damaged plant.

### What a verified request buys

| Recorded buy event | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Plain Coal requests | 40 | 44 |
| Verified orders | 35 | 43 |
| Matched replies, all refusals | 39 | 43 |
| Over the ceiling | 30 | 26 |
| No positive price | 6 | 16 |
| Within budget at a positive price | 3 | 1 |
| Recorded deal closes | 0 | 0 |

China in `20261229T042750Z` asked for 20 Coal on turn 158. The reply
priced it at 3 Gold plus 5 per turn. The controller values recurring Gold
at 25 times the rate, giving 128 against a ceiling of 620. The next two
affordable prices were 300 and 231. In the earlier set, turn 185 of
`20261208T232304Z` returned 249 against 615.

Across 82 recorded sets of terms the controller used to drop all 82.
[The session change](https://civvis.ai/github/pull/13299) kept just
these four open, with no payment and no new bid. Injecting a matching
adjustment then closed each exactly once. An over-budget offer, a smaller
lot or an incomplete reading failed. These four replies came from two
games. No recording shows whether a rival would have followed the
refusal with a usable adjustment had the session stayed open.

### Wins on matched maps

Changed counts paired games where a recorded game field differed after
excluding run index, genome and timings. Wins and Science wins are counts
out of 300. Gains and losses count the maps where the winner changed
between the tested seat and a rival. The change is in percentage points.

| Profile | Rule | Changed | Block 1 | Block 2 | Wins | Science wins | Gains / losses | Change, pp | Exact p | Holm p |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Mixed | Chemistry | 28 | 66 → 66 | 60 → 59 | 126 → 125 | 0 → 0 | 1 / 2 | −0.33 ± 0.58 | 1.0000 | 1.0000 |
| Mixed | Buildings | 169 | 71 → 66 | 62 → 60 | 133 → 126 | 0 → 0 | 12 / 19 | −2.33 ± 1.85 | 0.2810 | 1.0000 |
| Mixed | Power | 0 | 66 → 66 | 60 → 60 | 126 → 126 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | 1.0000 | 1.0000 |
| Science | Chemistry | 84 | 80 → 87 | 88 → 83 | 168 → 170 | 168 → 170 | 11 / 9 | +0.67 ± 1.49 | 0.8238 | 1.0000 |
| Science | Buildings | 53 | 79 → 80 | 90 → 88 | 169 → 168 | 169 → 168 | 4 / 5 | −0.33 ± 1.00 | 1.0000 | 1.0000 |
| Science | Power | 0 | 80 → 80 | 88 → 88 | 168 → 168 | 168 → 168 | 0 / 0 | +0.00 ± 0.00 | 1.0000 | 1.0000 |

The mixed baseline won 125 times by Diplomacy and once by Religion.
Only 38 of its 300 maps assigned Science to the seat. The comparison
tool flagged differences from live play. By turn 100 the simulated
seat had met 4.22 rivals against 3.72 in the reference games and 88%
survived against 67%. This limits transfer to live play.

In the Science profile all 168 baseline wins were Science victories.
Earlier Chemistry gained seven wins in the first block and gave five
back in the second. Campus building priority lost one win overall.
Power changed zero game records in either profile. A zero there gives
no evidence about the value of actually supplying a Lab with Power.

### Economy and cost

Snapshot values are per-turn Science, known technologies, cities and
per-turn Production, in that order. Changes use only the paired sample
still observed at each turn.

| Profile | Rule | Pairs at 100 | Science | Techs | Cities | Production |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | Chemistry | 300 | +0.05 ± 0.04 | −0.01 ± 0.01 | +0.00 ± 0.00 | +0.21 ± 0.17 |
| Mixed | Buildings | 300 | +0.46 ± 0.48 | +0.03 ± 0.04 | −0.04 ± 0.04 | −0.17 ± 0.83 |
| Mixed | Power | 300 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 |
| Science | Chemistry | 300 | +1.69 ± 2.04 | +0.05 ± 0.08 | −0.04 ± 0.03 | −1.41 ± 3.74 |
| Science | Buildings | 300 | −1.00 ± 1.38 | −0.01 ± 0.04 | −0.02 ± 0.02 | −2.16 ± 1.78 |
| Science | Power | 300 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 |

| Profile | Rule | Pairs at 150 | Science | Techs | Cities | Production |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | Chemistry | 251 | −0.00 ± 0.36 | −0.03 ± 0.03 | +0.00 ± 0.01 | −1.07 ± 0.83 |
| Mixed | Buildings | 247 | −2.86 ± 2.29 | +0.09 ± 0.14 | +0.04 ± 0.10 | −0.42 ± 3.98 |
| Mixed | Power | 252 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 |
| Science | Chemistry | 211 | +3.37 ± 4.71 | −0.04 ± 0.13 | −0.01 ± 0.06 | +3.36 ± 8.04 |
| Science | Buildings | 216 | +1.81 ± 2.89 | −0.06 ± 0.08 | +0.02 ± 0.04 | −1.01 ± 4.41 |
| Science | Power | 218 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 |

Survival is counted at the end. City and civilian losses are per game.
CPU and elapsed time give 100 times the paired mean log ratio per turn.

| Profile | Rule | Survived | Cities lost | Civilians lost | CPU per turn, % | Time per turn, % |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | Chemistry | 209 → 208 | +0.01 ± 0.03 | +0.01 ± 0.04 | −0.18 ± 0.74 | −0.24 ± 0.75 |
| Mixed | Buildings | 206 → 209 | −0.04 ± 0.08 | +0.00 ± 0.14 | +6.58 ± 0.64 | +6.73 ± 0.65 |
| Mixed | Power | 209 → 209 | +0.00 ± 0.00 | +0.00 ± 0.00 | −9.45 ± 0.63 | −9.63 ± 0.64 |
| Science | Chemistry | 291 → 290 | −0.07 ± 0.05 | −0.14 ± 0.12 | +2.50 ± 1.95 | +2.45 ± 1.99 |
| Science | Buildings | 290 → 291 | +0.00 ± 0.03 | +0.04 ± 0.08 | −1.57 ± 0.23 | −1.49 ± 0.24 |
| Science | Power | 291 → 291 | +0.00 ± 0.00 | +0.00 ± 0.00 | −1.06 ± 1.96 | −0.96 ± 2.00 |

Treat these timing differences cautiously. The mixed Power comparison
shows a substantial timing difference even with identical outcomes and
traces. The hosted runs used separate jobs for groups of games.
The protocol paired maps without controlling which machine ran each arm.

## What was decided

Keep the existing research, production and Power defaults. No switch
showed a reliable win gain across the two blocks. The separate native
changes address three specific failures. Count the fuel already spent
powering other cities, exclude damaged plants and allow one matching
price correction within an existing Coal session. Keep the defense,
reserve, cooldown and market checks.

Look for at least ten qualifying requests over the next 200 Deity
Science starts. Link each to a response, a close, stock movements,
powered Lab turns and Science. Check missed sales and attacks on the
same turns. A verified order alone cannot establish delivery. A larger
controlled sample would be needed to claim an effect on win rate.
