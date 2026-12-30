# How much growth can the opening afford?

_CIVVIS strategy review · December 29, 2026_

**The clearest improvement is in the decisions the AI can carry out. The tests did not establish a higher win rate.** The changes let Builders finish repairs, stop a garrison walking out of a breached city to chase a Missionary, and keep early Gold available when a city already owns comparable idle land. Of 43 verified purchases affected in replay, 40 went unworked for the next ten turns in the recorded games. The changed plans do not prove that the Gold would have been saved.

The strongest warning concerns Science. The assisted Science benchmark gave the seat a median 529.9 Production per turn at turn 100. In the six recent recorded Science games still holding a city it was 122.5. An opening defence choice changed none of 800 assisted games and 297 of 300 without assistance. Giving Campuses and Libraries priority gained 1.21 technologies by turn 60 in a pilot. By turn 100 the lead had vanished and the seat was down 55.65 Production per turn.

The full comparison includes **18,780 matched pairs** across **103 comparisons** on **11,372 distinct seed values**. These came from 30,784 game records in 50 experiments. Several changes shared the same control, and 632 seeds were used in two experiments. No pooled win rate is meaningful. The check on six corrections together produced two losses and no gains over 160 pairs. Inspect [the two losses and their replays](#testing-the-corrections-together). The 104 recorded games used for the two-controller comparison are a separate source of evidence.

For the practical conclusions, go to [the decisions](#what-was-decided). The supporting sections cover [the Science gap](#where-the-science-seat-falls-behind), [districts](#buildings-and-district-choices), [Builders](#builders-and-resources), [trade](#routes-and-gold), [defence](#protecting-the-opening) and [reproduction](#reproduction-and-evidence).

## What was asked

Can a Science seat win more often by timing its Builders for Serfdom, feeding cities about to earn a district slot and letting its strongest city build an Industrial Zone? How much room is there for these investments when the first siege arrives?

The questions come from Herson's [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ&t=4363s), [midgame guide](https://www.youtube.com/watch?v=z2IctrOY0sU&t=514s) and [discussion of growth](https://www.youtube.com/watch?v=UfRggDDyj7o&t=70s). The [opening notes](https://www.youtubesummary.com/summary/L86-YHkfxbQ), [midgame notes](https://www.youtubesummary.com/summary/z2IctrOY0sU) and [indexed transcripts](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru) helped locate the examples. The guides use multiplayer balance changes. The tests use the costs, boosts and ability to change policies in the game being played.

## How it was measured

At ledger `05096164` through 2026-12-29 05:24 UTC, the six-player Continents Deity seat won **23 of 42** games. Rivals won 13 by Science. Of seven Science assignments the seat won one by Diplomacy and lost all five with Diplomatic victory off. Five faced RHAI, one the stock opponents and one the AI fix. The versions and active rules varied. These games locate decisions to test. They cannot measure the effect of the changes.

Use `python3 tools/live_status.py --ref 05096164` and the 40 available histories in this cohort. Read the first observation per turn for yields, units and ownership. For replay, use each recording's lane and the checkout's corresponding live flags. Stream the events through `civvis_orders --serve --fresh-board` in order, as in `tools/live_decisions.py`. An isolated decision uses the event prefix through that frame with `--turn`. This can lose the planner's knowledge of which queues it started. Neither replay changes the next host observation.

In the simulator each comparison keeps the map, seat, target and five rivals fixed. Confirm the genome and match the seed and game index. A gain is a loss that became a win. A loss is a win that went away. The win change in percentage points is 100 times their difference divided by all paired maps. Each ± is one standard error from the paired differences. Inspecting many choices can produce a striking result by chance.

The earlier check covers 64 other six-player Continents Deity games from December 15–22 that reached at least turn 90. It excludes continuations and repeated openings. It is a test of how well findings hold in an older period. Requiring 90 turns excludes some early defeats. The live records contain individual decisions, the host’s replies and observations of the next turn. A verified order, a completed build and a victory answer different questions.

Use Online speed, six civilizations, a 74 by 46 Continents map, nine city-states and a limit of 250 turns. RHAI v5 here means the CIVVIS approximation to five opponents. **Mixed** uses 635 shared rules, assigns a mix of targets and allows all victories. **Assisted Science** uses the Science list and gives the measured seat the level 2 bonus. **Unassisted Science** removes that bonus. Diplomatic victory is disabled in both Science settings. Religion stays enabled in all three. Revisions, exact rule changes, map counts, wins and uncertainty are in [the comparison table](comparisons.csv). The per-run manifests retain the settings and first seeds. A comparison against a different baseline is identified in the table.

In the tables, the arrow always reads from the tested control to the change described. For a removal, this reverses the sign of an official ON-minus-OFF report. Such a report may also use score and winning margin. The named outcome here is a win by the measured seat under any allowed victory condition. Report victories by type separately where they explain the result. The unit of comparison is a matched pair of games on the same start. Ten-turn snapshots do not establish the exact turn of an event. A turn-specific average uses only pairs with observations there.

A run with three alternative rules and one control generates three comparisons per map. Use each independently. Never tally those as three independent controls. For a gain count G, loss count L and N maps, the win change is 100 × (G − L) / N. The paired standard error can be zero if nothing changes. The conservative 95% intervals in the CSV allow for unseen effects even then. Take 97.5% two-sided Clopper–Pearson intervals for the discordance rate q and, conditional on discordance, the fraction p of gains. With no discordance let p range from zero to one. Evaluate 100 × q × (2p − 1) at the four corners. These are marginal intervals, without an adjustment across tests. The paired exact probabilities for wins condition on G + L. No test alone authorizes changing the active set of rules.

Each performance comparison uses log ratios of CPU or elapsed seconds per simulated turn, multiplied by 100. The log scale is close to percent for small changes. Background load, different game lengths and the mix of early and late turns make these estimates noisy. The separate controller cost check holds recorded decisions and length fixed, reverses the order of the binaries on a second pass, and compares retired instructions along with elapsed time. The controller still sees only what the seat saw. Opponents’ hidden technology and full outcomes appear only in offline evaluation of simulated games.

## Where the Science seat falls behind

### How close the simulations come to the recorded economy

At turn 60 the seven recorded Science seats had a median of four cities, 19 citizens and 39.4 Production. On the assisted Science profile the corresponding medians are seven, 39.5 and 177.0. This gap grows. The level 2 bonus can change which bottlenecks matter.

| Turn 100, seats still playing with a city | Observed / started | Cities | Citizens | Production | Science | Culture | Routes | Production per citizen |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Recorded Deity, all targets | 37 / 40 | 7 | 39 | 105.7 | 43.3 | 36.8 | 2 | 2.9 |
| Simulated mixed | 516 / 600 | 6 | 37 | 91.1 | 41.6 | 31.4 | 3 | 2.5 |
| Recorded Deity, Science | 6 / 7 | 7.5 | 47.5 | 122.5 | 68.3 | 45.5 | 3.5 | 3.3 |
| Simulated Science without the seat bonus | 55 / 64 | 5 | 38 | 95.1 | 47.5 | 26.4 | 3 | 2.6 |
| Simulated Science with the seat bonus | 596 / 600 | 9 | 82 | 529.9 | 189.9 | 118.7 | 7 | 6.3 |

Each column is a median across games. Calculate Production per citizen within each game first. The recorded entries use the 40 available histories in the 42-game cohort. The mixed and assisted rows use the baseline arms of the two Industrial Zone checks below. The unassisted row uses the 32-map baseline batches starting at 1862920000 and 1862925000, with the same list of 647 rules, at revisions `5edb512d6e` and `765837a484` respectively. Select the Science profile and omit `--seat-cheat-level 2` from the generated game arguments. These are different cohorts. This comparison describes the scale of the economies and cannot measure the effect of a single rule.

### The gap to the first satellite

By turn 60 the seven recent Science seats were already a median 14 technologies behind the most advanced rival they knew. Four had met just one rival, three had met two. In the twelve earlier Science games the median gap was 12. At turn 100 the surviving seats trailed by 16.5 and 18 technologies, respectively. Take the highest technology count visible to the seat at the first frame of the turn and subtract it from the seat's own count in that game before finding the median. Unmet opponents could make the deficit larger.

The unassisted controls for Machinery, repairs and the garrison cover three groups of 64 maps. They reproduce the scale of that early deficit. By turn 60 the median deficit to the leader of all five simulated rivals in each group was 16 technologies among seats still holding cities. By turn 100 the deficits were 21, 22 and 21. Of 192 seats, 15 launched a satellite and none beat every rival to it. Rivals won 156 by Science, 35 by Culture and one by Religion. The corresponding assisted controls trailed by eight technologies in all three groups on turn 60. Of those 320 seats, 287 launched a satellite and 136 launched first. These are separate map samples. Full rival results are available for evaluation only.

This changes how to choose experiments. A later launch can still win in assisted play. In unassisted Science a faster launch sequence alone would reach few of the losing positions. Use early technology progress, growth and cities retained alongside wins when checking a proposed change. A victory claim needs to survive that difference in settings.

A separate 32-map unassisted pilot did contain a win. At seed 1862920003 on `5edb512d6e`, Australia reached six cities and two active routes by turn 60, nine cities and six routes by turn 100. America launched its satellite on turn 135 and Australia on 142. Australia's expedition launched on turn 167, four turns ahead of Poland. It won by Science on turn 191. Removing `early-route-feeds-production` on the same start raised turn 100 Production from 249 to 351 and brought the expedition forward to turn 162. A rival won by Culture on turn 168. A faster expedition alone cannot measure the chance of winning.

### Which rules close the early research gap?

The largest increase in completed technologies at turn 60 came from letting Campuses and Libraries go ahead of other claims. In the 72-map assisted Science pilot from 1862905000 at `5edb512d6e`, 39 seats knew more technologies, 14 knew fewer and every seat still had a city. The time saved came at the cost of growth and defence. Wins went from 38 to 35, with four gains and seven losses.

| Turn | Pairs | Technologies | Cities | Population | Science | Production | Military |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 40 | 72 | +0.42 ± 0.12 | −0.22 ± 0.08 | −0.18 ± 0.22 | +6.95 ± 0.97 | −2.15 ± 1.16 | −11.03 ± 4.88 |
| 60 | 72 | +1.21 ± 0.26 | −0.36 ± 0.14 | −2.00 ± 0.49 | +6.70 ± 2.17 | −19.61 ± 4.20 | −41.29 ± 13.30 |
| 100 | 72 | −0.12 ± 0.37 | −0.43 ± 0.19 | −7.51 ± 1.60 | −9.23 ± 6.99 | −55.65 ± 19.91 | −12.46 ± 27.81 |

This comparison emerged from looking across all 103 contrasts. Take the paired difference in the seat’s completed technologies at turn 60. Every game with both counts enters. There were 0 pairs without both. For each contrast, compare the absolute sum to all ways of assigning plus or minus signs to those magnitudes. The two-sided probability assumes exchangeable signs under no effect. Apply Holm’s correction across this one outcome, retaining repeated controls and inert tests. The following comparisons have an adjusted probability below 0.05.

| Trial | Change | Techs at 60 | Both still hold cities | Net seats with a city | Adjusted p |
|---|---|---:|---:|---:|---:|
| armed-whole | Remove outgunned-seat-opens-armed | +0.25 ± 0.05 | +0.27 ± 0.05 | -6 | 2.168e-05 |
| early-scout | Add science-campus-and-library-pass-the-claims | +1.21 ± 0.26 | +1.21 ± 0.26 | +0 | 0.001436 |
| armed-unassisted | Remove outgunned-seat-opens-armed | +0.41 ± 0.10 | +0.47 ± 0.10 | -2 | 0.004185 |
| feud-science | Add science-feudalism-for-builders | -0.14 ± 0.04 | -0.14 ± 0.04 | +0 | 0.04467 |

The fourth column restricts the mean difference to maps on which both seats held a city. A rule can change whether a seat qualifies. The fifth column includes all pairs. None of the repeated rule tests gained a full technology on average, gained in both blocks and kept as many seats alive with a city. The search is exploratory. Neither a small probability here nor a better technology count proves a victory benefit. See `technology-60.csv` for all contrasts.

### Spending the first turns on Settlers and Scouts

Herson's [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ) pairs the first two Settlers after scouting. Its multiplayer settings make losing a Settler less costly than it is here. Count the first sight of each new mobile Settler after the capital stands. Count the first turn with each city total, including any conquest. Read the first frame of each turn through turn 60.

| Seats | First new Settler | Second new Settler | Two cities | Three cities |
|---|---:|---:|---:|---:|
| Recent, all 40 | 14 (40) | 24 (39) | 18 (40) | 31.5 (38) |
| Earlier, all 64 | 14 (64) | 25 (64) | 19 (64) | 34 (60) |
| Recent, seven Science | 14 (7) | 24 (6) | 18 (7) | 31 (6) |
| Earlier, twelve Science | 13.5 (12) | 21.5 (12) | 18.5 (12) | 28 (12) |

Each entry gives the median turn and the number of seats reaching it. The Science groups are subsets of the two larger groups. In the recent seven, the largest delay came in England's game on December 24 at 20:48 UTC. London started a second Settler by turn 15. The city kept 19 of 55 Production invested from turns 18 through 37 while completing other work, including Archers. Both neighbours had at least twice England's military strength on turn 18. Kongo went to war by turn 48. On turn 54 twelve of its units were visible and Russia was also at war. Only London remained on turn 60. Committing to a second Settler unconditionally would have ignored a visible danger.

The guide also distinguishes a batch of Settlers from one that is almost ready when choosing Colonization. Require an available policy, a free change still unused at the first frame and the same quoted Settler work at the last frame. In the 40 games, the seat held the card on nine of twelve turns with multiple Settlers and on ten of thirteen with just one due in one turn. The earlier results were 23 of 30 and 11 of 18.

Of the single-turn cases the seat **added** Colonization three times in the 40 games and twice in the 64. All five produced a new Settler in that city next turn. In Tyre another Settler was in production on each of the next six turns. In Paris five turns with no Settler at any city's head came next, then four with a Settler. At Wak Kab’nal the card sat through two more turns with no Settler at the front. Those cases have different opportunity costs. A blanket change on a one-turn quote would miss the next batch. Check the city's next build and the next chance to change cards first.

## Buildings and district choices

### Can the city reserve a cheaper district and return to its Builder?

In the [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ), Herson places a Commercial Hub, fixes its price, then returns to a Builder. This is a promising way to limit the cost of an early district. It also occupies a slot and a tile before the city needs the district.

Check the ordinary Campus, Commercial Hub, Harbor and Industrial Zone through turn 100. Match each new unfinished district to the host’s verified production action for its city and type on that turn or the previous one. Require a second turn with a quote for the same site to check the lock. The quoted price stayed constant for all 569 foundations seen on multiple turns.

Now give the analysis hindsight. Look up the first earlier menu offering the same district in the same city on the tile that was eventually used, with no prior investment. Compare that price with the quote at the actual foundation. A positive difference means the earlier quote was lower.

| Recordings | Verified foundations | Rechecked prices | Earlier same-site offer | Median wait | Median price increase | Earlier cheaper / dearer | Earlier tile in use |
|---|---:|---:|---:|---:|---:|---:|---:|
| Recent 40 | 245 | 238 | 211 | 15 turns | 12 | 177 / 6 | 57 |
| Earlier 64 | 340 | 331 | 309 | 13 turns | 10 | 255 / 2 | 88 |

At Thebes on December 23, the Campus site at (18, 11) cost 44 on turn 31 and 46 when the city took it on turn 33. At Ephesus in the game starting December 29 at 05:14 UTC, the Commercial Hub quote went **down** from 80 on turn 81 to 57 on turn 98. Choosing one district earlier can also affect the price of others. The price differences cannot be added up as savings.

Could the AI have known what to reserve? At each city's first eligible `produce_next` for each district through turn 90, require the exact tile in the current menu and no placement or investment. Use the controller with the six corrections. Check the recorded game for ten more turns. The host treats the hint as a choice for the next time the queue becomes empty. It makes no placement then and there.

| Recordings | First eligible hints | Same district and tile | Same district elsewhere | Another district only | None | Incomplete |
|---|---:|---:|---:|---:|---:|---:|
| Recent 40 | 167 | 33 | 27 | 71 | 34 | 2 |
| Earlier 64 | 251 | 30 | 32 | 91 | 92 | 6 |

Most hints arrived a turn before the current build would finish. For 15 recent and 14 earlier hints, the city placed that district on that tile the next turn. Both groups had a median price change of zero. In 14 of 33 and 20 of 30 same-site matches within ten turns the city worked the tile during the wait. Restricting the sample to hints whose city, turn and district agreed with an actual `build_hint` event left 27 matches in 136 recent hints and 21 in 177 earlier ones. The event does not certify the coordinates. The two controllers can also make different plans. Historical agreement alone cannot establish which site is better.

Keep the price evidence. Do not turn a one-turn build hint into an irreversible placement. A stronger test would name the site earlier, check whether it replaces a productive tile and measure the use of the last specialty slot. It would need separate host receipts for the foundation and the resumed build.

### Why a Monument test gave two different answers

Herson recommends an early Monument for Culture. On 96 assisted Science maps, removing the Science queue preference cut wins from 54 to 42. On a later build removing it did nothing. [The other Monument rule](https://civvis.ai/github/pull/12310) now covers the same Science queue choice. A one-rule test cannot measure that choice while its other trigger is present.

At `e70964e73e` try all four combinations on two blocks of 300 assisted Science maps starting at 1868700000 and 1868800000. Leave the other 645 choices the same. With one or both triggers on, all game and rival rows agreed except for the tested genome and timing. In the seven recorded Science histories either trigger yielded the same 2,459 decisions as both. Removing both changed 201 frames across six games.

| Science trigger | Adaptive trigger | Wins in first block | Wins in second block | Total |
|---|---|---:|---:|---:|
| On | On | 162 | 148 | 310 |
| Off | On | 162 | 148 | 310 |
| On | Off | 162 | 148 | 310 |
| Off | Off | 141 | 151 | 292 |

Removing both cost 79 wins and gained 61 across the same 600 maps. The change was −3.00 ± 1.97 percentage points. The screen reported `sign-flip`. Culture fell by 1.59 ± 0.51 per turn at turn 60 and the number of completed civics fell by 0.72 ± 0.04. By turn 100 there were 0.45 ± 0.14 more technologies. Yet Culture defeats went from 68 to 85, Religious defeats from two to six and Science defeats from 220 to 217. There is a reason to keep the Culture priority. The two blocks disagree on how much it contributes to wins.

### Does a fast opening pay for an Industrial Zone?

The [midgame guide](https://www.youtube.com/watch?v=z2IctrOY0sU&t=514s) weighs a quick Campus against production infrastructure. The existing rule can give an Industrial Zone first claim on a productive city's queue. On the first 600 assisted Science maps, removing it cost 12 wins in the 271 empires with at least three cities and 35 total Production on turn 20. In the other 329 it gained nine. That apparent difference of −7.2 ± 2.5 percentage points was found while studying the results.

Keep that definition unchanged on two fresh blocks of 500 assisted Science maps from seeds 1868500000 and 1868600000 at `e70964e73e`. Require every trace through turn 20 to agree within its pair. The test for a conditional strategy required the same direction in both blocks, opposite effects on wins in the two groups and a gap larger than twice its standard error. Here wins go from the existing priority to its removal.

| Maps | Fast openings | Other openings | Difference in win changes (pp ± SE) |
|---|---:|---:|---:|
| First 600, exploratory | 156 → 144 / 271 | 140 → 149 / 329 | −7.2 ± 2.5 |
| First fresh block | 144 → 139 / 242 | 106 → 106 / 258 | −2.1 ± 2.7 |
| Second fresh block | 129 → 128 / 229 | 109 → 101 / 271 | +2.5 ± 2.7 |
| Both fresh blocks | 273 → 267 / 471 | 215 → 207 / 529 | +0.2 ± 1.9 |

The split failed to repeat. On the fresh maps, dropping the priority also cost 5.4 ± 3.0 Production in the fast group and 4.3 ± 2.8 in the other by turn 100. Leave the existing claim in place. Neither the fast-start cutoff nor an empire-wide override is supported.

### When a scientific city-state is available

Herson's midgame example has no scientific city-state to lean on. On turn 100 in the recordings, two of six surviving Science seats in the recent sample, and four of twelve in the earlier one, had a Library and could send to a scientific city-state. In all six cases the seat already had at least three envoys at one. Map the host IDs to the roster first. The host ID for Mitla is still `PALENQUE`.

Across these 19 Science openings through turn 125, on only six first observations of a turn could the available envoys cross a scientific tier for which the seat already had the matching building. Check the thresholds of one, three and six against Libraries, Universities and Labs. Only two of these turns had verified placements elsewhere with none to a scientific city-state. In both, the visible suzerain changed to the seat on the next turn. Two envoys went to Rapa Nui in China on turn 84 and two to Vilnius on turn 125 of `civvis-20261223T152003Z`. They won control of a cultural city-state. These records offer little support for changing the allocation.

## Builders and resources

### The civic can arrive before there is work for the card

Herson prepares Builders before the civic that unlocks Serfdom. In the model, Serfdom adds two charges when a Builder is created. All six Science seats that reached Feudalism had already taken Recorded History and Divine Right. They took 21 to 33 turns after Defensive Tactics to get there. In that interval 26 new Builders with three or four charges appeared on a city that had been training one at the previous turn's final observation. The queue match makes the timing worth testing. It does not establish how the unit arrived.

[The optional rule](https://civvis.ai/github/pull/12289) advances Feudalism after Political Philosophy with three cities, no immediate threat and no recovery plan. It keeps the existing check for a Builder due to finish and a free policy change. On the first board with Defensive Tactics it changed six of seven isolated proposals from Drama and Poetry to Feudalism. The one-city seat, seven opening controls and six boards with Feudalism already known kept all their orders. Only the two December 29 recordings provided an explicit Feudalism offer. Older boards reconstruct it.

In two 32-map pilots on a local working build based on `765837a484` with the new rule, from seed 1862925000, the civic arrived earlier on 20 assisted maps and 18 unassisted ones. During the extra turns before the control reached it, the prior queue matched just 7 of 74 newly seen Builders with the rule on in assisted play and 15 of 73 without the bonus. Sum the charges at first sight of each new unit through turn 100 on all 32 maps in each setting. The change was +1.09 ± 2.04 assisted and −0.38 ± 0.84 unassisted. Natural Philosophy lost 2.12 ± 1.12 and 3.28 ± 0.99 turns respectively. The earlier civic left less time for a Campus adjacency card without a dependable gain in Builder charges.

### Would a purchase or Recorded History improve the timing?

The civic experiments return to the same 32 pairs in each setting to check why the rule struggled. Making Recorded History a prerequisite for the early Feudalism preference changed 16 positions in each group relative to the earliest timing. The wins stayed at 14 of 32 with the bonus and zero without it. Counting an affordable potential purchase as well as a queued Builder during a free policy change gave the same recorded game fields as the earliest timing in all 64 cases. The purchase check required peace, a city able to buy the Builder, uncovered work, and enough Gold after the upkeep and defender reserves. This variant provides no evidence for changing the policy rule. It also illustrates why an affordable Builder on the board cannot be counted as a successful extra purchase.

### Moving Mines up the Builder's list

Six of seven Science seats finished Apprenticeship. Three showed its Eureka before completion. The production crew ranks jobs differently from the ordinary Builder. To test the effect of helping it earn the boost, give a Mine the existing premium for Science milestones, up to three quarters of the job's prior score. Run only on the local test binary, holding the production crew, difficulty and game setup fixed. Reuse the 32 assisted and 32 unassisted Feudalism pilot starts, with the Feudalism rule off. Reproduce every original control result before comparing.

| Setting | Changed | Apprenticeship boosts | Turns to Apprenticeship | Turn 100 cities | Turn 100 Production | Wins |
|---|---:|---:|---:|---:|---:|---:|
| Assisted | 21 / 32 | 20 → 20 | −0.31 ± 0.30 | −0.31 ± 0.19 | −12.82 ± 13.25 | 13 → 14 |
| Unassisted | 18 / 32 | 16 → 17 | −0.12 ± 0.42 | −0.34 ± 0.12 | +1.79 ± 5.29 | 0 → 0 |

Credit a boost visible no later than completion. Assign turn 101 if the technology is still missing after turn 100. The test barely moved this clock and the point estimate for the city count went down in both groups. Leave the crew's priorities alone.

### Keeping the last charge for productive work

The cheapest way to reconnect a pillaged resource is a repair. It costs no charge. Yet a Builder on its way there could spend its last charge elsewhere when its next step cost too much Movement. [Keep the errand overnight](https://civvis.ai/github/pull/12365) and check for danger again tomorrow. In the China recording that kept the Builder closer to the Horses at (16, 8) on turns 145 and 146. Replaying all seven Science histories changed nine of 2,459 proposed decisions in two games.

In 320 paired games the new journal showed a wait on 53 maps. Read-only observers linked against each version reproduced both journals and both outcomes on every one of those maps. At the first wait, match the damaged resource to a unique site on identical boards. Measure the turns until the first restored reading and count 11 for a site still damaged after ten. In the first twelve seeds per profile there were 29 comparable cases. Six came back sooner, 23 tied. Among the rest 14 qualified, two improved and two slowed. In all, three sites were ambiguous and seven pairs lacked follow-up. Of the 34 that both restored within ten turns, six improved, 27 tied and one took longer.

Silk on seed 1864600009 came back four turns earlier. Coal on 1864600042 and 1864600051 came back two and six turns later. Those cities had several Builders near the same job and the two Science wins ended one and three turns later. On 1864600035 a loss turned into a Science win, but Coal was back on turn 84 either way. Total city losses stayed level through turn 100 and rose by three across the two Science profiles by the end. Treat this as a correction to the movement rule. The win evidence is weak.

## Routes and Gold

### Which population gain actually opens a district slot?

A city with three specialty districts that falls to population six can regain its seventh citizen without gaining a free slot. At turn 119 of `civvis-t12-20261224T205307Z`, Alexandria by the Latmus had a Campus, a Commercial Hub and an Industrial Zone, 31 of 33 Food and no surplus. Six Food from a route was enough to grow next turn. The next free slot still needed population ten. In the other direction, a foundation already uses a slot while its district is unfinished.

The [trade estimate](https://civvis.ai/github/pull/12323) counts occupied slots and checks for equality with current capacity. On the seven Science recordings, match a new Trader, origin and destination through turn 125 to the preceding host offer. Of 97 starts or changes, 96 had a matching offer and a mobile Trader at the origin. For this estimate, check origins at population 3, 6 and 9 with two spare Housing, covered Amenities and at least 76 Loyalty. Skip a deficit below 100 Gold in reserve. Round up the turns to the next citizen with and without the offered Food, capping the wait at ten. On five occasions a route from there shortened the estimated wait for an open slot, and the seat already chose one on all five. Another 36 opportunities would require transferring the Trader first. A transfer costs time, and later offers can differ. The test leaves that choice alone.

The [route correction](https://civvis.ai/github/pull/12323) changed five of 116 Trader orders across 108 isolated decisions. Four games contained these changes. With the decision history restored, only two of 1,456 frames in those four games changed. Both origins had three citizens and two occupied slots. At Smolensk on turn 123 the old order paid three Food, three Production and one Gold. The new order paid six Science, five Culture, two Production and seven Gold. At Washington on turn 60 the trade was two Food for five Gold and one Science with Production unchanged. These are offers from the host. The test cannot establish the value of the trade over its lifetime.

Across 384 mixed games the two batches of matched simulations went in opposite directions. Together the seat went from 170 to 171 wins, +0.26 ± 0.45 percentage points. The 64 assisted Science pairs split their two changed winners. Reproduce the 23 pairs where either a journal or a game result changed with a read-only start-of-turn observer. Check each journal byte for byte and every game field except timing. In eight pairs the first observed difference was the destination of a route from a city with a foundation occupying the last slot. The next citizen arrived sooner within ten turns in seven of those eight. This is a selected set. On seed 1865000070 Ravenna reached population four and laid its second foundation on turn 65 instead of 71. Both runs ended in defeat.

### Should the first Trader cost Gold or a build?

Herson buys a first Trader in the opening guide. One CIVVIS rule spends Gold on a Trader when a route is empty. Another reserves time in a city queue. The rules can overlap. Remove each from the same live mixed list at `e70964e73e`. Leave the other in place. A city can still buy or train a Trader. The queue rule also affects Settler replacement and trade during war.

Keep the 144-map pilot from seed 1868900000 separate from the two fresh blocks of 300 at 1870400000 and 1870500000. For each map, find the first ten-turn snapshot from turn 10 to 100 with a route. Use 110 if none has one. This captures delays and failures to start. A route that ends between snapshots may never appear.

| Trial | Rule removed | Wins by block | Switched to win / loss | Win change, points | Delay, turns | Route seen by 40, points | Defeat by 100, points |
|---|---|---|---:|---:|---:|---:|---:|
| Pilot | Gold | 65 → 59 | 5 / 11 | −4.17 ± 2.77 | +6.25 ± 1.25 | −11.81 ± 2.70 | +0.00 ± 0.00 |
| Pilot | Queue | 65 → 73 | 21 / 13 | +5.56 ± 4.04 | +15.42 ± 1.78 | −23.61 ± 3.94 | +0.00 ± 0.00 |
| Repeat | Gold | 133 → 145, 117 → 111 | 43 / 37 | +1.00 ± 1.49 | +7.18 ± 0.64 | −15.83 ± 1.49 | +0.00 ± 0.00 |
| Repeat | Queue | 133 → 138, 117 → 112 | 62 / 62 | +0.00 ± 1.86 | +13.95 ± 0.84 | −26.83 ± 1.81 | +0.00 ± 0.00 |

| Trial | Rule removed | Turn | Active routes | Production | Population | Science | Culture |
|---|---|---:|---:|---:|---:|---:|---:|
| Pilot | Gold | 60 | −0.08 ± 0.03 | +1.24 ± 0.59 | +0.23 ± 0.20 | +0.23 ± 0.31 | +0.48 ± 0.23 |
| Pilot | Gold | 100 | −0.05 ± 0.07 | +0.62 ± 1.98 | +0.38 ± 0.68 | +0.46 ± 0.99 | +0.09 ± 0.74 |
| Pilot | Queue | 60 | −0.50 ± 0.07 | −1.45 ± 0.53 | −0.37 ± 0.17 | −0.11 ± 0.31 | +0.28 ± 0.26 |
| Pilot | Queue | 100 | −0.40 ± 0.09 | +0.45 ± 1.99 | −0.03 ± 0.65 | +0.85 ± 1.19 | +0.77 ± 0.85 |
| Repeat | Gold | 60 | −0.13 ± 0.02 | −0.15 ± 0.21 | −0.16 ± 0.09 | −0.12 ± 0.11 | −0.21 ± 0.11 |
| Repeat | Gold | 100 | −0.13 ± 0.04 | −1.27 ± 0.83 | −0.40 ± 0.28 | −0.85 ± 0.44 | −0.61 ± 0.38 |
| Repeat | Queue | 60 | −0.46 ± 0.03 | −1.14 ± 0.30 | −0.16 ± 0.10 | +0.18 ± 0.16 | +0.11 ± 0.15 |
| Repeat | Queue | 100 | −0.35 ± 0.05 | −1.29 ± 1.13 | −0.57 ± 0.35 | +0.19 ± 0.60 | −0.87 ± 0.45 |

Both tables give changes after removal. The two alternatives use a common control on each map.

The slot itself first appeared at the same time in all three versions, at a mean snapshot index of 23.25. By turn 40 a route had appeared on 424 of 600 starts. Dropping the purchase reduced that to 329. Dropping the queue claim reduced it to 263. By turn 100 the percentages were 95.3%, 93.5% and 89.5%. The rules help fill capacity.

A direct comparison uses the two modified versions on each start. Switching from the Gold rule alone to the queue rule alone moved the first sight of a route forward by 6.77 ± 1.20 turns. The treasury held 4.84 ± 1.34 more Gold at turn 40. By turn 100 the Production difference was +0.02 ± 1.32. Relative to the version with only the Gold rule, the queue version gained 80 victories and lost 74, a change of +1.00 ± 2.07 points. The original pilot had pointed the other way, with 14 gains against 28 losses. The two rules can stay in place. The test does not establish how good an opening without either rule would be.

### How much Gold buys a better job?

Herson's [opening example](https://www.youtube.com/watch?v=L86-YHkfxbQ) saves Gold for an early Trader. [The opening notes](https://www.youtubesummary.com/summary/L86-YHkfxbQ) put the trade-off in context. An internal route pays the origin every turn. A useful Builder or Monument can also be worth buying. This raised a question about CIVVIS's habit of buying land first.

In the 40 recordings, median time from the first route slot to an active route was nine turns. Fifteen took at least twenty. The game recorded the Currency boost by the time the seat learned Currency in 36. In the other four, after capacity appeared and before Currency, no observed Trader offer was affordable on the turns the slot needed a Trader. Six of the nine precisely matched plot purchases in that interval went unworked for the next ten turns. They cost 270 Gold. The price of the plots alone cannot show that the seat would have bought a Trader.

For turns 1 through 74, match a verified purchase to a single offered plot that changed from unowned to that city's ownership. Require one applied plot purchase in that frame, an exact fall in Gold by the quoted amount on the next observation of the same turn, exported plot yields, and a citizen list on each of the following ten turns. Count any assignment in the empire on any frame of those turns. There were 162 matches from 236 receipts. Repeat on 64 earlier six-player Continents Deity games started December 15–22 with at least 90 turns, excluding continuations. There were 192 usable matches from 282 receipts, after excluding two without yields. Starting tile records were distinct across each sample. Of the 354 matches, four had cheaper quotes from another city. The combined difference was 65 Gold before checking whether the intended city could take over the plot.

Compare land without a visible resource or extra yield paying 1 Food and 2 Production, 1 and 3, or 2 and 2. A spare is an idle land plot assigned by the host to this city within three tiles of its centre. It must be in sight, free of a district and flooding, and pay at least as much of each of the six yields. The centre is never a spare.

| Unworked purchases within ten turns | No spare | One spare | Two or more |
|---|---:|---:|---:|
| Initial 40 games | 12/59 | 13/19 | 30/31 |
| Earlier 64 games | 15/98 | 12/18 | 24/26 |

In the earlier games, having any such spare raised the observed unused share by 66.5 percentage points. Resampling the 64 games with replacement 10,000 times and taking the middle 95% gave 49.0 to 82.0 points. This is an association. In particular, a plot may be intended for a district, a chop or a resource. Of those 26 purchases with two or more alternatives, three recorded work, an improvement, a cleared feature, a district or a wonder within ten turns. By thirty turns eleven showed at least one of those signs of use. Waiting can still leave time to buy the land later, with the risk that the cost or owner changes.

The [land purchase check](https://civvis.ai/github/pull/12492) applies to observed plots offering 1 Food and 2 Production, 2 and 2, or 1 and 3. A visible resource or any other positive yield keeps the plot in contention. The governor must have left at least two eligible plots idle in the city's own territory. Each must match or beat all six yields. At least one must be beyond the reach of every other friendly city. The test still allows a better plot, land for a resource or an immediate purchase for a district.

Play the same recordings through turn 74 from the beginning at `0d3457b66e`, with and without this check. In 16,906 decisions, 149 changed in 35 different games. At the first difference of each game the original explanation always named the production purchase. Later differences can reflect internal plans as well as the latest offer. The host still supplies its original observations.

| Sample | Changed plot orders matching a verified payment | Unworked for ten turns | No plot order in the new plan | A different plot |
|---|---:|---:|---:|---:|
| Recent 40 | 24 | 23 | 21 | 3 |
| Earlier 64 | 19 | 17 | 14 | 5 |
| First difference in a game only, both samples | 15 | 15 | 12 | 3 |

The 43 matching payments cost 1,867 Gold. The eight substitute plots were quoted at 445 Gold in total. This does not estimate savings. Cheaper choices may disappear, the seat may return to buy land and there can be other uses for Gold. The originals already showed work or development on 8 of 43 within ten turns and 21 of 43 within thirty. Longxi's purchase on turn 50 was worked on turn 58. Chengdu's on turn 29 and Beijing's on turn 35 in the same game (`civvis-t11-20261229T042750Z`) each sat unworked for ten turns.

In `civvis-t12-20261216T195718Z` the first changed choice at Aduatuca on turn 21 replaced a 40 Gold land purchase with a Trader costing 80. The seat had 112 Gold and an empty route slot. The host offered the Trader. That recording contains no receipt for buying it. A replay reports missed purchases when the proposed unit is absent from the recorded next turn, even if the host never got the order.

Repeating all 104 games with the arm order reversed reproduced all 16,906 decisions for each binary. Instructions rose by 0.027 ± 0.010 log percent per recording. Child CPU time on the first run rose 0.72 ± 0.29 log percent and elapsed time rose 1.65 ± 0.67. The results include the cost of the different orders and the host replay. Sixty games in the simulator reached the purchase reason in 37 cases. The simulator lacks these host observations and all 572,630 comparison lines matched.

### Where a route earns Magnus's bonus

Herson sends domestic routes into a city with Magnus and uses Builders to clear land there. The [governor discussion](https://glasp.co/youtube/iHzDeFGafKU) and the [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ) describe the idea. The game rules can give different yields. Compare the host's quoted yields for the same Trader at its actual origin through turn 100. Require an active Magnus with Surplus Logistics, a mobile Trader in the city and an exact match to a newly observed Trader, origin and destination on the next frame.

In the 40-game sample the seat took 23 of 45 such offers to Magnus. It took 33 of 57 in the earlier sample. Whenever it chose another destination it gained at least one other yield or tied on all of them. Full comparisons include foreign Gold. The seven recent Science seats took 12 of 16. The four others occurred in one game at Birmingham, Liverpool and Bristol. Each chose one extra Production over one or two extra Food. Each origin had at most one spare Housing. Forcing the route into Magnus would miss this trade.

There was little evidence of Builders clearing land at his post. Take one verified REMOVE_FEATURE order per Builder and turn. Require a lost charge, a visible feature disappearing where the Builder ended its move and the city owning the plot. This misses Builders that use their last charge. Of 16 distinct orders, 14 could be checked that way. Ten happened with Magnus established somewhere in the empire. Only two were in his own city. This justifies checking what those Builders could reach before asking them to travel or delay improvements.

### Can the Trader start in the other city?

At Uruk on turn 63 of `civvis-t12-20261224T202542Z`, sending a Trader to Nippur paid two Food and one Production. From Nippur back to Magnus at Uruk, the quote was five Food and three Production. The extra yields would go to Nippur, a city of five. The comparison has to allow for the time and capacity spent moving the Trader, and for any lost production in Uruk.

Look for departures from a city with an established Magnus and Surplus Logistics through turn 100. Match a mobile Trader, its offered destination and a new active route on the next observation. Look at routes into that city from a smaller one with up to six citizens, spare Housing and adequate Amenities. Compare nine turns there with ten here. Require a surplus of Food and no loss in Production, Gold, Science, Culture or Faith. Exclude wars, a pinched treasury, danger and time-sensitive builds such as a Wonder. The initial screen left 10 of 56 departures across three recent games and 12 of 73 across four earlier games. The latter count excludes Apadana, a Wonder even though the offered build did not mark it as such.

A private test based on `c823e493a1` also protected projects, launch sites and military queues. It required the smaller city to choose Magnus using the existing destination rule. Through turn 100, eight of 272 proposed routes in the recent replays changed into requests to move the Trader. Seven came from just 68 Science proposals. In the earlier sample, one of 361 changed, also in Science. In each of those nine cases the original route actually started in the host game. Four next-turn observations still showed the better quote. The other five had no free slot. A route quote does not guarantee the host would permit moving the Trader.

The forward trials used 48 assisted Science pairs from 1870600000 and 48 without the bonus from 1870700000. These are separate experiments outside the totals in the main table. Read the action sequence by Trader ID in every game with a transfer, matching the full original journal and game results apart from timing. Two Traders on the same tile can make a single departure look like two successful starts.

| Science | Games with a transfer | Moves | Sent to Magnus | Wins | Production at 100 | Science at 100 |
|---|---:|---:|---:|---|---:|---:|
| With bonus | 7 | 10 | 8 | 28 → 28 | −6.36 ± 9.43 | −0.84 ± 4.06 |
| Without bonus | 2 | 4 | 3 | 0 → 0 | +0.04 ± 0.04 | +0.34 ± 0.34 |

On 1870600028 at turn 44 two Traders moved to city 250. One took the route back to Magnus and one went to city 168. Both departed by the next turn opening. Without the bonus, three transfers on 1870700021 reached the intended destination, two by the next observation and one by the second. The fourth move, on 1870700024, occurred at turn 101, after the economic comparison. That Trader went elsewhere after six observations. The simulator can dispatch again in the same turn. The order history of the first planning step missed these actions. An origin change would need coordination across Traders and a check of host execution. Leave it out of the live rules.

### When the rules reach a real decision

Run the seven Science histories through `c823e493a1` and remove each rule separately from the tested Science list. Check the full set of active rules before and after each removal. Count a production or purchase request once per city and turn, a Builder or Trader order once per unit and turn. Exclude later positions in the build queue. A new proposal on a later turn can still be for the same job.

| Rule removed | Changed frames of 2,459 | Games touched of 7 | Selected request | With → without |
|---|---:|---:|---|---:|
| Buy a Trader for an idle slot | 37 | 7 | Buy Trader | 36 → 14 |
| Give the Trader a queue | 82 | 5 | Train Trader | 51 → 28 |
| Follow Settlers with Magnus | 1 | 1 | Post Magnus | 7 → 6 |
| Clear a feature for a long build | 18 | 3 | Remove feature | 1 → 0 |
| Prepare Archers when outgunned | 365 | 7 | Train Archer | 87 → 27 |

Removing the purchase rule raised proposals to train a Trader from 51 to 60. The first direct Trader purchase came later or disappeared in all seven histories. Removing the queue rule brought purchase proposals from 36 to 37. Both comparisons still showed 145 proposed route starts per arm. With later observations fixed, a missed purchase in the replay cannot change which Traders the host reports next turn.

Adding `builder-charge-window` changed ten decisions. There were only two first frames that changed the presence of Serfdom. At Handan on turn 122 of `civvis-t11-20261229T042750Z`, it would have replaced Serfdom with Raj. The recorded seat kept Serfdom. A six-charge Builder appeared in Handan on turn 123. At Shuruppak on turn 98 of `civvis-t12-20261224T202542Z`, the change would have replaced Urban Planning with Serfdom. The seat kept Urban Planning. Its Builder, quoted at one turn, was still being trained on turn 99. It appeared with three charges on turn 100. Queue timing and final deck selection both matter.

## Protecting the opening

### What happens without the armed opening

The current rule prefers Oligarchy under its strength conditions and calls for four Archer-strength land shooters. Removing it changes both decisions. This test precedes the Maya and Nubia correction. It uses `e70964e73e`, first with 144 mixed maps, then two blocks per setting on different seeds. The Science bonus reduces the combat strength disadvantage that triggers these preferences. Keep the test without this assistance separate.

| Test | First seed | Changed / pairs | Wins by block | Change in points | Held a city at 60, net | Military at 60 | Science at 60 | Cities lost by 100 |
|---|---:|---:|---|---:|---:|---:|---:|---:|
| Pilot | 1868300000 | 144 / 144 | 67 → 62 | −3.47 ± 4.77 | +1 | −19.44 ± 6.03 | +1.33 ± 0.46 | +0.08 ± 0.09 |
| Mixed | 1870000000 | 793 / 800 | 189 → 186, 164 → 185 | +2.25 ± 1.83 | −6 | −15.01 ± 2.46 | +1.48 ± 0.21 | +0.01 ± 0.04 |
| Science with bonus | 1870200000 | 0 / 800 | 196 → 196, 206 → 206 | +0.00 ± 0.00 | +0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 |
| Science without bonus | 1871100000 | 297 / 300 | 1 → 1, 0 → 2 | +0.67 ± 0.67 | −2 | −12.23 ± 3.99 | +2.56 ± 0.43 | +0.01 ± 0.07 |

After seeing the mixed totals, split each block at the start of the Archer window. Did the seat meet any rival before turn 20? Match all those first meetings by identity and turn as well as the turn 10 trace. The expectation was a larger benefit from removal without early contact. Require opposing signs in the two groups, a gap in the same direction in each block and more than two standard errors of separation in each profile.

| Test | No contact, wins | Contact, wins | Difference in win changes, points | Net seats holding cities at 60, no contact / contact |
|---|---:|---:|---:|---:|
| Pilot | 36 → 30 / 62 | 31 → 32 / 82 | −10.90 ± 9.35 | +0 / +1 |
| Mixed | 186 → 198 / 341 | 167 → 173 / 459 | +2.21 ± 3.68 | +0 / −6 |
| Mixed block 1 | 99 → 101 / 172 | 90 → 85 / 228 | +3.36 ± 5.47 | +0 / −1 |
| Mixed block 2 | 87 → 97 / 169 | 77 → 88 / 231 | +1.16 ± 4.92 | +0 / −5 |
| Science with bonus | 156 → 156 / 231 | 246 → 246 / 569 | +0.00 ± 0.00 | +0 / +0 |
| Science without bonus | 0 → 2 / 140 | 1 → 1 / 160 | +1.43 ± 1.34 | +0 / −2 |

The standard combined score rated the armed opening harmful in the mixed test. It includes the score relative to the rivals. Looking at victories alone, dropping the opening cost three wins in the first block and gained 21 in the second. All 353 control wins were Diplomatic. Of the 116 defeats that became wins, 114 became Diplomatic and two Religious. All 98 wins that disappeared were Diplomatic. Even among the 88 seats assigned Science, the change was eleven gains and ten losses. Nothing here shows a better way to win by Science.

Six fewer seats still held a city on turn 60 after removing the rule. All six of the net losses were among seats with contact. The required separation in wins failed. Both mixed groups gained on average, and the gap was smaller than its uncertainty in both blocks. Contact before turn 20 alone is a poor basis for deciding whether to arm. Nor would changing this whole rule tell us which of the government and unit choices to change.

The assisted Science result cannot tell us whether to arm. Both versions won 402 of 800 and the measured game rows agreed on all 800 maps apart from rule lists and timings. The level 2 seat bonus reduces the combat difference below the usual four-point trigger in this setup. With the same Science settings and no seat bonus, 297 of 300 games changed when the rule was removed. In replay the rule also changed 365 decisions across all seven recent Science histories. The armed test makes a useful control for future studies. Check whether a rule had an opportunity to act before treating a tie as evidence that the choice does not matter.

### The four unassisted Science races that changed winner

All four wins came by Science. In these games no measured seat had taken or lost a city by turn 100. Read the technology gap to the most advanced of all five rivals after the simulation. Positive numbers mean the measured seat trails. The action labels refer to the existing government and Archer preferences together.

| Map | Seat | Armed opening | Cities at 100 | Gap at 60 → 100 | Satellite | Expedition | Cities lost after 100 | Outcome |
|---:|---|---|---:|---|---:|---:|---:|---|
| 1871100033 | Spain | On | 10 | 13 → 19 | 145 | — | 0 | Loss 175 |
| 1871100033 | Spain | Off | 10 | 13 → 11 | 133 | 159 | 0 | Win 169 |
| 1871100069 | Canada | On | 10 | 15 → 19 | 154 | 172 | 0 | Win 179 |
| 1871100069 | Canada | Off | 10 | 16 → 18 | 154 | 176 | 0 | Loss 177 |
| 1871200077 | Canada | On | 10 | 16 → 14 | 148 | — | 4 | Loss 189 |
| 1871200077 | Canada | Off | 10 | 16 → 14 | 153 | 173 | 0 | Win 185 |
| 1871200091 | Korea | On | 8 | 15 → 11 | — | — | 3 | Loss 191 |
| 1871200091 | Korea | Off | 11 | 11 → 6 | 131 | 169 | 0 | Win 178 |

The four winners all had at least ten cities on turn 100. So did three of the four losing versions. In Canada's second game the winning version launched the satellite five turns later. It held its cities and started the expedition five turns ahead of the first rival. The other version lost four cities. In the first Canadian game the armies kept every city either way and both satellites launched on the same turn. The rival's expedition started on 176 with the opening on and on 167 with it off. Only Spain's win showed a Spy assignment for denial. Neither Canadian win did. A rival's clock can move when the seat changes course.

Across the whole 300 pairs, 19 controls and 12 without the rule held at least ten cities on turn 100. Twelve of those 19 and eight of those 12 launched a satellite. Across all starts the satellite counts were 29 and 34. The cutoff came from inspecting the four winners. It describes these outcomes and cannot justify pushing a city count regardless of risk.

### The Archer each city can actually train

The opening rule tries to maintain four land shooters with at least an Archer's ranged strength. It compared the ordinary Archer against the host menu. Maya can train the Hul’che and Nubia the Pítati Archer. Neither can train that ordinary Archer. The repair keeps the existing strength threshold and looks up the replacement once for the training count, legality, cost, saved production and any quoted time to completion. Frozen rivals use the prior choice.

The latest 42-game cohort contained neither civilization. Take the four newest earlier six-player Continents Deity histories for each with the required opening observations. Through turn 60 those eight histories had 1,062 frames. From turns 20 through 60 the first menu of each turn gave 483 city offers of a Hul’che and 462 of a Pítati. None offered an ordinary Archer. On the current rules, the first change in every game was an order for the right unit, between turns 20 and 26. The full-history comparison through 60 changed 250 frames, including 132 new direct orders turning up on 129 game-turns. All 132 were available at that city on the same frame. The counts include repeat proposals.

A test on Meroë exposed an interaction with a Builder. On turn 44 of `civvis-t12-20261213T020104Z` the city had 57 of 70 Production in a Settler, one turn from completion. The adapter had released the queue before planning. Skipping the Archer order let an earlier Builder claim take over. Reading the actual queue before the adapter releases it restored the Settler, and the control agent treats a request for the same item as already building. The guard also preserved a last turn of paid work when another shooter would take as long and the seat was safe and already armed. Between the two last revisions, this removed 13 additional interruptions. The six remaining one-turn cases at peace with majors and with a shooter already in the field all had visible hostiles within six tiles. In Meroë a hostile Scout was four tiles away on turn 43. With that threat visible and two turns quoted, the city still gave priority to the Pítati on that frame.

The rule only applies when `outgunned-seat-opens-armed` is already on. Test the unit correction with the rest of the rule held constant. Changing both the government and the unit preference is a separate test.

### Orders that turn into fielded shooters

Inspect four seeds per civilization in each of the first mixed and unassisted groups. Use the lowest four seeds in each group, chosen before inspecting unit counts. A read-only observer linked against each original library reproduced all 32 journals byte for byte and every game field apart from timing. Both versions had the same cities and shooters through the opening of the first turn when the change claimed production.

| Fielded Hul’che or Pítati | Original | Corrected | Change, mean ± SE |
|---|---:|---:|---:|
| Turn of first sight from turn 20 | 28.50 | 25.50 | −3.00 ± 1.32 |
| Turns to another unit after the first new claim | 12.50 | 4.81 | −7.69 ± 2.09 |
| Count on turn 40 | 1.63 | 4.13 | +2.50 ± 0.24 |
| Count on turn 60 | 3.88 | 5.56 | +1.69 ± 0.38 |

For the second row count from the first new claim in the corrected pair to an additional unique Archer absent that turn. Use the same starting turn in the control. Assign turn 61 when none appears by turn 60, which occurred in one control. An upgrade can also put a unit in the field. The count includes every source of that unit. The rule stops claiming more at four held or queued, while other orders can continue to add them.

All 16 had more such units on turn 40 with the correction. At least four were on the board in 15 corrected seats and one control. By turn 60 the counts were 16 and nine. The larger sample below is the check on which costs and benefits persist.

### What the change cost on the same maps

Compare the exact code before and after the civilization correction. Fix the measured civilization and the rest of the list. Within each group of 48, alternate the version that runs first in groups of 16. In the first block, the starts for Nubia are 1867000000 in unassisted Science, 1867200000 in mixed play and 1867400000 in assisted Science. Add 100000 for Maya. For a second block add another 600000 to each first seed. The ordinary control uses 16 mixed maps from 1868200000.

| Profile | Block | Seat | Pairs | Claims in games | Wins | Gained / lost | Held a city at 100 | Cities lost by 100 |
|---|---:|---|---:|---:|---|---:|---|---:|
| No bonus | 1 | Nubia | 48 | 48 | 0 → 0 | 0 / 0 | 43 → 40 | −0.15 ± 0.20 |
| No bonus | 1 | Maya | 48 | 48 | 0 → 0 | 0 / 0 | 40 → 43 | −0.10 ± 0.18 |
| No bonus | 2 | Nubia | 48 | 48 | 0 → 0 | 0 / 0 | 41 → 44 | −0.33 ± 0.21 |
| No bonus | 2 | Maya | 48 | 48 | 0 → 0 | 0 / 0 | 47 → 45 | +0.08 ± 0.19 |
| Mixed | 1 | Nubia | 48 | 48 | 16 → 21 | 9 / 4 | 43 → 42 | +0.08 ± 0.17 |
| Mixed | 1 | Maya | 48 | 48 | 24 → 24 | 5 / 5 | 43 → 42 | +0.12 ± 0.15 |
| Mixed | 1 | Rome | 16 | 16 | 10 → 10 | 0 / 0 | 15 → 15 | +0.00 ± 0.00 |
| Mixed | 2 | Nubia | 48 | 48 | 24 → 22 | 6 / 8 | 42 → 42 | +0.02 ± 0.15 |
| Mixed | 2 | Maya | 48 | 46 | 24 → 23 | 9 / 10 | 41 → 41 | +0.23 ± 0.17 |
| Bonus | 1 | Nubia | 48 | 0 | 23 → 23 | 0 / 0 | 48 → 48 | +0.00 ± 0.00 |
| Bonus | 1 | Maya | 48 | 0 | 31 → 31 | 0 / 0 | 47 → 47 | +0.00 ± 0.00 |

| Profile | Block | Military at 60 | Science at 60 | Production at 100 | Cities at 100 | Population at 100 | CPU per turn, % |
|---|---:|---:|---:|---:|---:|---:|---:|
| No bonus | 1 | +19.85 ± 7.69 | −0.70 ± 0.88 | +3.20 ± 6.26 | +0.11 ± 0.22 | +1.74 ± 1.50 | +0.81 ± 0.97 |
| No bonus | 2 | +18.50 ± 7.87 | −2.06 ± 0.88 | +4.68 ± 5.99 | +0.19 ± 0.22 | +1.01 ± 1.60 | +2.26 ± 1.18 |
| No bonus | 1 + 2 | +19.18 ± 5.49 | −1.38 ± 0.62 | +3.94 ± 4.32 | +0.15 ± 0.15 | +1.38 ± 1.10 | +1.54 ± 0.76 |
| Mixed | 1 | +22.80 ± 7.82 | −1.58 ± 0.49 | −4.71 ± 4.26 | −0.07 ± 0.19 | −1.38 ± 1.26 | −2.03 ± 1.16 |
| Mixed | 2 | +21.72 ± 7.51 | −0.95 ± 0.54 | −1.68 ± 4.48 | +0.06 ± 0.20 | +0.08 ± 1.33 | −1.12 ± 1.06 |
| Mixed | 1 + 2 | +22.26 ± 5.41 | −1.27 ± 0.37 | −3.20 ± 3.08 | −0.01 ± 0.14 | −0.65 ± 0.91 | −1.58 ± 0.79 |
| Bonus | 1 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.39 ± 0.41 |

Both tables use the new code minus the previous code. The second combines equal numbers of Maya and Nubia maps and excludes Rome. CPU is the mean paired log change in processor time per turn, multiplied by 100. The two Science rows differ in both their map samples and the level 2 bonus. A quiet test cannot establish the value of a rule that never ran.

The stronger early army came at a price. At turn 40 the corrected Maya and Nubia averaged 1.35 ± 0.12 more fighters and 0.44 ± 0.12 fewer citizens in Science without assistance. In mixed play those figures were +1.03 ± 0.12 and −0.33 ± 0.11. Science income was still lower on turn 60 in both settings.

In the primary unassisted Science check, cities lost by turn 100 fell from 222 to 198 over the 192 pairs, twelve fewer in each block. Seats still holding a city went from 171 to 172. There was no clear lasting penalty to Production or population in this check, and no winner in either version. The assisted test changed nothing. The ordinary Rome comparison reproduced the same game results and all 121 opening claims in both versions.

In mixed play the new requests appeared on 190 of 192 maps. The net win change was +1.04 ± 3.91 points, five more victories in the first block and three fewer in the repeat. Losses of cities rose from 169 to 191. That direction held in both blocks. The number of seats still holding a city on turn 100 fell from 169 to 167.

Restore eligibility when the defence rule is already on. The primary check kept early expansion and showed the expected increase in defenders. The price in early Science and the mixed city losses are reasons to track both outcomes when either civilization next plays. The evidence does not establish a better win rate or that four shooters is the right target.

### What the two civilizations gave up

The two civilizations paid different early costs. These comparisons follow inspection of the full results and are exploratory. Each row combines the two 48-map blocks for that civilization. The number of technologies is the count already completed. The last two columns track lost cities by turn 100 and over the full game.

| Setting | Seat | Technologies at 60 | Science at 60 | Technologies at 100 | Production at 100 | Cities lost at 100 | All cities lost |
|---|---|---:|---:|---:|---:|---:|---:|
| Science without bonus | Maya | −0.84 ± 0.17 | −3.16 ± 0.93 | −0.39 ± 0.40 | +0.40 ± 7.15 | −0.01 ± 0.13 | +0.25 ± 0.27 |
| Science without bonus | Nubia | −0.30 ± 0.15 | +0.40 ± 0.79 | +0.34 ± 0.42 | +7.48 ± 4.86 | −0.24 ± 0.14 | −0.28 ± 0.31 |
| Mixed | Maya | −0.47 ± 0.18 | −1.53 ± 0.55 | −0.52 ± 0.34 | −7.72 ± 4.77 | +0.18 ± 0.11 | +0.02 ± 0.23 |
| Mixed | Nubia | −0.22 ± 0.16 | −1.01 ± 0.48 | −0.01 ± 0.38 | +1.33 ± 3.88 | +0.05 ± 0.11 | −0.04 ± 0.25 |

Maya knew fewer technologies on turn 60 in both unassisted blocks. The gap by turn 100 was smaller and more uncertain. Nubia accounted for 23 of the 24 fewer city losses by turn 100 in the primary test. A defensive rule that protects a city for one civilization can still delay research for another. Track Maya separately before extending the opening.

### How much work the Archer check adds

The same two versions gave identical decisions on the 5,129 frames through turn 60 in the 40 recent histories where the civilization trains an ordinary Archer. The first timed replay of the eight targeted openings reversed the original order of the two controllers. Every recorded decision from each version reproduced. The first game alone gave +82.05 in elapsed log percent with +2.75 in CPU and +0.45 in instructions. Repeat those eight histories twice, swapping which version runs first. Average the two extra log changes within each history and keep the original result separate.

| Sample | Instructions | Cycles | CPU | Elapsed |
|---|---:|---:|---:|---:|
| Ordinary, 40 | −0.071 ± 0.011 | −0.405 ± 0.616 | −0.125 ± 0.511 | −0.395 ± 0.841 |
| Maya and Nubia, 8 | +0.251 ± 0.117 | +2.420 ± 1.598 | +0.733 ± 0.843 | +12.295 ± 10.011 |
| Maya and Nubia, 8 repeated | +0.275 ± 0.104 | +1.191 ± 1.144 | +0.476 ± 1.252 | −0.286 ± 1.226 |

All figures are mean log changes × 100 with one standard error over histories. Elapsed time can vary with other work on the machine. Counts include the work required by different orders in the targeted sample.

### When to research Machinery

Herson’s midgame guide suggests getting the Machinery boost with three Archers. A separate decision in the AI allows two to justify Machinery when the upgrade technology is ready to research. Engineering alone could pass that check. On turn 70 of `civvis-20261224T012700Z`, the host still required Iron Working. [Checking the prerequisites and the host's offer](https://civvis.ai/github/pull/12352) restored Cartography to the front of that research plan. That was the sole order change in 372 frames of the recording. The three-Archer path can still take a prerequisite.

### Keeping a defender in the city

In the [midgame guide](https://www.youtube.com/watch?v=z2IctrOY0sU), Herson describes preparing a Knight upgrade to defend against Horsemen. The [indexed transcripts](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru) also cover the garrison and the three Archer boost. The examples suggest checking both the cost of the upgrade and what the defender is giving up this turn.

For 40 recorded games, take the first observation each turn. Look for a land soldier on an owned city centre with a host upgrade quote, a gain of at least five in the unit data's base strength and a visible enemy military unit from a rival at war within two tiles. The 390 unit-turns cover 102 soldiers. The host blocked 227 for Gold and 57 for materials. Of the 106 remaining, 18 have a verified upgrade for that unit ID and turn. A fresh replay at `68c45f50c8` of the 80 distinct boards proposed those same 18 upgrades. For 57 other unit-turns it proposed at least one ranged attack. For 13 more it proposed just a promotion. An upgrade can cost a shot in a siege.

Of 21 available unit-turns followed by the city changing hands in seven turns, just three saw neither an active order nor an upgrade for another unit in the replay. At Victoria and Smolensk, paying for a Field Cannon would have left 53 and 1 Gold. Even adding a turn of displayed income would have left less than the reserve of 1.5 turns of unit maintenance. At Quebec City the seat held the capital's Crossbow bill. These checks give little reason to relax the reserve across the board.

The defender actually leaving is a different problem. In `civvis-t12-20261229T012213Z`, Gao began turn 70 with 42 health and no wall strength left. The host saw the Heavy Chariot fortify, then move out of the centre that turn. The city fell on turn 71. Replaying the orders traced the second decision to pursuing a Missionary.

A check for an assigned garrison worked on that one frame and failed in the full replay. The previous order to fortify kept the unit out of the next list of available defenders. The [revised check](https://civvis.ai/github/pull/12380) reads the centre itself. A soldier at its post stays when the city is down to 120 health and 25 wall strength or less and a visible enemy in position to capture is within three tiles. The soldier can still condemn immediately. A spare unit can pursue the Missionary.

The 40 game histories contained 26 departures or changes of garrison on 19 cities lost soon after. The filter asks for a nearby enemy, a drop in city strength of at least four on that turn and a loss in the next seven turns. In the 13 affected games the check changed only one decision in 4,313 frames. The Chariot fortified and received no further movement order that turn. Only a new game can show whether Gao would have held.

Only two of 320 forward simulations changed. The surrounding turns were reconstructed with a read-only observer and checked against the original journals and game fields. On seed 1866000079 Guimarães had 32 health and a Heavy Chariot with 51 health. It disappeared on turn 102 before the fix. After it the Chariot stayed and healed to full strength on turn 104. The city fell on turn 108 instead of 107. Lisbon fell later only in the revised game. On 1866100094 Kongo lost the Courser from Mbanza Nsundi by turn 66 either way. The two comparisons ended in Culture losses with or without the fix.

### Who stays inside a crowded city?

The host can put two soldiers on a city centre, which can prevent the shooter from firing. The AI moves one away. In two of 40 recorded games that move cost ten points of city defence just as an enemy could exploit a breach. The [garrison decision](https://civvis.ai/github/pull/12470) now uses the battle planner's own test. The extra cases have at most 150 city health and either 40 wall strength or a third of the wall left. A visible enemy land capturer must be within two tiles and the defender must outscore the shooter by at least eight strength.

| Recorded game and turn | Health / wall | Recorded outcome | Revised order |
|---|---:|---|---|
| Lixus, `civvis-20261223T170821Z` 74 | 115 / 38 | Defence 48 → 38, city lost next turn | Keep the Horseman. The Archer moves three tiles away from the closest visible enemy melee unit and gives up its shot. |
| Ziz, `civvis-20261224T012700Z` 86 | 96 / 32 | Defence 60 → 50, city lost six turns later | Keep the Courser. The Crossbowman moves and gets an attack order against the Knight. |

Those were the only two changed decisions in 14,404 frames. Both revised shooter destinations were vacant. Each change also diverted one nearby unit. Neither city's survival can be inferred from that. In 60 simulator games from seed 1, 572,429 lines matched. None gave the unstacking reason. The two traced native decisions exercise the changed path, which requires host observations.

### Spies before a visible launch threat

The 144-map Science trial added four wins with earlier Spy training. In the 144-map mixed trial it lost one. The change reached the two profiles at different times. By turn 100, 117 assisted Science pairs and just one mixed pair already had a difference in the sampled game state.

Since [the fallback for a visible race](https://civvis.ai/github/pull/12284), the live configuration can already train a Spy without the earlier general preference. On the newer build, the two 400-map Science blocks gained zero and six wins. Across both, rival Science victories fell from 304 to 298. Culture and Religious losses stayed at 91 and five. In mixed play rival Science wins fell by one while the seat's own wins also fell by one. The entire reason for the change was to convert avoided losses into wins. This evidence falls short of that standard.

Replaying the seven Science histories from the beginning on the newer rules changed 160 of 2,459 decisions. In three games the first direct order to train a Spy moved forward by 11, 12 or 13 turns. It stayed on the same turn in three more. The remaining game produced no direct order in either replay. These counts exclude orders for the back of the queue. A mission still needs training time, travel and a valid target.

## Testing the corrections together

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

### Playing the six changes forward

Alternate the two versions in groups of 16 matched games. A change in the decision journal may be a different description of the same move. Count a game as changed only if the measured game row changes beyond timing. Keep the three profiles separate. The uncertainty here is one paired standard error. The full table includes conservative win intervals even where no game changed winner.

| Setting | Start | Different journals | Different games | Wins / pairs | Gains / losses | Cities lost by 100 | Production at 100 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Mixed | 1870800000 | 27 | 7 | 27 → 26 / 64 | 0 / 1 | +0.00 ± 0.00 | −0.62 ± 0.62 |
| Science without bonus | 1870900000 | 15 | 6 | 0 → 0 / 48 | 0 / 0 | +0.00 ± 0.00 | +0.47 ± 0.52 |
| Science with bonus | 1871000000 | 33 | 12 | 24 → 23 / 48 | 0 / 1 | +0.00 ± 0.00 | +0.00 ± 0.00 |

### A lost Science race in Mongolia

The other win that changed was on 1871000043. The two observations of Mongolia first diverged on turn 132. Trader 1543 had gone to Avarga in the original game and to city 41 in the revised one. Ulaangom had six citizens, a Commercial Hub, an Entertainment Complex, an Industrial Zone and an Aqueduct. Seven citizens would not open another specialty slot. The new plan held about 15 more Gold but had 7.36 less Production invested in Ulaangom. The original city reached seven by turn 133 and nine by 160. The revised city never reached seven through the last observation on 165. Both games ended with ten cities and none lost. Mongolia's Science victory on turn 168 gave way to a rival Culture victory on 166. Both original journals and all outcomes apart from timing reproduced. Removing the extra credit for a nonexistent slot can still cost real growth. The test does not isolate how much that growth mattered for the final race.

Only two of 160 pairs changed the seat's win status. Both were losses. These small samples neither establish the size of a regression nor support a claim of a higher win rate. The city purchase and garrison checks that need host information have little opportunity to change this simulator.

### Babylon repairs a luxury but loses the game

On 1870800034, Babylon, playing for Production, won by Diplomacy on turn 152 with the old code. After the six corrections, Arabia won by Religion on turn 149. Both games ended with Babylon holding ten cities and none lost. The journal first differed on turn 131 over how to describe the approach to pillaged Iron. Observations of both games through the start of turn 133 still agreed on the cities, Builders, research, religion and previous actions. Both journals and all game fields except timing reproduced when observed.

During turn 133 Builder 1215 stopped near the pillaged Cotton on (11, 12). Its control counterpart moved on toward Oil. The next observation showed different actions and different positions for two Builders. Another Cotton at (4, 15) returned by turn 135 in both games. The Cotton at (11, 12) came back by 136 with the change and by 149 without it. The Iron at (5, 12) came back by 136 and 137 respectively. Repairing the Cotton left Builder 1215 its last charge. In the original game it spent that charge on an Oil Well, visible on turn 137, and in the changed game it spent it on an Offshore Oil Rig, visible on turn 141. Both had improved five sources of Oil by then.

On turn 149 both games showed ten of ten Babylonian cities and five of eleven Phoenician cities following Arabia's Buddhism. In the revised game Arabia's final series of spreads left Ugarit following Buddhism as well. The terminal board shows six of eleven in Phoenicia, a majority in every rival. The control ended with three of eleven in Phoenicia. A second observer read the final world after play ended and reproduced the game rows and journals. The local repair improved. The observations do not show that restoring Cotton directly caused the foreign religious swing.

## What was decided

| Decision | Evidence that matters | Action |
|---|---|---|
| [Timing Feudalism](https://civvis.ai/github/pull/12289) | Reaching it earlier rarely coincided with a Builder finishing. The two large comparisons both lost wins on balance. | Leave the experimental rule off. Pair the timing with an actual queue and free policy change in any future test. |
| [Domestic growth](https://civvis.ai/github/pull/12323) | Moving from six citizens to seven cannot release a fourth specialty district. Ulaangom still needed Food. | Count the actual slot and measure the value of growth separately. |
| [Machinery](https://civvis.ai/github/pull/12352) and [repair movement](https://civvis.ai/github/pull/12365) | One missing prerequisite can prevent research. A Builder that spends its last movement elsewhere can miss a repair. | Respect every prerequisite and keep the safe repair job. Record time to actual restoration. |
| [Garrison at a breach](https://civvis.ai/github/pull/12380) and [which defender stays](https://civvis.ai/github/pull/12470) | A late order could undo the garrison. Keeping a defender does not guarantee keeping the city. | Protect the post. Continue checking city losses and religious pressure together. |
| [Land spending](https://civvis.ai/github/pull/12492) and Traders | Idle substitutes predicted low immediate use. Removing either Trader priority delayed route starts. | Defer the redundant bids, retain both Trader priorities, and check actual later payments and work. |
| [Maya and Nubia](https://civvis.ai/github/pull/12404) | The rule could ask for a unit absent from every observed menu. More Archers reached the field. Maya paid an early research cost. | Use the available replacement when the defence rule is already active. Check the two civilizations separately and reconsider the fourth unit independently of government. |
| Monument, Industrial Zone, Spies and district placement | The Industrial Zone split did not repeat. Giving up both Monument triggers cost early civics. Early Spies did not reliably improve wins. A next-build hint often missed the placed site. | Keep the tested defaults. Leave automatic placement and the Magnus relocation experiment out. |

The next useful live comparison takes the same map settings and lists of enabled rules, records the exact controller revision at launch, and checks whether a changed proposal succeeds. For Science, watch settlement of city three, research relative to known rivals and military strength at turn 60, then population and cities lost at turn 100. Keep both a win and its victory type. A late Religious or Culture loss still counts against the strategy.

The dated baseline remained 23/42 when checked again at ledger `799b67ce`, through December 29 at 05:24 UTC. The host has a local rule override. These tests did not change it or install a controller in a live game. The source comparisons use the named builds. They do not measure a later main branch with unrelated changes.

## Reproduction and evidence

### Integration

Seven corrections, one default-off experiment and [the evaluation report](https://civvis.ai/github/pull/12280) merged. Each of the nine squash commits was checked for ancestry on the main branch. [The merge list](merge-records.json) records the reviewed head, squash commit, date and link for each. The source comparison patches refer to their original test revisions, before intervening changes on main. The large No Barbarians setup from [the later opening change](https://civvis.ai/github/pull/12695) retained its own targets and passed the integrated tests.

### How to check a result

Start with [comparisons.csv](comparisons.csv). The pair of columns `run` and `rule` identifies a comparison. A blank rule means the binaries differ. `test_wins` is the result after the named change. `official_status_on_minus_off` is the benchmark's combined judgment of enabling the rule, which reverses the sign for a removal. `changed_rows` counts game results with at least one measured change beyond timing and rule lists. A changed decision can leave those results identical.

[paired-games.csv.gz](paired-games.csv.gz) has the matched game rows. Use `seed` along with the run and rule. The `target` is the AI's assignment, while `base_victory` and `test_victory` describe the winning civilization's actual victory. Use the corresponding `win` flag to find out whether that civilization was ours. Economic observations have turn suffixes. Missing observations are blank. [technology-60.csv](technology-60.csv) contains the early research comparison. [outcomes-by-block.json](outcomes-by-block.json) distinguishes victory types in each group of maps.

For an arithmetic check, run `python3 check-results.py` beside the two paired files. It works without game data or an internet connection. [The replay guide](reproduce/README.md) shows how to recover the settings, matching revisions, code patches and both rule lists for a specific map. The scripts in the archive use Python 3.10 or later. Running the simulator also requires the CIVVIS source and its build tools.

[bundle-report.json](bundle-report.json) lists the 104 recorded games played back through both controllers, the first changed proposal, paired costs and results of comparing with narrower tests. In each array the original version comes first. The eight Maya and Nubia recordings are a separate, targeted sample. [uu-field.json](uu-field.json) records the 16 pairs of simulated openings used to check that the new Archers appeared. [uu-counters.json](uu-counters.json) gives the cost change in log percent per recorded opening. No host tapes or executable game files are in the portable archive.

### Checks on changes to existing decisions

Both binaries get the same genome for the same seat. Keep the original game index, leader, start, settings and five rivals. Alternate which binary plays first over groups of 16 maps. Run one game at a time. Each entry measures the change from the code in the base column. A matched game can have the same winner, yet a different duration or economy. The count of changed games excludes CPU and elapsed time. A zero difference in a small sample can mean the rule did not affect a single game.

The mixed profile opens every victory and has no seat bonus. The Science profile turns Diplomacy off and uses level 2 seat bonuses. The third profile takes the same Science setup without that assistance. These tests look for regressions. The few wins that change require particular caution.

| Change | Base | Profile | Start seed | Changed / pairs | Wins | Gained / lost | Win change (pp ± SE) | Production at 100 | CPU per turn (log %) | Elapsed per turn (log %) |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Mixed | 1865000000 | 7 / 128 | 58 → 60 | 2 / 0 | +1.56 ± 1.10 | -0.07 ± 0.10 | -1.33 ± 0.69 | -1.04 ± 0.74 |
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Mixed | 1866700000 | 10 / 256 | 112 → 111 | 0 / 1 | -0.39 ± 0.39 | +0.03 ± 0.06 | +0.43 ± 0.27 | +0.90 ± 0.48 |
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Science | 1864300000 | 4 / 64 | 32 → 32 | 1 / 1 | +0.00 ± 2.23 | +2.12 ± 2.00 | +2.98 ± 0.71 | +3.29 ± 0.85 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Mixed | 1864200000 | 0 / 128 | 60 → 60 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -1.69 ± 0.57 | -1.30 ± 0.58 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Science | 1864400000 | 3 / 64 | 31 → 31 | 0 / 0 | +0.00 ± 0.00 | +1.72 ± 1.86 | -0.71 ± 0.78 | -0.43 ± 0.91 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Unassisted Science | 1868400000 | 0 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -1.22 ± 0.52 | -2.28 ± 1.16 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Mixed | 1864500000 | 10 / 128 | 56 → 56 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -0.58 ± 0.39 | -0.55 ± 0.73 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Science | 1864600000 | 26 / 128 | 62 → 63 | 1 / 0 | +0.78 ± 0.78 | -2.31 ± 3.28 | -0.39 ± 0.41 | -0.39 ± 0.70 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Unassisted Science | 1864700000 | 9 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.49 ± 0.65 | -0.24 ± 1.13 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Mixed | 1866000000 | 1 / 128 | 60 → 60 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.34 ± 0.41 | +1.89 ± 0.73 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Science | 1866100000 | 1 / 128 | 74 → 74 | 0 / 0 | +0.00 ± 0.00 | +1.00 ± 1.00 | +0.54 ± 0.36 | +0.78 ± 0.67 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Unassisted Science | 1866200000 | 0 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.69 ± 0.72 | +1.07 ± 1.13 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Maya | 1867300000 | 48 / 48 | 24 → 24 | 5 / 5 | +0.00 ± 6.66 | -4.76 ± 6.39 | -1.82 ± 1.60 | -1.82 ± 1.77 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Maya | 1867900000 | 46 / 48 | 24 → 23 | 9 / 10 | -2.08 ± 9.17 | -10.68 ± 7.12 | -1.37 ± 1.38 | -2.23 ± 1.75 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Nubia | 1867200000 | 48 / 48 | 16 → 21 | 9 / 4 | +10.42 ± 7.44 | -4.66 ± 5.69 | -2.24 ± 1.71 | -1.91 ± 2.04 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Nubia | 1867800000 | 48 / 48 | 24 → 22 | 6 / 8 | -4.17 ± 7.85 | +7.31 ± 5.18 | -0.88 ± 1.62 | -2.91 ± 1.98 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Rome | 1868200000 | 0 / 16 | 10 → 10 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.99 ± 1.12 | +3.41 ± 2.33 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Science, Maya | 1867500000 | 0 / 48 | 31 → 31 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.17 ± 0.55 | +2.61 ± 1.27 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Science, Nubia | 1867400000 | 0 / 48 | 23 → 23 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.61 ± 0.62 | +2.23 ± 0.96 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Maya | 1867100000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | -3.32 ± 10.66 | +2.75 ± 1.18 | +4.21 ± 1.52 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Maya | 1867700000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +4.13 ± 9.62 | +0.55 ± 1.85 | +1.23 ± 2.00 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Nubia | 1867000000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +9.71 ± 6.55 | -1.13 ± 1.51 | -1.28 ± 1.94 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Nubia | 1867600000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +5.24 ± 7.25 | +3.98 ± 1.44 | +3.34 ± 2.07 |
| Six corrections | `c2581a8335` | Mixed | 1870800000 | 7 / 64 | 27 → 26 | 0 / 1 | -1.56 ± 1.56 | -0.62 ± 0.62 | +0.38 ± 0.60 | -0.34 ± 1.14 |
| Six corrections | `c2581a8335` | Science | 1871000000 | 12 / 48 | 24 → 23 | 0 / 1 | -2.08 ± 2.08 | +0.00 ± 0.00 | -1.62 ± 0.82 | -0.69 ± 1.10 |
| Six corrections | `c2581a8335` | Unassisted Science | 1870900000 | 6 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.47 ± 0.52 | -1.07 ± 0.66 | -0.70 ± 1.17 |

## Fresh maps in two blocks

The first two changes are adding `science-feudalism-for-builders` at `e1489a49eb` and removing `industrial-zone-claims-the-producer-queue` at `5edb512d6e`. The latter asks whether tying up the best production city for an Industrial Zone repays the time. Another comparison adds `science-denial-trains-spies` at `e70964e73e`. Since #12284 a seat can already train a Spy in response to a visible space race. This test asks whether to build Spies earlier. At the same revision, remove `outgunned-seat-opens-armed` to measure the combined Archer and Oligarchy preference. This run predates the Maya and Nubia edits. The IZ repeat uses the newer `e70964e73e` revision for an independent test by opening strength. `whole` uses the common rules without a seat bonus and assigns a mix of targets with all victories open. `science` uses the Science rules and the same level 2 seat bonus as in the exploratory tests. In both profiles the five opponents play the calibrated RHAI v5 simulation.

The arrows go from baseline to proposed change within each block. The change in win rate and its paired standard error pool the two blocks of that row. The status comes directly from the screening tool, which reports the rule on minus off and also looks at survival, early losses and relative score. Read the opposite direction for a removal. A shift in one block does not establish a gain.

| Change, profile | Maps per block | First wins | Second wins | Gained / lost | Win change (pp ± SE) | Status |
|---|---:|---:|---:|---:|---:|---|
| Add Feudalism, whole | 300 | 130 → 131 | 134 → 131 | 5 / 7 | -0.33 ± 0.58 | `sign-flip` |
| Add Feudalism, science | 400 | 190 → 189 | 201 → 198 | 65 / 69 | -0.50 ± 1.45 | `sign-flip` |
| Remove IZ queue, whole | 300 | 133 → 140 | 131 → 130 | 26 / 20 | +1.00 ± 1.13 | `sign-flip` |
| Remove IZ queue, science | 300 | 139 → 140 | 157 → 153 | 28 / 31 | -0.50 ± 1.28 | `consistent-weak` |
| Remove IZ queue repeat, science | 500 | 250 → 245 | 238 → 229 | 40 / 54 | -1.40 ± 0.97 | `consistent-weak` |
| Add Spy training, whole | 400 | 179 → 181 | 179 → 176 | 13 / 14 | -0.12 ± 0.65 | `sign-flip` |
| Add Spy training, science | 400 | 209 → 209 | 191 → 197 | 45 / 39 | +0.75 ± 1.15 | `consistent-weak` |
| Remove Armed opening, whole | 400 | 189 → 186 | 164 → 185 | 116 / 98 | +2.25 ± 1.83 | `confirmed-hurts` |
| Remove Armed opening, science | 400 | 196 → 196 | 206 → 206 | 0 / 0 | +0.00 ± 0.00 | `inert` |

The next table uses the screen's count of pairs where its measured outcomes changed. A different order alone need not reach those outcomes. Production and Science are paired differences at turn 100. Timing is the mean of 100 times the natural log of the per-turn ratio for the same seed, with a paired standard error. A positive value means more time. These are costs of playing the resulting games on shared runners, which can differ in game state and workload.

| Change, profile | First seed | Changed pairs | Production | Science | CPU per turn (log %) | Elapsed per turn (log %) |
|---|---:|---:|---:|---:|---:|---:|
| Add Feudalism, whole | 1863800000 | 64 | -0.04 ± 0.39 | +0.01 ± 0.15 | +0.29 ± 1.02 | +0.15 ± 1.03 |
| Add Feudalism, science | 1863600000 | 676 | -1.26 ± 4.19 | +0.43 ± 2.18 | +0.58 ± 1.13 | +0.53 ± 1.15 |
| Remove IZ queue, whole | 1863200000 | 308 | -0.83 ± 0.40 | +0.37 ± 0.16 | +1.06 ± 1.18 | +0.92 ± 1.18 |
| Remove IZ queue, science | 1863400000 | 422 | -0.70 ± 3.02 | +1.27 ± 1.63 | +0.48 ± 1.04 | +0.42 ± 1.07 |
| Remove IZ queue repeat, science | 1868500000 | 685 | -4.81 ± 2.05 | -2.13 ± 1.29 | -0.05 ± 0.48 | -0.10 ± 0.48 |
| Add Spy training, whole | 1866300000 | 336 | +0.02 ± 0.05 | -0.01 ± 0.02 | -0.19 ± 0.92 | -0.31 ± 0.93 |
| Add Spy training, science | 1866500000 | 790 | +2.02 ± 1.81 | -1.52 ± 1.14 | +0.95 ± 1.57 | +0.91 ± 1.57 |
| Remove Armed opening, whole | 1870000000 | 793 | +1.73 ± 1.53 | +1.91 ± 0.69 | -0.15 ± 0.41 | -0.18 ± 0.41 |
| Remove Armed opening, science | 1870200000 | 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -0.03 ± 1.74 | -0.09 ± 1.76 |

To reproduce a row, use the stated revision, set `PROFILE` to the suffix in that row and `GENOME` to `live` for whole or `live-science` for Science. Set `TAG` to the full name above, `N` to maps per block, `SEED` to the first seed and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile "rhai-5-live-$PROFILE" --baseline-genome "$GENOME" \
    --genes "$TAG" --games "$N" --start-seed "$SEED" \
    --confirm-blocks 2 --block-stride 100000 --work-dir "$DIR"
```

## Tests against five simulated Deity rivals

The first tests ask which decisions deserve further study. The `rhai-5-live-science` profile targets Science with Diplomatic victory disabled. The seat gets the profile's level 2 bonus. This produces enough wins to compare choices. The live seat plays without that advantage. The mixed profile uses `rhai-5-live-whole` with all victories on and no seat bonus. Both profiles use the 280 rival victory pace.

Each row changes one rule or one version on the live Science list of 647 or the shared list of 635. Changes below are relative to that list, so removing a rule reverses the comparison in an ON-minus-OFF report. A gain is a baseline loss that becomes a win. A loss is a win that goes away. Standard errors use the sample standard deviation of those paired differences divided by the square root of the map count. Changed counts pairs that differ in at least one recorded game field after excluding time, genome and index. A recorded difference can occur without a win changing. The last three columns show mean differences by turn 100. The rows share baselines. Searching several choices can give large apparent effects by chance.

For each table, take `N` and `SEED` from the heading. For mixed maps set `PROFILE=rhai-5-live-whole` and `BASE=live`. For Science maps set `PROFILE=rhai-5-live-science` and `BASE=live-science`. Set `TAGS` to its comma-separated rule names and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile "$PROFILE" --baseline-genome "$BASE" \
    --games "$N" --start-seed "$SEED" --genes "$TAGS" --work-dir "$DIR"
```

### 72 Science maps from seed 1862905000 on `5edb512d6e`

The baseline won 38 of 72 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `builder-charge-window` | 37 | 38 | 1 / 1 | +0.0 ± 2.0 | +2.7 | +1.4 | -0.04 |
| Remove `trade-growth-to-district` | 32 | 36 | 0 / 2 | -2.8 ± 2.0 | +10.2 | -1.2 | +0.00 |
| Remove `magnus-follows-settlers` | 1 | 37 | 0 / 1 | -1.4 ± 1.4 | +1.7 | +0.3 | +0.00 |
| Add `prod-tiles-call-the-builders` | 56 | 40 | 5 / 3 | +2.8 ± 3.9 | -2.1 | +3.2 | +0.14 |
| Add `gold-buys-the-opening-builder` | 56 | 35 | 4 / 7 | -4.2 ± 4.6 | +2.3 | -6.2 | +0.03 |
| Add `science-campus-and-library-pass-the-claims` | 70 | 35 | 4 / 7 | -4.2 ± 4.6 | -55.7 | -9.2 | +0.10 |
| Remove `trade-district-before-the-library` | 7 | 38 | 1 / 1 | +0.0 ± 2.0 | +0.8 | +0.2 | +0.01 |

### 96 Science maps from seed 1862915000 on `5edb512d6e`

The baseline won 54 of 96 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `science-seat-monuments` | 90 | 42 | 6 / 18 | -12.5 ± 5.0 | -24.1 | -19.3 | -0.05 |
| Remove `science-seat-campus-before-the-settler` | 40 | 51 | 3 / 6 | -3.1 ± 3.1 | -5.6 | -7.8 | -0.03 |
| Add `science-road-earns-its-eurekas` | 7 | 54 | 0 / 0 | +0.0 ± 0.0 | -0.3 | +1.0 | +0.00 |
| Remove `science-road-builds-its-eurekas` | 0 | 54 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `science-specializes-earlier` | 96 | 52 | 4 / 6 | -2.1 ± 3.3 | +0.8 | +0.4 | +0.00 |
| Add `science-seat-appoints-pingala-first` | 95 | 52 | 10 / 12 | -2.1 ± 4.9 | +16.3 | +4.9 | -0.07 |
| Add `science-seat-writes-first` | 60 | 50 | 5 / 9 | -4.2 ± 3.9 | -2.8 | -6.7 | -0.06 |

### 120 Science maps from seed 1864000000 on `5edb512d6e`

The baseline won 65 of 120 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `colonization-earns-its-slot-2` | 48 | 65 | 3 / 3 | +0.0 ± 2.0 | -1.3 | +0.0 | +0.02 |
| Remove `retainers-prices-the-coming-garrisons` | 18 | 65 | 1 / 1 | +0.0 ± 1.2 | +0.7 | +0.1 | +0.00 |
| Remove `retainers-leads-an-amenity-crisis` | 41 | 64 | 3 / 4 | -0.8 ± 2.2 | +2.6 | +2.7 | -0.04 |
| Remove `expansion-hall-district` | 8 | 65 | 0 / 0 | +0.0 ± 0.0 | -0.7 | -0.2 | -0.03 |
| Remove `builders-improve-the-worked-for-production` | 110 | 63 | 4 / 6 | -1.7 ± 2.6 | -1.2 | -0.1 | +0.00 |
| Add `science-ladder-takes-the-merchant-republic` | 0 | 65 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `medina-yields-to-the-amenities` | 32 | 66 | 2 / 1 | +0.8 ± 1.4 | +0.1 | +0.3 | +0.00 |

### 144 Science maps from seed 1865300000 on `5edb512d6e`

The baseline won 62 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `science-denial-trains-spies` | 140 | 66 | 12 / 8 | +2.8 ± 3.1 | +4.0 | +1.7 | -0.01 |
| Add `first-pad-calls-the-builders` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `chop-feeds-the-space-race` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `trade-production-to-launch` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `revealed-launch-tech-takes-the-slot` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `expansion-best-idle-city-2` | 7 | 60 | 0 / 2 | -1.4 ± 1.0 | +1.0 | +0.3 | +0.00 |
| Add `eureka-chasing-builder-2` | 3 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |

### 144 Science maps from seed 1865500000 on `5edb512d6e`

The baseline won 73 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `production-first-crews-repair-and-synergize` | 144 | 75 | 18 / 16 | +1.4 ± 4.1 | -7.7 | +2.8 | +0.01 |
| Replace `connect-the-luxury` with `connect-the-luxury-2` | 59 | 74 | 9 / 8 | +0.7 ± 2.9 | +0.9 | -5.4 | -0.01 |
| Remove `food-focus-grows-the-small-city` | 0 | 73 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `aqueduct-claims-the-capped-queue` | 51 | 74 | 5 / 4 | +0.7 ± 2.1 | -6.5 | -1.3 | +0.00 |
| Remove `granary-claims-the-bound-queue` | 102 | 77 | 13 / 9 | +2.8 ± 3.3 | -9.1 | -3.3 | -0.01 |
| Remove `amenity-stages-match-the-shortage` | 27 | 75 | 3 / 1 | +1.4 ± 1.4 | -0.9 | -0.2 | +0.01 |
| Remove `retainers-garrison-the-short-cities` | 34 | 72 | 2 / 3 | -0.7 ± 1.6 | +2.7 | -1.3 | -0.01 |

The baseline lost to Religion on turn 99 at seed `1865500082`. All 144 outcomes count. The three turn 100 columns have 143 matched observations.

### 144 mixed maps from seed 1865400000 on `5edb512d6e`

The baseline won 61 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `expansion-best-idle-city-2` | 7 | 60 | 0 / 1 | -0.7 ± 0.7 | +0.1 | +0.0 | +0.00 |
| Remove `science-drive-answers-the-launch` | 5 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `science-denial-trains-spies` | 70 | 60 | 2 / 3 | -0.7 ± 1.6 | -0.0 | +0.0 | +0.00 |
| Add `tower-assault` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `siege-train-upgrades-first` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `safe-capital-yields-the-falling-city` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `campus-unlock-every-lane` | 56 | 64 | 8 / 5 | +2.1 ± 2.5 | -0.1 | -1.2 | -0.01 |

### 144 mixed maps from seed 1868300000 on `e70964e73e`

The baseline won 67 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `outgunned-seat-opens-armed` | 144 | 62 | 21 / 26 | -3.5 ± 4.8 | +2.4 | +2.6 | +0.08 |
| Remove `early-archers` | 72 | 65 | 9 / 11 | -1.4 ± 3.1 | +0.9 | -0.8 | +0.08 |
| Add `capital-archers-before-the-surprise-2` | 98 | 62 | 8 / 13 | -3.5 ± 3.2 | +2.2 | +1.6 | -0.06 |
| Remove `one-upgrade-lifts-every-city` | 138 | 71 | 19 / 15 | +2.8 ± 4.1 | +0.1 | -0.3 | -0.05 |
| Add `frontier-walls-read-the-massing` | 4 | 67 | 0 / 0 | +0.0 ± 0.0 | +0.0 | -0.0 | +0.00 |
| Remove `parity-upgrades-before-it-buys-2` | 59 | 65 | 4 / 6 | -1.4 ± 2.2 | +0.1 | +0.1 | -0.01 |
| Add `defenders-keep-the-city-in-reach` | 0 | 67 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |

The three turn 100 columns include only pairs with both observations. Their sample sizes range from 143 to 144.

### 144 mixed maps from seed 1868900000 on `e70964e73e`

The baseline won 65 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `early-route-feeds-production` | 106 | 63 | 10 / 12 | -1.4 ± 3.3 | -1.9 | -0.3 | -0.10 |
| Remove `gold-buys-the-backlog-builder` | 36 | 63 | 1 / 3 | -1.4 ± 1.4 | +0.1 | +0.6 | +0.01 |
| Remove `gold-buys-the-idle-trader` | 77 | 59 | 5 / 11 | -4.2 ± 2.8 | +0.6 | +0.5 | -0.01 |
| Remove `trader-fills-the-idle-route` | 126 | 73 | 21 / 13 | +5.6 ± 4.0 | +0.4 | +0.8 | -0.08 |
| Remove `trade-route-network` | 8 | 65 | 0 / 0 | +0.0 ± 0.0 | -0.1 | +0.0 | +0.01 |
| Remove `commercial-hub-in-the-strategic-queue` | 59 | 67 | 4 / 2 | +1.4 ± 1.7 | -0.8 | -0.3 | +0.03 |
| Remove `trade-district-follows-the-campus` | 17 | 65 | 0 / 0 | +0.0 ± 0.0 | +0.3 | +0.3 | -0.03 |

The Monument test illustrates the cost of dropping early Culture. Removing the existing Science preference lost 18 wins and gained six. Rival Science wins rose from 31 to 41. Rushing both the Campus and Library past other claims also gave up production, even on the assisted seat. Neither test suggests that every city should start the same building. Only one of 72 recorded games changed when Magnus stopped following Settlers. That test says little about Magnus elsewhere.
