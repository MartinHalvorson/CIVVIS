# Fog-Honest Decision Ranker Pipeline (`city-site`, `early-prod-queue` & `war-go-no-go`)

This document records the end-to-end, zero-external-ML-dependency pipeline for
targeted learned + bounded-lookahead decision evaluation in CIVVIS across three
strictly fog-honest Deity decision domains:

1. **City-site selection (`CitySiteRanker`, v2 listwise Plackett-Luce / softmax margin)**
2. **Early production queue (`EarlyProdRanker`, turns 1–60, v2 listwise Plackett-Luce / softmax margin)**
3. **War go/no-go & target choice (`WarDecisionRanker`, v2 listwise Plackett-Luce / softmax margin)**

> **Status (2026-12-26, Round 5): All three fog-honest domains, `#10176`-calibrated `rhai-5-live` parity, declaration-triggered active-war sampling, and CRN multi-rollout variance reduction (`--rollout-repeats R`) are implemented, tested, and empirically audited; NOT promoted to default play.**
> - **`#10176`-calibrated `rhai-5-live` parity in `decision_corpus`:** Synced
>   `decision_corpus.rs` to the exact 5/5-passing `RHAI_LIVE_ARGS` from `#10176`
>   (`--rival-war-pace 560`, `live_army`, `--rival-luxury-sales 60`,
>   `--rival-live-yields` RHAI curve, `--rival-peace-rate 65`,
>   `native_competitions = true`, `set_rival_votes_as_rhai_five()`), moving the
>   baseline on seeds `97200000..31` from `40.6%` t100 survival / `4.16` cities
>   lost (`#9383`) to **`84.4%` t100 survival (`90.6%` t80, `75.0%` t120),
>   `1.28` cities lost, `88.5` t100 prod** (matching `#10176`'s `85.9%–87.5%` /
>   `1.09` live-calibrated field check).
> - **CRN multi-rollout RHAI variance reduction (`--rollout-repeats R`):**
>   Evaluating all `K` candidates across `R=3` shared deterministic rival-war-pace
>   and host-tactics RNG offsets (`rollout_seed_offset`, with `r=0` bit-identical
>   to `R=1`) cut single-rollout candidate payoff variance `3.00×` (`0.04623 ->
>   0.01541`) and cut pairwise-difference variance **`7.89×`** over unpaired
>   `R=1` (`2.63×` from CRN pairing × `3.00×` from `R=3`, across `240` decisions /
>   `1,346` candidates / `4,038` rollouts). On `40` train / `24` disjoint val
>   seeds, `R=3` lifted `EarlyProdRanker` from `0.0%` coverage (`l2=25`,
>   `AUC=0.5394`, FAIL) to `12.5%` coverage (`l2=10`, `AUC=0.5527`, `8/0/1`
>   override hit rate, `gated_lift = +0.0152`, `PASS` on `R=1` val).
> - **Declaration-triggered active-war sampling (`--trigger declaration`):**
>   Broke `#9383`'s `scripted_war = 0/286` all-peace deadlock (`scripted_war =
>   15/317` train, `8/149` val; `corr(is_war, is_scripted) = -0.924` vs `-1.000`)
>   and **passed the strict fail-closed trainer gate** (`AUC = 0.7295`, `BCE =
>   0.6043` vs `0.6379` heur, `top1_NLL = 0.8199` vs `0.9150` uniform,
>   `coverage = 34.9%`, `gated_lift = +0.0102`, `W/T/L = 24/9/19`).
> - **Honest unseen paired Deity gate verdict (320 paired maps = 640 games):**
>   - `EarlyProdRanker` v2 (`R=3`, `gate=PASS`) raised `rhai-5-live` t120
>     survival `+3.1 pp` (`75.0%` vs `71.9%`) and cities founded `+0.36..+0.88`
>     across profiles, but compounding `~30%` repeated overrides across turns
>     1–60 over-indexed on early Settlers, hurting `cities_lost100` (`+0.21..+0.42`),
>     `t100_prod` (`-8.0..-13.5`), and `deity-no-diplo-religion` wins (`0/48` vs
>     `5/48`, `score_ratio -0.0714`, `z=-3.24`).
>   - Declaration-triggered `WarDecisionRanker` v2 (`gate=PASS`) opened selective
>     opportunistic wars on `deity-no-diplo-religion` (`0.17` vs `0.00`,
>     `score_ratio +0.0006`, `z=+1.07`) with `0/48` duel changes and `1/64`
>     `rhai-5-live` change (`score_ratio -0.0021`, `z=-1.00`), yielding `+0.0 pp`
>     full-game wins across 160 unseen maps.
>   - Stock `AdvancedAi` therefore keeps **`city_site_ranker = None`**,
>     **`early_prod_ranker = None`**, and **`war_decision_ranker = None`**
>     (**`0.0%` overhead**, bit-identical production play, and zero opt-in genes
>     added to `genes.rs`).

## 1. Architecture

The pipeline has four cleanly decoupled layers:

1. **Shared library rival war-pace harness (`src/rival_war_pace.rs`,
   `src/rival_war_pace/rival_army.rs`, `src/rival_war_pace/rival_moods.rs`)**:
   - Shared verbatim by `src/bin/gene_screen.rs` (bit-for-bit unchanged) and
     `src/bin/decision_corpus.rs`.
   - `rollout_seed_offset(base_seed, repeat_index)` and
     `PacedSeat::reseed_for_rollout(repeat_index)` provide deterministic
     splitmix64 CRN salt offsets for `--rollout-repeats R` (`repeat_index == 0`
     is an exact no-op so `R = 1` and `gene_screen` remain bit-identical).
   - `decision_corpus.rs` matches `#10176`'s 5/5-passing `RHAI_LIVE_ARGS` for
     `rhai-5-live` (`war_pace=560`, `live_army=true`, `ai_luxury_sale_pct=60`,
     `RivalYieldCurve::of_rhai()`, `peace_rate=65`, `native_competitions=true`,
     `set_rival_votes_as_rhai_five()`).

