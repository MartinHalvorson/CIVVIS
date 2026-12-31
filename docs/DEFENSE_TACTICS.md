# Defence tactics: how the live seat dies at Deity, and what answers it

Owner: the `defense-tactics` task (2026-11-27). Scope: early defence and our
elimination. Planned conquest is `docs/OFFENSIVE_CAMPAIGN.md`; the rival
Science race is another task's.

## The operator's heuristics (verbatim)

```
Defense Tactics Strategy Heuristics
Barbs
- Scout can heal in place and usually tank a barb warrior.
- Ideally hide behind a river, hills, woods/jungle, or some stacked combination of defenses.
- Warrior can take down spearman with time. Helps having +5 combat.
- Be careful about units spawning and being trapped in and killed.
- Really gotta play the long game and keep units alive with barbs.
- Good to know: Spearman almost always chase slingers
Barb Horde
- Capital cannot be captured.
- 2nd, 3rd cities will get razed though.
Invaded by Neighbors
- AI should really monitor neighbor mil size and watch for power spikes.
- Watch for enemy unique unit peak.
- Walls are best defense.
- Archer in city is solid.
- Encampments are solid at elite levels.
- Chokepoints, like in mountains.
Understand attrition odds
- Civ VI - play to eliminate units
- Advance Wars - damage dealt / taken
```

## 1. How we die (live evidence)

**Sample.** The 28 Deity rows of the ledger's `results.jsonl` with
`outcome == "defeat"` since 2026-11-22 (1 CIVVIS + 5 Firaxis AI, 6P Small
Continents, Online; 245 finished Deity games in the window, so 11%), and
their `runs/<tag>/events.jsonl.gz` and `summary.json` from the `ledger`
branch. Every one of the 28 has a full per-turn log: a `state` frame per
frame (our cities, buildings, units with moves and attacks left, every met
rival's military power, war state, opinion and the units we see), `combat`,
`order_verified` (production, purchases) and the bridge's refusals. As a
control, 19 Deity games of the same days that were invaded (a city lost or a
recorded invasion) and **survived**. The scripts are in the probe archive
(`docs/eval/2026-11-27-stacked-shooter-steps-out.native-queries.tar.xz`,
`census/`); they read the logs directly, because `tools/civ6_events.py`
reads `~/civvis-civ6-runs/control`, which only the live host has.

**Who kills us.** In the 21 logs that record the original capital's fall
(seven end first), a neighbouring major took it every time. Of the 65 cities
we lost in all 28, majors took 55, city-states and the Free Cities 9
(loyalty flips after the capital went), barbarians 1 (Tawdenni, t105, to
Line Infantry and Field Cannons). Three quarters of the eliminations come from one lane: religious-target games lost 21 of 119 Deity games to elimination (17.6%),
science-target games 7 of 131 (5.3%). Mali alone lost 11 of 30.

**The war that takes the capital.** Declared on us at a median turn 68, by a
major fielding a median **3.0x** our military power (3.4x ten turns
earlier: the gap is chronic, not a spike). The capital falls a median **7
turns** after the declaration. In 7 of the 21 the same major had already
fought us once and made peace. Across all 59 wars declared on us the median
ratio was 4.0x (24 at 4-8x, 21 at 2-4x, 7 at 1-2x, 6 at 8x or more, 1 below
parity). Our own war orders: 34, in 24 of the 244 Deity summaries of the
window.

**Warning.** Two or more of the eventual taker's soldiers stood within eight
tiles of our capital a median **20 turns** before the declaration (20 of
21). Through those 20 turns the capital's queue head was a military unit on
25% of turns, a Settler 23%, a religious item (Holy Site, Prayers, Shrine,
Temple) 21%, Walls 9%. Once at war it was a military unit 58% of the time.

**What we had.** Walls stood at the capital on the declaration in 17 of 21
and at the fall in 18 of 21. A shooter stood in or beside it at the
declaration in 14 of 21; at the fall one stood on the centre in 18. None of
the 65 lost cities had an Encampment. Our military power was 0.19-0.34 of
the strongest rival's at every mark from t20 to t80. Gold, on turns at war with a major at 2x or worse: a median 60 banked; an
Archer was not for sale at that price (Mali 050225Z t58: 68 Gold, the menu
sold a Scout), so Gold bought 28 soldiers on those turns across the 28 games,
while Faith bought 65 Missionaries or Apostles and 2 soldiers. Rival unique units were in sight before 24 of the 59
declarations; the early wars came with Warriors, Chariots and Catapults.
The rivals' opinion of us on the turn before they declared was "Unknown
Reason" (hidden agendas) in 109 of 145 negative modifiers; religion appears
in 3.

**What the eliminated did with what they had.** This is the defect this
change answers. A land shooter of ours with an enemy soldier within its
range at the start of our turn fired on 49% of those turns (800 of 1,641).
Split by where it stood:

| where the shooter stood | shooter-turns with a target | fired |
|---|---:|---:|
| alone on a City Center of ours | 384 | 322 (84%) |
| on a City Center **with another soldier of ours** | 408 | 68 (17%) |
| in the field | 849 | 410 (48%) |

Civilization VI puts a unit trained or bought in an occupied City Center on
the centre, and offers a shooter that shares a City Center with another of
its owner's combat units no target (`Game::shooter_stacked_in_city`; 657 of
746 such shots refused across 70 logs on 2026-11-10). 531 of our turns in
the 28 games began with two or more of our soldiers on one centre, 468 of
them with an enemy within four tiles, and all 28 games had them. In the 19
survivors the stacked share of shooter-turns with a target was 9% (160 of
1,742), against 25% in the eliminated games; the stacked shooters fired 15%
there too. The mechanism is the same in both groups; the eliminated games
had nearly three times as much of it, at the walls that fell.

