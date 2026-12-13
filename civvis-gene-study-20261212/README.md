# CIVVIS gene study · 12 December 2026

Read [the findings](FINDINGS.md) for the decisions, open [the results](index.html) for the paired comparisons and use [the registry](data/genes.html?scope=recent) to inspect a gene. Both pages work locally without a server. The registry has descriptions, direct version comparisons, costs, the original deployment and force lists, and three later checks. Select [Passed all three checks](data/genes.html?scope=three) for the nine results that survived correction on every follow-up.

- [Integration record](data/integration.csv) gives the status of each code change. The source revisions used in the trials are preserved separately in [retest.py](retest.py) and [the binary manifest](data/builds.json).
- [Local commands and counts](data/validation.csv) and [hosted checks](data/hosted.json) record separate validation steps. With the proposed revisions and merge objects available, run `python3 integration.py --repo "$CIVVIS_REPO"` to verify the changed lines against the squash commits on `origin/main`.
- The [draft CI jobs](data/draft-checks.json) and [final branch CI jobs](data/final-checks.json) give the pull-request head, checkout actually tested, commands and result counts. GitHub usually tests a temporary merge commit. The checks for a withheld proposal apply to its last reviewed draft.
- [Post-merge checks](data/main-checks.json) give the job link, checkout and counts for each of the ten squash commits on main. The verifier checks these against the integration record. [Hosted timings](COSTS.md) cover the reviewed branches and use a different workload from the targeted trials.
- During the December 12 handoff check the spectator reported `cdc8080ed5`. An operator halt was active. The study contains no live games from the new builds.
- [Review patches](review/sources.csv) preserve the implementation heads from before final integration. Each patch has its own parent and can include tests added after the experimental binary was built. Run `python3 review.py --repo "$CIVVIS_REPO"` with the source objects available to verify the files in temporary directories. Do not apply these patches again on a branch that already contains the changes.
- [Live records](data/deity.csv), [victory settings](data/settings.csv) and [the Science comparison](data/field-check.csv) explain the choice of tests.
- [Per-map sensitivity](data/precision.csv) shows how much the result moves when any one map is removed. [The later reports](data/both-checks.csv) check the old code only.
- [Standard analyzer results](data/standard.csv) compare the pooled seat margins to the within-map estimate. [Checkpoints](data/trajectories.csv) split each group’s own change from the change among opposing seats with the other assignment.
- [The experimental plans](reproduce/) give exact seeds, fields, controls and any changes of plan. [The trial folders](experiments/) contain the inputs and measurements.
- [Source reports](data/report-sources.csv) link the first 22 compressed tournament summaries to source commits and SHA-256 checksums. The [third check](data/third.json) records the same information for [report 23](reports/23.json.gz). The summaries contain per-gene estimates and arm counts. The new paired trials also include individual game records.

### The final publication in this study

The three follow-ups each reserved 10,000 consecutive seeds. The releases include games completed by each cutoff. In order they contain 8,769, 6,575 and 8,829 games. A reserved range can contain gaps. The last report has 2,941 games with all victories enabled, 2,944 with Diplomatic disabled and 2,944 with both Diplomatic and Religious disabled. Replaying the first 8,829 seeds could select a different set of maps.