2. **Rust fog-honest feature extractors, bounded lookahead, and listwise
   rankers (`src/ai/decision_ranker.rs`, `src/ai/advanced/early_prod_ranker_hook.rs`,
   `src/ai/advanced/war_decision_ranker_hook.rs`)**:
   - **`CitySiteRanker`** (`civvis-city-site-ranker-v2`, 26 features,
     `FEATURE_NAMES`): fog-honest siting features + 40-turn stack-only
     `bounded_city_horizon_payoff`, stack-allocated softmax (`libm::exp`).
   - **`EarlyProdRanker`** (`civvis-early-prod-ranker-v2`, 32 features,
     `EARLY_PROD_FEATURE_NAMES`): strictly fog-honest turns `1..=60` city
     production features over deduplicated strategic buckets (**Settler**,
     **Military**, **Walls**, **District**, **Building**, **Civilian**) with
     sub-type indicators (`is_ranged_military`, `is_campus_or_holy_site`,
     `is_encampment`, `is_builder`, `is_scout`, `is_trader`), build tempo
     (`turns_to_complete`, `item_cost_norm`), and 16 context-by-bucket
     interactions (`ix_walls_x_threat`, `ix_walls_x_frontier`,
     `ix_military_x_threat`, `ix_military_x_power_gap`, `ix_settler_x_safe_early`,
     `ix_settler_x_threat`, `ix_district_x_peace`, `ix_builder_x_tile_pressure`,
     `ix_turns_x_threat`, etc.). Public rival power reads ONLY
     `observed_military_power` (never hidden rival treasuries), units check
     `is_visible(u.pos) && unit_visible_to`, cities check `explored` only, and
     resources check `resource_visible_to`. Proven bit-for-bit fog-honest by
     `early_prod_feature_extractor_is_strictly_fog_honest` under simultaneous
     mutation of hidden tiles, hidden cities/walls, hidden units, and hidden
     treasuries.
   - **`WarDecisionRanker`** (`civvis-war-decision-ranker-v2`, 24 features,
     `WAR_FEATURE_NAMES`): fog-honest war-readiness and target-choice features
     comparing `StayAtPeace` vs each legal `Declare(target)`.
   - All three rankers validate schema, feature names, and finiteness at load
     time, fail closed on non-finite inputs, use stack-allocated `libm::exp`
     softmax for native/`wasm32` parity, and abstain to the scripted choice
     below `min_margin`.