Lisbon, `civvis-t7-20261123T091247Z`: walls, five Archers at full health in
and beside the City Center from t54 to t59, three on the centre itself.
Byzantium (1.4x our power) brought a Catapult beside the city at t57; the
walls went 100, 26, 0 on t58-59 and the city fell at t60 to a Spearman. Our
Archers fired three times in six turns, every shot from the one Archer alone
on its tile. The three on the centre received no order but the bridge's
default hold, and the host refused every Fortify, Alert and Skip it sent
them. `shooters-man-the-capital` (armed until 2026-12-22) calls a shooter on
the capital's centre, finds no legal shot for it, and holds it there for the
turn.

**2026-12-22: `shooters-man-the-capital` left the live list.** It held about a
quarter of the soldier-turns near falling cities, and the capital fell as often
with it as without. 600 paired six-player Deity maps against RHAI v5 on the
live genome, half to turn 120 and half to turn 150: without it 82.5% of seats
were alive at the end against 77.5%, and lost 1.38 cities a game against 1.53.
The table below was written while it was armed.

**Attrition (summary.combat).** Kills per loss, over the 244 Deity summaries: eliminated 1.25, games that lost a city and survived 1.62, games that lost no city 2.9. Damage dealt
per damage taken: 0.80, 0.93, 1.15.

**Economy (summary marks).** At t60 the eliminated held a median 2 cities;
survivors 4-5. At t50 they made 14 Production to the survivors' 27-31 (the summary's `rival_production`: ~105) and had 9 population to 14-16. The second city came at
t18 in both groups: the eliminated stall after it.

### Against RHAI v5: what starts the war, and what saves the seat (2026-12-24)

38 live six-player Deity games against RHAI v5.222, 2026-12-20 to 12-24: 3 won,
23 ended in our elimination. The figures below read their event logs (the wars and
the sieges from 37 of them), except the last table, which is simulated.

**What starts a war.** 72 wars opened on us in turns 10 to 100, over 4,206 turns
of a met rival at peace with us. One logit on the 3,927 of them without a declared
friendship, errors grouped by game, odds of a war next turn for one standard
deviation more:

| | odds | z |
|---|---:|---:|
| its soldiers within 6 tiles of our cities | x1.53 | +4.2 |
| distance from our nearest city to its nearest | x0.58 | -3.6 |
| its army over ours | x0.95 | -0.2 |
| its opinion of us | x0.90 | -0.7 |
| it has denounced us | x1.08 | +0.6 |