[Publication #7152](https://civvis.ai/github/pull/7152) arrived during validation. Its 8,829 games start after the two earlier follow-up seed ranges. They used the older player on commit `4f84e4c9d0`. Across all 23 standard reports, 88,554 games provide at least one estimate for 1,214 of the 1,219 variable entries in this [1,254-entry registry](data/registry-7152.csv). The other 35 entries are fixed. The project added 17 defaults and removed one relative to #7112. None of the proposals in this study edit those lists.

Among the five tags without standard estimates, three are included in the clean four-tag pilot below. The [two newer additions](data/genes.html?scope=recentAdded) have separate six-game reports from clean builds. Each measures one Science seat against five simulator rivals. Only two seats were enabled and four disabled per report, with the same seeds across reports. This establishes assignment coverage. It does not establish whether either gene is useful. The [registry metadata](data/registry-7152.json) record the report digests.

The [registry comparison](data/registry-update.csv) checks the separate publication of #7112 at `46c920a8c9`. Its source report is identical to the one used in the second follow-up. At this revision the registry had [1,252 entries](data/genes.html?scope=published), 35 fixed adapters, 1,217 variable genes, 334 default selections and 729 names in the common force list. In the [33 changed defaults](data/genes.html?scope=changes), choose Deployment to see the 28 enabled entries. The other five were disabled.

Across the 22 standard reports, 1,212 variable genes had at least one estimate. The original registry’s remaining tag, `reserve-garrisons-the-short-cities`, is in the [19-gene pilot](experiments/uncovered/estimates.csv). Each of the [four additions](data/genes.html?scope=added) had a six-map check with a dirty build header. We kept those checks separate and sampled all four in [12 games on the clean #7112 build](experiments/publication/estimates.csv). Those two pilots complete the assignment check for this registry. An enabled bit can go unused throughout a game. Keep these small draws separate from the large tournaments.

To repeat the later pilot, use a clean detached checkout of the publication revision, then run [publication.sh](reproduce/publication.sh) from that checkout with no existing output files. The runner builds its own executable and leaves the new files in that directory. For a current registry comparison, run `python3 registry_update.py --repo "$CIVVIS_REPO" --revision origin/main` in a disposable copy. The verifier expects the original publication.

## Read the evidence

The seven-day ledger through 06:31 UTC on December 12 recorded **33 wins in 200 Deity games** with one CIVVIS seat against five Firaxis players on Continents. CIVVIS won 7 of 127 games with Diplomatic victory disabled. When assigned Science, it won 27 of 129 games, including 22 Diplomatic victories. When assigned Culture, it won 0 of 46. Rival Science victories accounted for 113 of our 167 losses.

The Science simulations disable both Diplomatic and Religious victories. The comparable live Science group won **1 of 51** games. The original calibrated control won **9 of 64**. At the turn-100 checkpoint with both sides observed, the median live seat had six cities against the met Science leader’s eight. The simulated medians were eight and five. The original simulation systematically understates this particular disadvantage in these samples. Use a live cohort to check transfer. Sample sizes for hypothetical improvements are in [sample_sizes.csv](data/sample_sizes.csv).

The historical default lists already included a version of each of the 28 positively flagged families and none of the 18 negatively flagged families. We kept the deployment policy intact. Live lists can explicitly add weak historical treatments. A reported flag can be displaced by a sibling version or a host override. Verify the actual player on the game’s build.

The [live startup table](data/startup.csv) counts a name once per game in each of three lists from the first decider record. The treatment list reports the configuration, the forced list records overrides and the withheld list names exclusions by the ledger. All 200 games supplied all three lists. The live sample spans 163 distinct treatment lists in the recorded order. It reports 949 different names in total, including eight with negative self-play signals. The pinned common list includes six of the eight. Earlier headers also reported `boosted-bargain-first` in 71 games and `culture-deck-seats-the-great-person-cards` in 23. Versions, targets and force lists changed over the week. This is a coverage check. Pooling outcomes by a startup switch would confound strategy and build changes with the gene.

### What a header reproduces

The [replay audit](experiments/culture/readback/README.md) distinguishes live names from variable simulator settings. For example, the archived Science header listed ten superseded versions. Removing them leaves 866 names, including 35 fixed host settings. The simulator also needs five production settings recorded separately. That changes its count from 841 to 836. In the unforced case the live name count stayed at 341 and the simulator count rose from 306 to 311. The four rules examined in the [Science setup](experiments/culture/readback/science.json) remain active. The paired Science races use the original force arguments on matched builds. They do not depend on parsing the archived header. The verifier reconstructs the names and compares hashes with the simulator for six strategies on four inputs each.

## Where the Science race ended

The [first-result counts](data/race-progress.csv) stop when a winner is declared, even if simulated play continues. Of 42 live losses to rival Science, 21 had no finished Spaceport. The matching count in the original Theater control was 5 of 55. Only 6 of the 42 live losses had made it to the Expedition. The live ledger can lag a completion by one turn.

Six live losses had no recorded Rocketry. Of the 15 that reached Rocketry without completing a Spaceport, the median time left was 11 turns. The 21 that finished one took a median of 14 turns from Rocketry. Nine of the 15 showed active construction. In four, another item appeared at the front of the queue in a city with an unfinished site while no city was building a Spaceport. All four lost cities during the game. A permanent construction priority could compete with urgent defense. These are observational comparisons of groups selected by outcome.

[City observations](data/spaceport-frames.jsonl.gz) include the first nonempty board per turn from recorded Rocketry (turn 100 if unavailable) through the first finished site or the end. [Queue history](data/spaceport-choices.csv) counts a start when a site is placed, the queue shows a Spaceport or work is recorded. A quote needs a visible site and positive time estimate. An empty queue alone never counts as a pause. Saved states show what the player could see. They cannot establish the effect of a different order.

## Could passing on housing cost us citizens?

The 24 Prince and 32 Science comparisons below measured the first timing rule at `351a9b2f13`. The [original patch with regression tests](review/7085-pilot.patch) is separate from [the food exception](review/7085-food.patch), measured at `5644d89ac3`. The latter preserves the original priority for replacement districts and active Public Transport. Kongo’s Mbanza and this policy can both change a city’s food supply. The initial rule treated food as constant.

The [final proposal](review/7085.patch) at `c2bb027a45` also stops treating a completed expedition and the old turn cap as deadlines if a game continues after a decided result. Growth still has to arrive sooner. This affects neither a first victory nor the build used in the five-map diagnostic. With `--housing-update`, an archived replay uses `5644d89ac3` and fresh games use `c2bb027a45`. Build the latter from the repository.

Of 42 original Neighborhood reservations reproduced in replay, 32 matched the first recorded district observation in the same game and city on the very next turn. Ten were left unmatched to avoid pairing repeated orders with the wrong district. The [event table](experiments/housing/later-growth.csv) uses the original games only.

For 9 of 19 matched reservations the new rule would keep, the first observed population increase came after completion and before the end. The same was true for 4 of the 13 it would release. For example, Aduatuca had no food surplus at turn 176. Its original Neighborhood finished on turn 178 and population rose by turn 180. The replay offered a Chancery. The rule can miss later changes in food and amenities. A city can also grow for other reasons. These checks cannot establish what its population would have been with a different build.

The 32 matched Science races gave the same one win and 29 eventual landings per arm. Capped landing time changed by one turn in total. This is evidence of a queue change with an unresolved competitive effect.

One Kongo win moving to Vietnam accounted for the entire decrease in the Prince win contrast. We chose that game for a [follow-up](reproduce/housing-food-plan.txt) after seeing the result. The five-map prefix restores the original draw. Those five maps cannot establish the effect of the narrower proposal on new maps.

The ordinary journal omits decisions about cities. [A separate diagnostic](city_trace.py) adds the Cities and Economy topics and skips execution of the first four games while retaining the original index. The output has an explicit `instrumented-` revision and an incomplete batch header. Keep it out of the competition ledger. The offline checks compare the six seat records with the ordinary tournament, then drop the two added topics and require every remaining line to match the original journal.

The first additional difference between the control and the first timing rule appears at [entry 5,195](experiments/housing-followup/cities/summary.json). On turn 77 Mbanza Soyo selected a Neighborhood that the player estimated at 2.7 turns. The first timing rule instead let ordinary production choose the Oracle at roughly nine turns. Many decisions can change after that point. The [five replays](experiments/housing-followup/maps.csv) and [saved-turn comparisons](experiments/housing-followup/orders.csv) separate what we observed from questions about new games.

The [regression plan](reproduce/housing-regression-plan.txt) extends the narrower rule at `5644d89ac3` to all 24 original Prince maps. The [per-map comparison](experiments/housing-followup/regression.csv) uses the same original controls. The [summary](experiments/housing-followup/regression.json) separates the five already diagnosed maps from the remaining 19. We inspected all 24 original outcomes before this replay. None of these maps count as a new trial. Run `python3 food_check.py` to recompute both sets of comparisons.

Use separate output directories to inspect Kongo, replay the full block, or test the final rule independently. The first two commands use the archived version and verify each seat against the recorded gameplay. The third uses `c2bb027a45`, which includes the change for continuing past a victory.

```sh
python3 retest.py housing screen --housing-update --replay-seed 812145004 --journal --run --original-builds --out ../housing-review
python3 retest.py housing screen --housing-update --replay-seed 812145023 --jobs 2 --run --original-builds --out ../housing-regression
python3 retest.py housing screen --housing-update --seed 812231500 --games 96 --run --repo "$CIVVIS_REPO" --out ../updated-housing
```

## Recheck a saved Firaxis decision

The [order replay](replay_turn.py) pairs saved frames by game, turn, SHA-256 of the event prefix, and the decision target. It checks the selected program hashes and compares the complete derived record, including the order digest. Use `python3 verify.py --check-cache` to check all seven order programs and 17 tournament programs on the measurement host. The narrower housing rule is a third arm. Offline inspection and `--list` need only this folder.

```bash
python3 replay_turn.py charge
python3 replay_turn.py housing --list
python3 replay_turn.py theater
```

For an actual replay, add `--run` on the study Mac with the private game logs available. Each program reads a temporary copy of the event prefix. This does not send any orders to the active game. By default the runner selects the first changed turn in game and turn order. Choose another using the `--game` and `--turn` pair printed by `--list`. Add `--off` to recheck the same turn with the target removed. A user-supplied `--corpus` should point at the parent directory of the archived games.

## The Builder’s last job

The [fixture investigation](experiments/test-isolation/README.md) documents an intermittent parallel test failure, the serial check and a possible test-only fix. The fix is separate from the Builder proposal.

The initial 24-map strict comparison prompted a [predeclared repeat on 24 fresh maps](reproduce/charge-followup-plan.txt). These two comparisons and the separate Barbarian-only check share the same disabled control. We count it once.

These are orders proposed before host acceptance. A late Firaxis refusal can still leave the unit exposed after it gives up its retreat. Only the opt-in strict rule recovered 41 missing jobs on the same positions.

In the [Builder diagnostic](experiments/charge/diagnostic.json), the two digits mean strict civilian safety and the usual rule allowing work near raiders. The comparison re-plans each of the same boards without advancing it. The baseline game continues with `01`. Turning on strict safety (`11`) had removed 41 one-charge jobs that would consume the Builder without a move. The revision restores all 41 across four maps and 16 map-seat combinations. Job orders rise from 696 to 742 in 5,062 Builder observations. The other changes include five Builders with more than one charge, each in a plan where another Builder used a final charge. These totals count planning decisions, so one unit can appear at multiple turns. In the separate [saved-turn replay](experiments/charge/native.csv), the forced Barbarian rule changes one frame out of 47. The Builder holds in the control and receives a Mine order in the revision.

## Freeing Culture wildcards

The [policy probe](experiments/cards/diagnostic.json) checks recruitment on a copy of the board with exactly the price of the next Writer or Artist. It counts a held card when the real point balance already covers that price and the copy refuses recruitment because there is no space. The discovery build used an earlier deployment, so the matched comparison starts from 217 blocked observations. Consecutive observations of the same card for the same seat and map make one period even if the person on offer changes. The number of periods was similar, 34 before and 33 after. The longest fell from 32 turns to three. Turns after the first in a period fell from 183 to five. These beginning-of-turn readings can include a newly funded offer before the player can react. They do not show which policy changes the host would permit.

## Research pace and runtime

The [secondary checks](data/secondary.csv) look at changes in CPU per turn and technology count. We selected these measures after reviewing the initial reports. We used a two-sided Bonferroni threshold across 2,388 comparisons, then 126 one-sided comparisons in each later tournament, with the direction set by the initial estimate. At the 5% level, 13 of 41 CPU readings and 26 of 85 research readings passed both later checks. The engine records `techs_150` at Standard turn 150, which is turn 99 on the Online clock here. For games ending earlier it uses the final technology count. The technology contrast is marginal. When several versions exist, disabling one may leave a sibling active.

## Verify the archive

Use Python 3.10 or later with NumPy. The study used Python 3.12.0 and NumPy 2.1.3. Run these commands from the unpacked directory.

```bash
python3 -m unittest test_analysis
python3 verify.py
```

The verifier recalculates the main paired estimates and decision counts, checks game assignments and controls, reruns the comparison tool, and checks the file hashes. A checksum verifies file integrity against the included manifest. It does not authenticate the source of a downloaded archive. Keep an unchanged copy if rebuilding derived tables.

Run `python3 reports.py` to check the first 22 reports and `python3 latest.py` to rebuild the separate third check from report 23. The complete verifier recalculates all 23. With the study commits available locally, `python3 reports.py --repo "$CIVVIS_REPO"` compares the first 22 inputs to Git. Run `python3 latest.py --repo "$CIVVIS_REPO"` to compare report 23 to Git and refresh its registry.

The archive includes the Python comparison tool from PR #7121 and its dependency under the project license. Both files match merge commit `e545ab316c` byte for byte. Its final hosted job ran seven Python checks and skipped Rust for this tools and documentation change. The local Rust suite passed 11,009 tests. The focused Python suites passed in both normal and optimized mode, with 40 tests on the original branch and 45 on both the integration tree and the merged commit.

These commands reproduce the main turn-continuation result using only Python’s standard library.

```bash
tool=reproduce/revision/gene_revision.py
trial=experiments/frames
python3 "$tool" "$trial/screen-control.jsonl.gz" "$trial/screen-candidate.jsonl.gz"
python3 "$tool" "$trial/screen-control.jsonl.gz" "$trial/screen-candidate.jsonl.gz" --metric science --at-turn 100
python3 "$tool" "$trial/off-control.jsonl.gz" "$trial/off-candidate.jsonl.gz" --expect-identical
```

[tool-checks.json](data/tool-checks.json) records the calls and results used to cross-check this tool against the study’s separate calculations. The tool accepts one independent, all-seat, single-gene batch per build or a pair of deployment controls. Historical multi-gene screens use the project analyzer.

[Seat changes](data/seat-changes.csv) count wins for the same assigned seats before and after each change. The denominator is all seats assigned that state, including uniformly assigned maps. The intervals use 10,000 resamples of whole map pairs. The disabled seats can also lose or win more often when their opponents change. The separate within-map contrast uses mixed maps and compares the performance gap between states across the two builds.

## Run new self-play

The [seed table](data/seeds.csv) identifies which maps moved each win estimate. In an ordinary decided game the numerator changes by +1 when the winner changes from a disabled seat to an enabled seat and by −1 for the reverse. A new winner on the same side leaves it unchanged. For an undecided game use zero for that build, with the decided build scored as the winner’s assignment minus the proportion of seats enabled. Divide the sum of changes by the sum of map weights. In Science races score the designated seat’s first-result win as one and any other outcome as zero. The report checks these totals against the original paired analysis.

Print the build IDs, settings, seeds and commands first. Printing a plan does not launch games.

The **Inspect or replay one paired map** section also projects a plausible interval width for 96, 384 or 1,536 new pairs. It prices a Prince rerun using the sum of both builds’ average thread CPU seconds per game. These estimates exclude compilation, disabled controls and time spent waiting for other jobs. Different sample sizes in the menu start on the same example seed. Change the starting seed if you run more than one plan for the same comparison.

```bash
python3 retest.py frames screen
python3 retest.py housing race
python3 retest.py theater-holdout race
python3 timing.py --games 2
```

### Replay the exact builds on the study Mac

Run `python3 verify.py --check-cache` to verify the local binaries without starting a game.

The study saved 17 tournament executables in the local cache `~/Library/Caches/CIVVIS/gene-study-20261212`. This optional, removable cache is separate from the portable evidence. Both runners check the platform, architecture, source revision, program name and SHA-256 digest against the measured binaries. They stop if either executable is absent or changed. Replaying an archived seed adds no independent evidence. These commands launch games in new output directories.

```bash
python3 retest.py theater race --replay-seed 812120016 --run --original-builds --out ../replay-812120016
python3 retest.py housing screen --replay-seed 812145004 --journal --run --original-builds --out ../replay-812145004
python3 retest.py frames off --run --original-builds --out ../frames-off-control
python3 timing.py --run --original-builds --out ../preservation-rerun
```

For a Prince screen, the first seed and game index jointly determine the chair assignments. Using a middle seed as the start of a new batch can change the genes on the same map. The housing command runs the first five maps on both builds, checks all 60 seat records and saves the journal for map five. A single Science map takes one run per build. The results for a replay prefix describe that prefix only. Use `--seed` and `--games` for a fresh paired comparison.

The timing runner alternates which build plays first on each map. It checks all non-timing fields, reads one CPU record per game and saves `speed.json` and `speed.csv`. The macOS process counters are optional for a new run. To rebuild when the original cache is unavailable, replace `--original-builds` with `--repo "$CIVVIS_REPO"` after fetching the study revisions.

The [replay checks](data/replays.csv) cover both programs. The Theater example reproduces a Spain win on turn 216 and an Inca win on turn 215, respectively. The timing example, seed 812160007, matches the full headers and all six seat records on each original build once elapsed and CPU times are removed. We excluded reruns from the effect estimates.

### Rebuild from the repository

For a fresh experiment, set `CIVVIS_REPO` to the path of a local CIVVIS checkout with the trial commits. Squash merges can require the original pull-request head. The example uses PR #7077 and two new seed ranges. Choose unused ranges for subsequent independent trials. Use a trusted local directory for the optional cache.

```bash
git -C "$CIVVIS_REPO" fetch origin refs/pull/7077/head
python3 retest.py frames off --run --repo "$CIVVIS_REPO" --out ../frames-off-new \
  --build-cache ../gene-builds --seed 812230000 --games 3
python3 retest.py frames screen --run --repo "$CIVVIS_REPO" --out ../frames-new \
  --build-cache ../gene-builds --seed 812231000 --games 96 --jobs 2
```

The runner creates clean detached worktrees, builds each revision separately with Cargo’s locked CI profile and the developer tools, and writes to a new output directory. It checks hashes before reuse. Changing the compiler can change binaries even with the same source. These runs used Rust and Cargo 1.97.1 on arm64 macOS. If you change the toolchain, use a new cache. Source trees are removed after compilation. The cache retains the built binaries and Cargo products. The active Firaxis game, the continuous tournament writer and the published ledgers are never needed to run these tests.

| Trial | PR | Vary this gene | Prince map pairs | Calibrated map pairs |
|---|---|---|---:|---:|
| frames | 7077 | refusals-alone-reopen-the-turn | 96 | |
| theater | 7075 | culture-defense-theater-2 | 48 | 64 |
| theater-holdout | 7075 | same change, fresh maps | | 96 |
| housing | 7085 | neighborhood-houses-the-capped-city, first timing rule | 24 | 32 |
| charge | 7099 | civilian-out-of-reach | 24 | |
| charge-risk | 7099 | builder-barbarian-safety | 24 | |
| charge-holdout | 7099 | civilian-out-of-reach, fresh maps | 24 | |
| cards | 7117 | culture-deck-seats-the-great-person-cards | 24 | |

Use `screen` with `off` for Prince and `race` with `race-off` for Science. The two Builder screens share the same off control. The Theater holdout uses the original binaries and controls. All other tags remain on the background recorded for that pair. The cards trial uses the later 328-gene selection and assigns every seat to Culture. The other targeted screens use the original 311-gene background. Every variable tag missing from the first 20 reports was also drawn in a separate [48-map exposure check](experiments/uncovered/exposure.csv). A sampled flag can remain inactive throughout the game.

## What the numbers mean

The [split checks](data/splits.csv) break each Prince experiment down in two ways. The first two rows use the lower and upper halves of the seed window. The last three use victory settings. Each partition reconstructs the same overall change when weighted by the sum of within-map weights. These are descriptive checks selected after seeing results. They share observations with the main trial.

1. **Historical screening.** The source at `342f7659d8` contains 20 December standard continuous reports, 64,381 completed games and 386,286 seats. They cover 1,194 of the 1,213 screenable genes in a registry of 1,248. The remaining 35 are fixed adapters. We used disjoint batch seed ranges, inverse-variance weighting of adjusted estimates, a two-sided 5% Bonferroni threshold across tested versions, and sensitivity checks with one report omitted and a random-effects model. CPU estimates are combined on the log scale. The full-victory and rotating-victory settings are also shown separately. Published versions and backgrounds vary across reports.
2. **Replication.** PRs #7048, #7112 and #7152 supplied another 8,769, 6,575 and 8,829 completed games on disjoint seeds. We tested the direction of all 53 original flags in each, with a 53-test correction in each report. We saw the publication headlines before these checks. The later reports did not select the original flags. Direct version comparisons use the reported within-batch contrast and its error. Subtracting unrelated global ranks would discard covariance.
3. **Targeted games.** The tournament uses six seats, 74×46 Continents, nine city-states, Online speed, 250 turns, Prince players, Deity barbarians and the observed-player contract. One flag varies independently with probability 0.5. All chairs, strategies, civilizations, flag draws and blocked victories are paired by seed. The rotation closes no victories, Diplomatic only, or Diplomatic plus Religious. For each build, calculate the enabled-minus-disabled difference within each map and weight it by `on × off / players`. Subtract the old value from the new one. Uniform maps provide no within-map contrast. The estimate measures the change in relative performance against interacting opponents. The project analyzer’s marginal seat rate can differ.
4. **Uncertainty.** The report resamples whole map pairs 10,000 times. The CLI gives a paired standard error from the linearized ratio on mixed maps. Missing checkpoints use complete pairs. A zero empirical interval can mean no informative changes. The comparisons are exploratory and have no multiple-testing correction across secondary outcomes. The precision table shows illustrative 95% half-widths if pilot variability persisted at larger sizes. It leaves projections blank with fewer than five changed contrasts or zero observed variation. For Science wins it also gives an exact two-sided sign test on wins gained and lost.
5. **Science races.** Reuse the frozen Science list and calibrated Deity opponents. First-result wins are final. Play can continue for the landing outcome. The landing score is the completion turn up to 250, otherwise 251. Spaceport means a standing district. The project breakdown was added after seeing the first Theater results. The 96-map follow-up uses first-result wins as its primary measure. Gene removals reuse the first twelve original controls. The separate opponent comparison changes only the built-in field on those maps. Do not add reused maps to the independent sample count.
6. **Live observations.** The three archive subsets of order replays use event prefixes and saved decision times. The original build does not reproduce every logged choice. Changed orders do not establish downstream wins. Only derived decision records are distributed. At economic checkpoints we use the first eligible observation within two turns. The ordinary charts use each metric’s leading visible opponent. The Science breakdown instead holds the Science leader fixed for that reading. It splits total Science into city count, citizens per city and Science per citizen, averaging the six orders of replacing those factors. Difficulty bonuses are included. This is an accounting identity.
7. **Performance.** Separate gameplay-preserving measurements from strategy changes. Take one CPU observation per game and divide by turns. For unit preservation the two launch orders alternate over 12 pairs, with the flag sampled at 0.99. The run also measures retired instructions for each process, including startup. See [speed.py](speed.py) and [the launch script](reproduce/unit_bench.py). Activity on the shared host affects wall time. Timings from microbenchmarks and whole games cannot be added together.

## Rebuild the historical tables

The `versions` column in each family coverage CSV counts the versions listed in `flagged`. A family may have additional versions with estimates below the discovery threshold. For example, three versions of `battle-planner` were measured and one was flagged.

Use a working copy of this directory. The pinned Git objects must be available locally, including ledger revision `7d682d80dc`, the three later publications and the original registry. The source checkout’s tools should match the original revision. The historical scripts read recorded objects. They do not start the game.

In a fresh full clone, fetch the ledger and PR #7112 explicitly. Its original report and deployment list came from `087d9b2ec5`, a pre-merge revision absent from the history of `main`. The landed publication at `46c920a8c9` contains identical report and gene ledger files. To verify all review patches, also fetch each head listed in [the source table](review/sources.csv) as in the PR #7077 example above. The offline checks need no Git access.

```bash
git -C "$CIVVIS_REPO" fetch origin refs/heads/main refs/heads/ledger refs/pull/7112/head
git -C "$CIVVIS_REPO" cat-file -e '087d9b2ec5^{commit}'
git -C "$CIVVIS_REPO" cat-file -e '7d682d80dc^{commit}'
```

```bash
python3 study.py --repo "$CIVVIS_REPO"
python3 confirmation.py --repo "$CIVVIS_REPO"
python3 repeat.py --repo "$CIVVIS_REPO"
python3 secondary.py
python3 registry_update.py --repo "$CIVVIS_REPO"
python3 latest.py --repo "$CIVVIS_REPO"
python3 repeat.py --repo "$CIVVIS_REPO"
python3 ledger.py --repo "$CIVVIS_REPO"
python3 comparability.py --repo "$CIVVIS_REPO" --settings-only
python3 headers.py
python3 field.py
python3 leader_gap.py --repo "$CIVVIS_REPO"
python3 comparability.py
python3 spaceports.py
python3 growth_check.py
python3 playback.py
python3 precision.py
python3 seed_details.py
python3 pathways.py
python3 run_tool.py
python3 brief.py
python3 report.py
```

The source revisions, decision probes and scripts under `reproduce` document how the trials were collected. Replaying Firaxis orders from scratch requires the corresponding private event and decision logs. The archive verifier uses the saved derived records. To repeat the removal checks on a new binary, run the baseline again on that same binary. To re-extract the 42 queue histories, use `python3 port_frames.py --repo "$CIVVIS_REPO" --out fresh.jsonl.gz` with the ledger available and a new output filename. Run `python3 headers.py --repo "$CIVVIS_REPO" --out headers.jsonl.gz` to re-extract the decider lists.