3. **Counterfactual Deity corpus collector and paired evaluator
   (`src/bin/decision_corpus.rs`, behind `--features developer-tools`)**:
   - `collect --domain city-site`: pins up to `M` diverse legal Settler plots
     and rolls forward `H` turns across `--rollout-repeats R` CRN repeats.
   - `collect --domain early-prod-queue`: clones at idle-city decisions in
     turns `1..=60`, pins each strategic-bucket candidate until completion, and
     rolls forward 40 Online turns across `--rollout-repeats R` CRN repeats,
     recording mean `payoff`, `payoff_std`, `payoff_spread`, and
     `repeat_payoffs`.
   - `collect --domain war-go-no-go --trigger {general,declaration}`:
     `--trigger declaration` targets scripted `DeclareWar` turns and live
     staged-army / local-front-advantage checkpoints (including
     `deity-domination-active` and optional `--seat-target` /
     `--seat-cheat-level` for active-war corpus sampling).
   - `eval`: loads optional `--city-ranker`, `--prod-ranker`, and/or
     `--war-ranker` artifacts (or `--baseline-only`) on unseen paired Deity
     maps, reporting wins, `alive t80/t100/t120`, `cities_lost100`,
     `t100_prod`, `score_ratio` (`delta`, `z`), cities founded/taken, rival/own
     wars, override rates, and changed games.

4. **Pure-stdlib reproducible trainer (`tools/train_decision_ranker.py`,
   unit tests in `tools/test_train_decision_ranker.py`)**:
   - Supports `--domain {city-site,early-prod-queue,war-go-no-go}` with zero
     external ML dependencies, strict disjoint seed splits, inner 4-fold
     seed-grouped CV, Plackett-Luce listwise optimization, out-of-fold
     temperature calibration, corpus repeat/dispersion & scripted-war stats,
     and a fail-closed validation quality gate.

### The production ranker keeps to its horizon (2026-12-29)

A payoff in the `early-prod-queue` corpus is what one pinned build is worth
after 40 turns in which everything else is scripted. It says nothing of a second
override inside those turns, and Round 5's ranker made one at 30% of its
decisions. The corpus horizon is now part of the artifact (`horizon_turns`,
written by the trainer), and after an override the hook leaves every city's
queue to scripted play for that many turns. An artifact without the field, or
with 0, plays as before.

One set of weights (112 training maps from seed 98100000, 40 to check on from
98400000, `--rollout-repeats 3`), played with and without the wait on 96 unseen
maps a profile:

| The wait against no wait, map by map | `rhai-5-live` | `deity-no-diplo-religion` |
|---|---:|---:|
| overrides, share of decisions | 25% to 11% | 11% to 7% |
| score ratio | **+0.024 (z 3.3)** | -0.013 (z -1.1) |
| Production at turn 100 | +7.2 (z 2.1) | -1.4 (z -0.4) |
| cities lost by turn 100 | -0.27 (z -2.4) | -0.02 (z -1.0) |
| cities founded | -0.60 (z -3.8) | +0.05 (z 0.5) |

So the wait takes back the Settlers the ranker overbuilt on the board it was
trained for, and changes nothing measurable on the other. **Neither version is
promoted.** Against scripted play the waiting one reads +0.012 (z 1.5) and +0.011
(z 0.8), and its training gate fails: it orders pairs of builds barely better
than the heuristic does (AUC 0.599 against 0.586). A first try with one rollout
a build and 56 maps never overrode anything.

### Every repeat rolls its own dice (2026-12-31)

`--rollout-repeats R` gave each repeat other dice for the rivals' declarations and their
soldiers only. The board kept its own, so fights, villages and Barbarian camps fell out the
same way in every repeat and the mean over them kept that luck. On Religion games at Deity
the worth of a build against the scripted one agreed between two such repeats at a
correlation of 0.43 (24 games). With other dice for the board too it is 0.09 (50 games):
most of what looked like agreement was one roll of the dice counted twice. From repeat 1 on
the board now rolls its own, the same for every candidate of the repeat. Payoff spreads and
variance ratios measured before this date, those of Round 5 above among them, understate the noise.
`--rollout-repeats 1` plays as before.

### A better build each time, no more games won (2026-12-31)

Asked again for the seat of the 100-game benchmark: Religion at Deity with only the Diplomatic
victory off. `--profile deity-no-diplo-religion` cannot ask it. Religious Victory is off there too, and
the payoff counts no Faith. A collector inside `gene_screen` played the benchmark's own table (at
`3117e383da`) and read a build by the seat's chance of winning at turns 60, 80 and 100. That chance comes from a
logistic over 15,000 whole games (AUC 0.79, 0.83 and 0.87 on games held out).