- **A bigger army does not put RHAI off.** Within 12 tiles it opened 2.5 wars per
  100 turns with under twice our army, 3.7 with three to five times and 1.8 with
  over eight times. Train soldiers for the war, not to prevent it.
- **Its soldiers near our cities are the warning:** 0.9 wars per 100 turns with
  none within 6 tiles, 6.0 with five or more.
- **A declared friend never attacked** in 279 turns, where about 5 wars would be
  expected. Only 8 of 37 games ever had one.

**A city nearer to it brings the war sooner.** 2,473 of those rival-turns, 56 wars,
have a known rival city to measure from. One logit with the turn and our number of
cities in it, errors grouped by game, odds of a war next turn for one tile:

| | odds | z |
|---|---:|---:|
| our capital one tile farther from its nearest city | x0.84 | -6.2 |
| another city of ours one tile nearer, founded when we already knew the rival's | x1.42 | +3.6 |
| one tile nearer because the rival settled toward us, or we found its city later | x1.39 | +4.4 |

Our own choice of site is the smaller part. If every tile we moved closer to a known
rival city had brought its share of war, that would be 23% of the 56 wars [14, 33].
That is the most a site rule could save, and it would pay in sites: a free Settler at
turn 10 keeps nearly as many seats alive as no war before turn 60 (the gifts below).
So of two about equally good sites take the one farther from RHAI, but do not give up
a city for it.
No rule was written or tested for this. The simulated RHAI knows only three steps
of distance (within 7 tiles, 8 to 10, farther), so a test there would miss most of
the effect of one tile.

**It comes back when the treaty ends.** 26 of 49 peaces were followed by another
war with the same rival: none in the first 8 turns, 16 in turns 9 to 18, 10 later.

**What decides a siege.** 115 sieges of our walled cities to turn 110; 58 of the
cities fell within 30 turns. Odds of falling, for one standard deviation more:

| | odds | z |
|---|---:|---:|
| enemy soldiers near the city | x3.69 | +4.3 |
| their best Combat Strength over ours | x1.84 | +2.2 |
| our soldiers near it | x1.41 | +0.7 |
| our shooters near it | x0.94 | -0.1 |
| a garrison on the centre | x0.73 | -1.2 |

In the cities that fell their best soldier had a median 55 Combat Strength, ours
30.