- **The decisions can be improved.** 1,153 idle-city decisions of turns 1 to 60, 200 games, about seven
  builds each, two rollouts a build with separate dice. The build that did best in one rollout was worth
  1.14 ± 0.26 points of wins more than the scripted one in the other. In place of the
  scripted build a Settler was worth +0.71 ± 0.28 and a Campus -2.09 ± 0.51; a Builder in place of a Settler, -1.46 ± 0.51.
- **A linear model finds some of it:** +0.4 to +0.5 (± 0.23) a decision on games held out.
- **The games do not follow.** On 300 maps the shipped queues won 111. The model, fitted before the last of
  those decisions were in, won 102 overriding whenever it saw a gain, 107 asking for a gain of one point, and 108
  asking for that and then waiting 30 turns. Its overrides are nearly all Settlers, and they pile up.

This is Round 5's finding again, with a payoff that is the win itself, a separate roll of the dice for each
rollout and the right table: **a gain measured with everything after it scripted does not add up when it is
taken again and again.** More decisions or a better model of one step will not mend that. In one rollout the
difference between two builds carries about 10 points of luck, so whatever comes next has to be judged on whole games. Nothing is switched on.

## 2. Reproducibility Commands (Round 5)

```bash
# Build optimized developer-tools binary
cargo build --profile ci --locked --features developer-tools --bin decision_corpus

# 1. Verify #10176-calibrated rhai-5-live baseline parity
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile rhai-5-live --baseline-only --games 32 --start-seed 97200000 --jobs 4

# 2. Collect R=3 early-prod-queue train (56 seeds, 8-seed chunks) & disjoint val (24 seeds)
for s in 95220000 95220008 95220016 95220024 95220032 95220040 95220048; do
  perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
      --domain early-prod-queue --profile rhai-5-live --games 8 --start-seed $s \
      --horizon 40 --max-decisions-per-game 3 --candidates 6 --rollout-repeats 3 \
      --jobs 4 --out /tmp/r5_7_prod_train_r3_${s}.jsonl
done
cat /tmp/r5_7_prod_train_r3_*.jsonl > /tmp/r5_7_prod_rhai_train56_r3.jsonl

for s in 95420000 95420008 95420016; do
  perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
      --domain early-prod-queue --profile rhai-5-live --games 8 --start-seed $s \
      --horizon 40 --max-decisions-per-game 3 --candidates 6 --rollout-repeats 3 \
      --jobs 4 --out /tmp/r5_7_prod_val_r3_${s}.jsonl
done
cat /tmp/r5_7_prod_val_r3_*.jsonl > /tmp/r5_7_prod_rhai_val_r3.jsonl

# 3. Collect declaration-triggered active-war corpora (113 active train / 51 disjoint val seeds)
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-domination-active --trigger declaration \
    --games 32 --start-seed 95910000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_active_train.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-domination-active --trigger declaration \
    --games 16 --start-seed 95950000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_active_val.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-domination-active --trigger declaration --seat-cheat-level 4 \
    --games 32 --start-seed 95930000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_active_l4_train.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-domination-active --trigger declaration --seat-cheat-level 4 \
    --games 16 --start-seed 95970000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_active_l4_val.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-duel-domination --trigger declaration --seat-cheat-level 4 \
    --games 32 --start-seed 95940000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_duel_l4_train.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-duel-domination --trigger declaration --seat-cheat-level 4 \
    --games 16 --start-seed 95980000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_duel_l4_val.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-no-diplo-religion --trigger declaration --seat-target domination \
    --games 32 --start-seed 95920000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_nodip_train.jsonl
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus collect \
    --domain war-go-no-go --profile deity-no-diplo-religion --trigger declaration --seat-target domination \
    --games 16 --start-seed 95960000 --horizon 40 --max-decisions-per-game 4 --candidates 4 \
    --jobs 4 --out /tmp/r5_7_war_nodip_val.jsonl

# 4. Train listwise v2 rankers (strict fail-closed quality gate)
python3 tools/train_decision_ranker.py --domain war-go-no-go --objective listwise \
    --train-data /tmp/r5_7_war_active_train.jsonl /tmp/r5_7_war_active_l4_train.jsonl \
      /tmp/r5_7_war_duel_l4_train.jsonl /tmp/r5_7_war_nodip_train.jsonl \
    --val-data /tmp/r5_7_war_active_val.jsonl /tmp/r5_7_war_active_l4_val.jsonl \
      /tmp/r5_7_war_duel_l4_val.jsonl /tmp/r5_7_war_nodip_val.jsonl \
    --min-payoff-gap 0.03 --min-margin 0.06 --out /tmp/r5_7_war_ranker_v2_decl.json

python3 tools/train_decision_ranker.py --domain early-prod-queue --objective listwise \
    --train-data /tmp/r5_7_prod_rhai_train_r3.jsonl \
    --val-data /tmp/r5_7_prod_rhai_val_r1.jsonl \
    --min-payoff-gap 0.03 --min-margin 0.04 --out /tmp/r5_7_prod_ranker_r3_on_r1.json

# 5. Evaluate on strictly unseen paired Deity seeds (160 pairs each = 640 games)
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile rhai-5-live --prod-ranker /tmp/r5_7_prod_ranker_r3_on_r1.json \
    --games 64 --start-seed 96510000 --jobs 4
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile deity-no-diplo-religion --prod-ranker /tmp/r5_7_prod_ranker_r3_on_r1.json \
    --games 48 --start-seed 96520000 --jobs 4
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile deity-duel-domination --prod-ranker /tmp/r5_7_prod_ranker_r3_on_r1.json \
    --games 48 --start-seed 96530000 --jobs 4
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile rhai-5-live --war-ranker /tmp/r5_7_war_ranker_v2_decl.json \
    --games 64 --start-seed 96610000 --jobs 4
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile deity-no-diplo-religion --war-ranker /tmp/r5_7_war_ranker_v2_decl.json \
    --games 48 --start-seed 96620000 --jobs 4
perl -e 'alarm 600; exec @ARGV' nice -n 10 ./target/ci/decision_corpus eval \
    --profile deity-duel-domination --war-ranker /tmp/r5_7_war_ranker_v2_decl.json \
    --games 48 --start-seed 96630000 --jobs 4
```

## 3. Empirical Results — Round 5 (2026-12-26, `mbp-m5-max-128`)

### A. `#10176` `rhai-5-live` Calibration Sync Parity

| Harness (`rhai-5-live`, 120t) | Maps (Seeds) | Rival Wars / Game | Alive t80 | Alive t100 | Alive t120 | Cities Lost t100 | t100 Prod |
|---|---:|---:|---:|---:|---:|---:|---:|
| `#9074` (no `rival_war_pace` / `rival_army`) | 48 (`96200000..47`) | — | `100.0%` | `100.0%` | — | `0.19` | `102.0` |
| `#9383` (`war_pace=525`, pre-`#10176`) | 32 (`97200000..31`) | `2.38` | `78.1%` | `40.6%` | — | `4.16` | `21.4` |
| **Round 5 (`#10176` synced: `560`, `live_army`, `lux=60`, `live_yields`, `peace=65`)** | 32 (`97200000..31`) | **`2.44`** | **`90.6%`** | **`84.4%`** | **`75.0%`** | **`1.28`** | **`88.5`** |
| **Round 5 control arm (`96510000..63`)** | 64 | `2.73` | `84.4%` | `78.1%` | `71.9%` | `1.09` | `89.1` |

### B. Multi-Rollout RHAI Variance Reduction Ablation (`R=1` vs `R=3`, `early-prod-queue`)

Across **80 disjoint `rhai-5-live` seeds** (`56` train `95220000..55` + `24` val
`95420000..23`, `240` decisions, `1,346` candidates, `4,038` matched 40-turn
rollouts; bit-for-bit `R=1 == repeat_payoffs[0]` verified across 6 decisions /
34 candidates):

| Estimator / Variance Metric (`240` decisions, `1,346` candidates) | Variance | SD / SE | Reduction vs Unpaired `R=1` |
|---|---:|---:|---:|
| Single-rollout candidate payoff (`R=1`) | `0.04623` | `0.2150` (mean spread `0.2525`) | `1.00×` |
| Mean-of-3 candidate payoff (`R=3`) | `0.01541` | `0.1241` | **`3.00×`** (`42.3%` SE cut) |
| Pairwise candidate diff `p_i - p_j` (unpaired independent `R=1`) | `0.09440` | `0.3072` | `1.00×` |
| Pairwise candidate diff `p_i - p_j` (CRN-paired `R=1`) | `0.03587` | `0.1894` | **`2.63×`** |
| **Pairwise candidate diff `p_i - p_j` (CRN-paired `R=3`)** | **`0.01196`** | **`0.1094`** | **`7.89×`** |