**What would save the seat.** Eight free gifts on the `rhai-5-live` field (war
rate 525 with RHAI's friendships, live rule list of 12-24), each in half of 480
games on 240 maps, seeds 951000000+, balanced so that each is read apart from the
others. The rule was fixed before the games: with eight gifts, |z| of 2.7 counts.

| Gift | Alive at turn 100 | z | Cities at turn 80 | z |
|---|---:|---:|---:|---:|
| No war on us before turn 60 | +13.8 points | **+4.0** | +1.18 | **+7.9** |
| +20% Production all game | +12.9 | **+3.7** | +0.59 | **+4.0** |
| A Settler at turn 10 | +10.4 | **+3.0** | +0.61 | **+4.1** |
| +4 Combat Strength all game | +7.1 | +2.0 | +0.29 | +2.0 |
| Walls in every city from turn 30 | +4.6 | +1.3 | +0.13 | +0.8 |
| 250 Gold at turn 25 | +4.6 | +1.3 | +0.16 | +1.1 |
| Archery, Masonry and Bronze Working at turn 15 | +4.6 | +1.3 | +0.11 | +0.7 |
| Two Archers at turn 25 | +2.1 | +0.6 | +0.38 | +2.5 |

None moved cities lost by turn 100 past the bar. The gifts that keep the seat alive
are peace and growth; early arms on top of what the live list already builds add
little. A gift is free, so this says where a better rule could pay, not that a rule
which buys the same thing will: `no-city-limit` buys 0.29 more cities at turn 80 on
this field and leaves survival level (#9333).

**From turn 90 only peace helps** (2026-12-25). The same question for the late game:
one free gift from turn 90 on, whole games on the settings of `rhai-5-live-whole` after
#9754, a Diplomacy seat on the live rules, the same 100 maps for each (seeds
99200000+).

| Gift from turn 90 | Wins | Maps gained / lost | z | Alive at the end | Cities lost |
|---|---:|---:|---:|---:|---:|
| none | 60 | | | 62 | 2.81 |
| Peace with everyone, kept | **85** | 26 / 1 | **+4.8** | 93 | 0.90 |
| Ancient and Medieval Walls in every city, Renaissance from 115 | 60 | 6 / 6 | 0.0 | 61 | 2.66 |
| +30% Production in every city | 59 | 6 / 7 | -0.3 | 62 | 2.80 |
| 40 Gold a turn | 57 | 5 / 8 | -0.8 | 61 | 2.79 |
| Six Crossbowmen at turn 90 | 53 | 4 / 11 | -1.8 | 58 | 2.96 |

So by turn 90 a seat has the strength it will be judged on, and no late spending on
defence or growth is likely to show as wins. What is left is having fewer wars and
shorter ones. A real peace cannot come before RHAI's ten turns, so the gift is the
ceiling, not a target.

**Asking every enemy is worth 5 points of wins** (2026-12-30). Until #12706 a live turn
with several offers of peace had only the first one heard: in 30 games of 12-28 and
12-29, 54 of 56 later offers were lost, while an enemy hearing its first offer of a war
took it in 63 of 146. With that fault put into the simulated rivals (#13072), whole Deity
games against RHAI, every victory open, a Diplomacy seat, the same 600 maps (seeds
971000000+ and 972000000+):

| Offers heard in a turn | Wins | Maps gained / lost | z | Seat eliminated |
|---|---:|---:|---:|---:|
| The first | 269 | | | 237 |
| Every one | **301** | 42 / 10 | **+4.4** | 199 |

What the live logs say about the offer itself (85 games, 880 offers, 121 peaces):
- Gold with the offer does not help: 13.6% taken with it, 13.9% without.
- A rival's own price (about 2 Gold a turn, or a luxury) ends the war: 47 of 49 paid.
- An offer one turn after a refusal is taken as often as one after five, 10% each, and
  the bridge already asks every turn.
- A rival takes peace more often from an equal: 24 of 113 offers at 0.7 of its power or
  more, against 73 of 655 below that.

**Science and Diplomacy seats now ask as Culture and Religion seats do** (#13098,
2026-12-30). Two of the gate's vetoes, "the empire holds its planned city count" and "a
siege reads feasible on paper", no longer hold their offer back in a war a rival declared.
Whole simulated Deity games, the same maps before and after:

| Block | Maps | Gained / lost | z | Seats eliminated |
|---|---:|---:|---:|---:|
| Seed 975000000+ | 750 | 12 / 4 | +2.0 | 125 -> 119 |
| Seed 983000000+ | 750 | 21 / 12 | +1.6 | 24 -> 21 |
| Both | 1,500 | **33 / 16** | **+2.4** | 149 -> 140 |

The gain is about 1 point of wins, since most games never meet the case. The second block
alone does not settle it, and no live game has tested it yet.

Tried here and dropped, none with a gain: Machinery first (it came sooner on 3 of
12 maps), the half-price upgrade card, and twenty live rules off as one group (300
paired maps, alive at turn 100 50.0% with them and 49.3% without).

Also level: the 10 turns of building defence after a peace (`post_peace_defense_hold.rs`,
#9344). 120 maps each with no pause, 10 turns and 18, on this field with RHAI taking
peace as rarely as it does live: alive at turn 100 67%, 67% and 66%, cities lost by
then 2.12, 2.08 and 2.09. It stays as merged.

## 2. Each heuristic against the code

"Live" is read from what the seat played: `genome_treatments.treatments` in
the summary of `civvis-t8-20261127T042704Z` (decider 760a9ab1), not from
`deploy/live-force-on.txt` (see section 4: the host does not play that list).

| heuristic | what the AI does today | live | gap | evidence |
|---|---|---|---|---|
| Scout heals in place, tanks a barb warrior | Recon follows the explore and contact sweeps (`ai/unit_turn.rs`, `advanced/scout_distance.rs`); healing is the generic wounded rotation (`advanced/battle_planner.rs`, `docs/LIVE_WOUNDED_MOVEMENT.md`); `opening-scout-comes-back` brings the opening Scout home | `opening-scout-comes-back`, `scout-first-opening` live; `barbarian-scouts-are-scouts` (Repair) withheld by the ledger | No rule says a wounded Scout fortifies to heal beside a barbarian rather than walking on | Not measured here: barbarians took 1 of 65 cities; Scouts are not in the death path at Deity |
| Hide behind river, hills, woods/jungle | `safest-stand` (stand on the tile the danger field prices lowest), `strike-reach`, `risk-is-priced` (`advanced/priced_risk.rs`), `defend-where-you-stand`; the engine prices `tile_defense_bonus` (hills, features, forts) | all live | Terrain and river crossings enter through the engine's combat pricing (`battle_solver/model.rs`, `engine_pricing.rs`), so they shape the danger a stand reads; nothing else picks a tile for its cover. **This change**: the stepped-out soldier takes the tile with the best cover (+3 hills, +3 woods/rainforest) and the fewest enemy melee beside it | Lisbon's Archers never left the centre to use any tile |
| Warrior grinds a Spearman, +5 vs barbarians | Camp clearing: `camp-party` (Repair), `emptied-camp-is-taken`, `camp-tile-buyout`, `war-kills-the-bands-2` | live | ClearCamp forces hover beside fortified camps (memory: 2026-09-26 proxy census) | Barbarians are not the Deity killer in these 28 |
| Units spawning and trapped | `builder-barbarian-safety`, `builders-work-through-raiders`, `civilian-out-of-reach` (`docs/CIVILIAN_SAFETY.md`) cover civilians | the first two live; `civilian-out-of-reach` off | Military units are not checked against camp spawn rings | Not seen in the 28 |
| Keep units alive with barbs | `ranged-hp-reserve`, `doomed-blow-veto`, `falling-city-outranks-the-heal`; `wounded-out-of-reach` and `swap-rotation` off | partly | No barbarian-phase preservation rule of its own | — |
| Spearman chases Slinger | `docs/HOST_ENEMY_MODEL.md` fits the host's strike choice (it takes what is in front of it, above all a unit it can hit without moving) | model only (`--rival-host-tactics` bench) | No kiting or bait logic | — |
| Barb horde: capital safe, 2nd/3rd razed | No barbarian-horde reading | — | — | 1 of 65 cities lost to barbarians; the 9 city-state/Free City losses are loyalty flips after our capital fell |
| Monitor neighbour military, power spikes | The capital watch (`capital-walls-before-the-surprise`: a met major's soldier within 8 tiles of the original capital in the last 10 turns, at 1.0x at Deity with `capital-walls-at-any-ratio`); `near-rival-deterrence` (live t30-80 only, trains toward parity, at most 2 queued, spares Holy Sites/Shrines/Temples and every project); `shooters-man-the-capital` | watch and deterrence live; `near-rival-deterrence-holds-late`, `-opens-early`, `surprise-watch-holds-its-ratio` off | The watch reads 20 turns ahead but after the walls stand it moves only production claims that a Settler, a Holy Site, Prayers or a Shrine outrank: 25% military in those 20 turns. The ratio is 3x for 20+ turns before the war: there is no spike to wait for | §1 *Warning* |
| Enemy unique-unit peak | `unique-unit-preference` (ours), `decisive-window` (ours) | live | Nothing reads a rival's unique unit as a threat | 24 of 59 declarations had one in sight; early wars came without |
| Walls are best defence | `capital-walls-before-the-surprise`, `capital-walls-at-any-ratio`, `frontier-walls-before-the-surprise`, `frontier-walls-read-the-massing` (three soldiers of one peaceful rival within six tiles start the Walls at any power ratio), `defenders-hold-the-walls`, `opening-yields-to-walls` | live | The walls arrive: 17 of 21 capitals were walled at the declaration and fell anyway, 7 turns later | §1 *What we had* |
| Archer in city is solid | `shooters-man-the-capital` (shooters home, a gun first), `every-shooter-at-the-walls`, `siege-at-the-walls-dies-first`, `city-strike-takes-the-gun`, `threatened-city-buys-its-defender-2`; `capital-archers-before-the-surprise(-2)`, `threatened-capital-trains-its-shooters` off | mostly live | **The archers are there and do not shoot**: a shooter sharing a centre is refused every target, and 408 of the 792 centre shooter-turns with a target were shared. Nothing moved the second one out; `shooters-man-the-capital` holds it there. **This change** | §1 table; Lisbon |
| Encampments at elite levels | `encampment-seals-the-pass`, `wall-sortie-skips-the-encampment` | live | No Encampment stood at any of the 65 lost cities | §1 |
| Chokepoints (mountains) | `advanced/chokepoints.rs`: `chokepoint-claim`, `pass-picket-2` live (the picket, and from 2026-12-12 the Scout that steps onto a pass a visible rival Settler is two tiles from); `chokepoint-siting`, `chokepoint-garrison` off | partly | Not measured here | — |
| Play to eliminate units | `battle-planner-2`, `fire-plan` (off), the immediate-kill pass, `doomed-blow-veto` | `battle-planner-2` live | Half the shots on offer are not taken (49%); the stacked ones almost never (17%) | §1 table |
| Damage dealt / taken | `risk-is-priced`, `strike-reach`, `safest-stand` | live | Ratio 0.80 in the eliminated, 1.15 where no city fell | §1 *Attrition* |

## 3. The change: `stacked-shooter-steps-out`

`src/ai/advanced/stacked_shooter_steps_out.rs`, opt-in. At the start of our
unit turn, before `shooters-man-the-capital` and the battle plan, each City
Center of ours where crowding prevents a shooter from firing, while an enemy
land soldier (including barbarians, excluding recon) stands in sight
within four tiles, keeps one soldier on the centre (a civilian's guard if one
is there, else the best shooter) and steps every other one onto the best
free tile beside it (water for a ship): a tile with a shot this turn first,
then the fewest enemy melee beside it, then cover, then our own ground. A
stack with no open tile beside it stands, and the journal says so. The battle plan and
`shooters-man-the-capital` then see shooters that can fire. Off, nothing
runs.

**Port garrisons.** A City Center has room for one land combat unit and
one ship. On turn 83 of `civvis-t12-20261221T040414Z`, a Crossbowman
and a Quadrireme in the same city hit a Frigate for 8 and 7 damage.
Both spent an attack and stayed on the centre. On turn 53 of
`civvis-t12-20261220T212532Z`, an Archer beside a Galley hit a
Crossbowman for 46. The engine and the step-out pass now use the same
stacking check. If either combat slot is overcrowded, the block remains.

**What it moves on the ledger.** The direct reading is the share of
shooter-turns with a target that fire (`events.jsonl`, `census/idle.py` in the archive: 49% in the eliminated
games, 17% for a stacked shooter on a centre): the stacked share of those
shooter-turns (25% in the eliminated games) should fall toward zero and the
centre's fire rate rise toward the 84% a lone garrison reads, within ten
games. Then
`summary.combat` kills per loss (1.25 in the eliminated) and damage
dealt/taken (0.80), which converge in tens of games. The outcome is the Deity
elimination rate, 11.4% (28 of 245) since 11-22, median elimination turn
100, and the turn the original capital falls (median 80 in the 21 logs). A
cut from 11% to 8% needs about 1,500 games an arm to read at 80% power and
5% two-sided; from 11% to 7%, about 800. At the ladder's ~50 Deity games a
day that is two to four weeks of a live screen; the before/after on
`results.jsonl` will be readable sooner but confounded by everything else
that ships.

**How it gets armed.** The tag is added to `deploy/live-force-on.txt` in this
PR, which is how the repository arms a gene. The live host does not play that
file today (section 4), so the operator also has to put the tag in the host's
override (`~/.civvis-live-force-on`, one comma-separated line). Since
2026-11-28 the host's list is cut and differs by lane, so read a recent
summary's `forced` before changing it. A live screen
(`~/.civvis-live-screen-gene`, `docs/LIVE_SCREEN.md`) is the clean A/B; the
slot was held by `religion-seat-takes-the-faith-beliefs` on 11-27.

**Original November checks.** Eleven unit tests (`stacked_shooter_steps_out/tests.rs`),
among them a whole turn of the live-like seat (battle planner and
`shooters-man-the-capital` on) in which two stacked Archers fire none of
their shots with the gene off and both with it on, a Galley in port that
puts to sea, a guard that keeps its charge, cover over exposure, and a river
crossing that is no firing stand. And paired replays of 15 captured live
boards from the eliminated games through one frozen `civvis_orders
--resumed`, each with the run's own requested genome, the on arm adding
only this gene (`docs/gene_screens/fires/stacked-shooter-steps-out.action-pairs.json`,
archive `docs/eval/2026-11-27-stacked-shooter-steps-out.native-queries.tar.xz`):
on 11 boards with a stacked shooter under threat the off arms propose no
shooter strike at all and the on arms propose 7; 8 of the 11 change (Seoul
t62: three step out and two Archers fire; Constantinople t91: one steps out,
two fire; a Galley puts to sea in Cairo t93). The three that do not: Lisbon
t56, where every tile beside the centre was held or water, and two boards
whose stack had cleared by the frame the decider reads. The four control
boards change nothing. Not verified: host execution (no live game was run:
the operator is playing on this Mac), and any outcome.

### At Deity the opening is armed: `outgunned-seat-opens-armed` (2026-12-22)

`src/ai/advanced/outgunned_seat_opens_armed.rs`, armed live. Where the
difficulty gives our rivals 4 or more Combat Strength (Deity only), Oligarchy
comes before Classical Republic, and from live turn 20 to 60 the city that
finishes one soonest builds an Archer until we hold four; a Settler keeps its
queue. Each half was positive but under the bar on 400 paired maps. Together,
on 800 paired maps of the live-strength RHAI field (`--rival-mod rhai-5-live
--rival-war-pace 1200`, to turn 100): cities 2.42 to 2.73 (z 4.3), Production
+10% (z 3.2), science +8% (z 2.3), alive at turn 80 .74 to .77 (z 2.4) and at
turn 100 .60 to .62 (z 1.6). Six Archers do no better than four, and
Bastions add nothing on top of Oligarchy.

## 4. Where live arming happens

`codemap --gene` reads `deploy/live-force-on.txt` (283 tags). The summary of
the last game on 11-27 records the `--with` list the supervisor passed
(`forced`, 621 tags) and what the decider seated (`genome_treatments.forced`,
475; `treatments`, 770). The 621 hold 281 of the repository's 283 and 340
the file does not; the two the file holds and the host did not pass are
`bankruptcy-exits-the-drain` and `siege-tier-yields-to-the-bombers`. The
supervisor reads `CIVVIS_WITH_FILE`, else a non-empty
`~/.civvis-live-force-on`, else the repository file
(`tools/ops/civvis-game-supervisor.sh`), so the host is on a local override.
`codemap --gene`'s "armed live" therefore says "no" for genes the seat plays
(`threatened-city-buys-its-defender-2`, `watched-capital-keeps-its-defender-gold`,
`shooters-man-the-capital`, `capital-walls-at-any-ratio`, `befriend-the-strongest`).

## 5. Next, ranked by the evidence (not in this PR)

1. **The watch drives the army after the walls stand.** 20 turns of warning,
   25% of them spent on a military unit. A version of the capital watch that,
   once the walls stand, keeps two range-two shooters within one tile of the
   capital (not on it) and lets Prayers, a Shrine, a Temple and a Settler wait
   while a watched major is at 2x or more. `capital-archers-before-the-surprise`
   does this before the walls and is off; the 2026-11-15 Immortal screens
   measured its cost (Science t100 -6.5, cities -0.6) at a lower bar.
2. **Religious-lane opening.** The eliminated stall at two cities; religious
   games are eliminated at 3.3 times the science rate. #5885 (religion seat
   third city first) works this.
3. **Peace with a 3x neighbour is a ten-turn rebuild window.** 7 of 21 capital
   wars were a second war by the same major; the ten turns between were spent
   on Settlers, Shrines and Builders (Mali 050225Z t45-57). Against RHAI the
   danger is turns 9 to 18 after the peace, not the first eight (section 1).
4. **Shots in the field.** 48% of field shooters with a target fired; the
   reasons (line of sight, a retreat to heal, the doomed-blow veto) are not
   separated here.