Single-repeat top-1 agreement across repeats was only **`23.1%` (`166/720`)**,
confirming substantial rival-war-roll stochasticity at `R=1`.

| Train Split / Repeats | Eval Target (`24` Disjoint Val Seeds, `72` Dec) | `l2 / T` | Val BCE (Heur / Const) | Val Brier | Val AUC (Heur) | Val Top-1 NLL (Unif) | Val Cov (`min_margin=0.04`) | Gated Lift (`W/T/L`) | Gate |
|---|---|---|---:|---:|---:|---:|---:|---:|---|
| 40 seeds `R=1` | `R=3` val | `25 / 0.771` | `0.6909` (`0.7095 / 0.6931`) | `0.2489` | `0.5394` (`0.4777`) | `1.7050` (`1.7041`) | `0.0%` (`0/72`) | `+0.0000` (`0/0/0`) | FAIL |
| **40 seeds `R=3`** | `R=3` val | `10 / 0.686` | **`0.6896`** (`0.7126 / 0.6931`) | **`0.2482`** | **`0.5527`** (`0.4777`) | `1.7126` (`1.7041`) | **`12.5%`** (`9/72`) | **`+0.0075`** (`8/0/1`) | DIAG |
| 40 seeds `R=1` | `R=1` val | `25 / 0.771` | `0.6889` (`0.6928 / 0.6931`) | `0.2479` | `0.5703` (`0.5295`) | `1.6979` (`1.7040`) | `0.0%` (`0/72`) | `+0.0000` (`0/0/0`) | FAIL |
| **40 seeds `R=3`** | `R=1` val | `10 / 0.686` | **`0.6854`** (`0.6937 / 0.6931`) | **`0.2462`** | `0.5672` (`0.5295`) | **`1.6965`** (`1.7040`) | **`12.5%`** (`9/72`) | **`+0.0152`** (`8/0/1`) | **PASS** |
| **56 seeds `R=1`** | `R=1` val | `1.5 / 0.986` | **`0.6813`** (`0.6922 / 0.6931`) | **`0.2442`** | **`0.5862`** (`0.5295`) | **`1.6818`** (`1.7040`) | **`33.3%`** (`24/72`) | **`+0.0255`** (`15/0/9`) | **PASS** |
| 56 seeds `R=1` | `R=3` val | `1.5 / 0.986` | `0.6850` (`0.7075 / 0.6931`) | `0.2459` | `0.5732` (`0.4777`) | `1.7040` (`1.7041`) | `33.3%` (`24/72`) | `+0.0164` (`16/0/8`) | DIAG |
| 56 seeds `R=3` | `R=3` val | `0.5 / 1.029` | `0.6881` (`0.7081 / 0.6931`) | `0.2474` | **`0.5737`** (`0.4777`) | `1.7235` (`1.7041`) | `5.6%` (`4/72`) | `+0.0017` (`3/0/1`) | DIAG |

### C. `EarlyProdRanker` v2 (`R=3`, `gate=PASS`) — Strictly Unseen Paired Deity Gameplay (160 Maps = 320 Games)

| Unseen Profile (`war_pace`) | Pairs (Seeds) | Wins (Treat vs Ctrl) | Alive t80 / t100 / t120 | Cities Lost t100 | t100 Prod | Score Ratio (`Δ`, `z`) | Cities Founded | Prod Ranker Activity (`changed`) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `rhai-5-live` (`560`) | 64 (`96510000..63`, 120t) | `0/64` vs `0/64` | **`85.9 / 78.1 / 75.0`** vs `84.4 / 78.1 / 71.9` | `1.47` vs `1.09` (`+0.38`) | `79.6` vs `89.1` (`-9.5`) | `0.217x` vs `0.231x` (`-0.0141`, `z=-1.66`) | **`6.50` vs `6.14`** | `548/1785` (`30.7%`, `61/64`) |
| `deity-no-diplo-religion` (`100`) | 48 (`96520000..47`, 250t) | `0/48` vs `5/48` (`-10.4 pp`, `p=0.0625`) | `100.0 / 100.0 / 100.0` vs `100.0 / 100.0 / 100.0` | `0.29` vs `0.08` (`+0.21`) | `156.9` vs `170.3` (`-13.5`) | `0.540x` vs `0.611x` (`-0.0714`, `z=-3.24`) | `9.21` vs `9.06` | `434/1452` (`29.9%`, `48/48`) |
| `deity-duel-domination` (`1500`) | 48 (`96530000..47`, 250t) | `0/48` vs `0/48` | `97.9 / 97.9 / 95.8` vs `100.0 / 100.0 / 93.8` | `1.56` vs `1.15` (`+0.42`) | `83.8` vs `91.8` (`-8.0`) | `0.187x` vs `0.201x` (`-0.0137`, `z=-0.92`) | **`8.40` vs `7.52`** | `421/1506` (`28.0%`, `48/48`) |

**Key empirical insight on sequential early-production overrides:** One-step
40-turn counterfactuals cleanly identified causal payoff signal (`AUC =
0.55–0.59` vs `0.48–0.53` heuristic; top positive weights on
`ix_settler_x_safe_early`, `bucket_settler`, `ix_settler_x_pop`,
`ix_settler_x_capital`, and negative weight on `ix_settler_x_threat` /
`ix_builder_x_tile_pressure`), boosting t120 RHAI survival `+3.1 pp` and
founded cities `+0.36..+0.88`. However, applying that one-step model repeatedly
at `~30%` override frequency across every idle city in turns `1..=60` suffered
classic sequential compounding / covariate shift (over-building Settlers at the
expense of Builders, Monuments/Granaries, and garrison tempo), costing `-8.0` to
`-13.5` t100 Production and `-10.4 pp` wins on `deity-no-diplo-religion`.
Default production `AdvancedAi` therefore keeps `early_prod_ranker = None`
(`0.0%` overhead).

### D. Declaration-Triggered `WarDecisionRanker` (`--trigger declaration`) — Disjoint Train / Validation & Unseen Deity Eval

- **Train split (`113` active seeds, `317` decisions, `scripted_war = 15/317`):**
  `deity-domination-active` L2 (`32`g, `93` dec, `5` sw) + L4 (`32`g, `99` dec,
  `8` sw) + `deity-duel-domination` L4 (`32`g, `44` dec, `2` sw) +
  `deity-no-diplo-religion` dom (`32`g, `81` dec, `0` sw).
  `corr(is_war_action, is_scripted_choice) = -0.9241` (collinearity broken vs
  `-1.0000` in `#9383`).
- **Disjoint Val split (`51` active seeds, `149` decisions, `scripted_war = 8/149`):**
  `deity-domination-active` L2 (`16`g, `43` dec, `1` sw) + L4 (`16`g, `54` dec,
  `6` sw) + `deity-duel-domination` L4 (`16`g, `25` dec, `1` sw) +
  `deity-no-diplo-religion` dom (`16`g, `27` dec, `0` sw).
  `corr(is_war_action, is_scripted_choice) = -0.9118`.

| Metric (`51` Disjoint Val Seeds, `149` War Decisions) | Constant / Uniform | Scripted Heuristic | Declaration-Triggered `WarDecisionRanker` (`l2=0.2, T=0.819`) |
|---|---:|---:|---:|
| Pairwise BCE / Brier | `0.6931 / 0.2500` | `0.6379 / 0.2229` | **`0.6043 / 0.2099`** |
| Pairwise ROC-AUC / Accuracy | `0.5000 / 50.0%` | `0.6933 / 65.1%` | **`0.7295 / 66.8%`** |
| Listwise Top-1 NLL / Brier / Acc | `0.9150 / 0.5726 / —` | — | **`0.8199 / 0.4951 / 57.8%`** |
| Val Override Coverage (`min_margin=0.06`) | — | `0.0%` | **`34.9%` (`52/149`)** |
| Ranked / Gated Lift vs Expert (`W/T/L`) | — | `0.0` | **`+0.0103` / `+0.0102` (`24/9/19`)** |
| Strict Fail-Closed Trainer Gate | — | — | **`PASS` (7/7 checks)** |

Top standardized weights: `score_ratio_ln` `+0.307`, `tech_lead` `+0.243`,
`own_economy_strength` `+0.197`, `own_siege_readiness` `+0.135`,
`is_war_action` `-0.131`, `turn_fraction` `-0.129`.

**Strictly unseen paired Deity gameplay (`160` Maps = `320` Games):**

| Unseen Profile (`war_pace`) | Pairs (Seeds) | Wins (Treat vs Ctrl) | Alive t80 / t100 / t120 | Cities Lost t100 | Score Ratio (`Δ`, `z`) | Own Wars Opened (T vs C) | War Ranker Activity (`changed`) |
|---|---|---:|---:|---:|---:|---:|---:|
| `rhai-5-live` (`560`) | 64 (`96610000..63`, 120t) | `0/64` vs `0/64` | `87.5 / 78.1 / 71.9` vs `87.5 / 78.1 / 71.9` | `1.45` vs `1.44` (`+0.02`) | `0.200x` vs `0.202x` (`-0.0021`, `z=-1.00`) | `0.02` vs `0.00` | `1/4566` (`0.0%`, `1/64`) |
| `deity-no-diplo-religion` (`100`) | 48 (`96620000..47`, 250t) | `2/48` vs `2/48` | `100.0 / 100.0 / 100.0` vs `100.0 / 100.0 / 100.0` | `0.17` vs `0.17` (`+0.00`) | **`0.583x` vs `0.582x` (`+0.0006`, `z=+1.07`)** | **`0.17` vs `0.00`** | `7/6419` (`0.1%`, `3/48`) |
| `deity-duel-domination` (`1500`) | 48 (`96630000..47`, 250t) | `0/48` vs `0/48` | `100.0 / 100.0 / 97.9` vs `100.0 / 100.0 / 97.9` | `0.88` vs `0.88` (`+0.00`) | `0.209x` vs `0.209x` (`+0.0000`, `z=0.00`) | `0.00` vs `0.00` | `0/1252` (`0.0%`, `0/48`) |

Default production `AdvancedAi` keeps `war_decision_ranker = None` (`0.0%` overhead).

## 4. Historical Results — Round 4 (`#9383`, 2026-12-24) & `#9074`

- **Round 4 (`#9383`, `CitySiteRanker` v2 & general-sampled `WarDecisionRanker` v2):**
  - Upgrading `CitySiteRanker` from v1 pairwise max-sibling (`#9074`, `34.0%–39.2%`
    live overrides at `K<=16`, `145/160` games altered) to v2 listwise softmax
    margin calibrated live overrides down to `5.2%` on duel and `21.6%–22.5%` on
    6P (`46/160` games altered), with neutral full-game win delta (`+0.0 pp`,
    `0/64` duel, `0/48` RHAI, `3/48 vs 3/48` `deity-no-diplo-religion`).
  - General-sampled `WarDecisionRanker` v2 on `148` seeds (`286` decisions)
    captured `scripted_war = 0/286`, `AUC = 0.8535` overall (`0.8815` war-vs-peace),
    `0.0%` val coverage, and `-0.0019` (`z=-1.06`) score ratio on 112 unseen maps.

## 5. Follow-Up Directions

1. **DAgger / Iterative On-Policy Early-Production Collection with Empire-Wide
   Bucket Quotas:** Single-step counterfactuals showed genuine per-decision
   causal signal (`AUC 0.55–0.59`, `+3.1 pp` RHAI t120 survival), but repeated
   `~30%` overrides shifted the empire state distribution (too many Settlers,
   too few Builders/garrisons). Adding empire-level active-queue / existing-unit
   count interactions (e.g., `settlers_in_flight`, `military_per_city`,
   `builders_per_city`) plus 1–2 rounds of on-policy DAgger collection under the
   ranker's own trajectory directly addresses covariate shift.
2. **War-Target Ranking Inside Active Domination Campaigns:** On uncheated
   Deity, stock `AdvancedAi` opens almost no early wars, so `WarDecisionRanker`
   only fires on `0.1%` of turns (`deity-no-diplo-religion`, `+0.0006` score
   ratio). Evaluating `WarDecisionRanker` inside `rhai-5-live-science` or
   mid-game Domination breakouts (plus training a paired **peace-timing /
   war-termination** ranker for defensive RHAI wars) targets the decisions that
   actually fire in every Deity game.
