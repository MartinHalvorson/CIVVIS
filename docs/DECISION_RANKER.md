# Fog-Honest Decision Ranker Pipeline (`city-site` & `war-go-no-go`)

This document records the end-to-end, zero-external-ML-dependency pipeline for
targeted learned + bounded-lookahead decision evaluation in CIVVIS across two
strictly fog-honest Deity decision domains:

1. **City-site selection (`CitySiteRanker`, v2 listwise Plackett-Luce / softmax margin)**
2. **War go/no-go & target choice (`WarDecisionRanker`, v2 listwise Plackett-Luce / softmax margin)**

> **Status (2026-12-24): Infrastructure upgraded and empirically audited; NOT promoted to default play.**
> - **Listwise pool-size calibration (`K=4` vs `K=16`) is fixed:** Upgrading
>   from v1 pairwise `max-sibling` gating to v2 full-pool Plackett-Luce softmax
>   margin gating (`P_softmax(best) - P_softmax(expert) >= min_margin`)
>   eliminated the live `K=16` override inflation (`34.0–39.2%` overrides and
>   `145/160` games altered in v1 down to `5.2%` on duel and `21.6–22.5%` on
>   6P, `46/160` games altered in v2; proven non-inflating across `K=2, 4, 8, 16`
>   in both Rust and Python unit tests).
> - **RHAI early-war survival cliff is now live in library code:** Moving
>   `rival_war_pace`, `rival_army`, and `rival_moods` into `civvis::rival_war_pace`
>   exposes `decision_corpus` to the real turn 60–100 Deity RHAI elimination
>   cliff (`39.6%–40.6%` survival at t100 and `3.85–4.16` cities lost by t100
>   at `war_pace=525`, vs `100.0%` survival and `0.19` cities lost in `#9074`).
> - **Empirical gate verdict:** On strictly unseen paired Deity maps (`160`
>   pairs / `320` games for `CitySiteRanker` v2 and `112` pairs / `224` games
>   for `WarDecisionRanker` v2), neither scorer delivered a statistically
>   positive full-game win-rate gain over the shipped deployment genome. Stock
>   `AdvancedAi` therefore keeps both `city_site_ranker = None` and
>   `war_decision_ranker = None` (**0.0% overhead**, bit-identical production
>   play, and zero opt-in genes added to `genes.rs`).

## 1. Architecture

The pipeline has four cleanly decoupled layers:

1. **Shared library rival war-pace harness (`src/rival_war_pace.rs`,
   `src/rival_war_pace/rival_army.rs`, `src/rival_war_pace/rival_moods.rs`)**:
   - Extracted verbatim from `src/bin/gene_screen/` into `civvis::rival_war_pace`
     (with `#[derive(Clone)]` on `PacedSeat`) and shared by BOTH
     `src/bin/gene_screen.rs` (bit-for-bit identical) and
     `src/bin/decision_corpus.rs`.
   - Applies the exact calibrated `--rival-war-pace` settings from
     `tools/deity_gene_screen.py` (`525` + `live_army` + `RHAI_RATES` for
     `rhai-5-live`, `100` + `FIRAXIS_RATES` for `deity-no-diplo-religion`,
     `1500` + `FIRAXIS_RATES` for `deity-duel-domination`).

2. **Rust fog-honest feature extractors, bounded lookahead, and listwise
   rankers (`src/ai/decision_ranker.rs`, `src/ai/advanced/war_decision_ranker_hook.rs`)**:
   - **`CitySiteRanker`**: 26 named, bounded fog-honest city-site features
     (`FEATURE_NAMES`) plus stack-only 40-turn `bounded_city_horizon_payoff`.
     Supports both legacy v1 (`civvis-city-site-ranker-v1`, pairwise
     `min_probability` gating) and listwise v2 (`civvis-city-site-ranker-v2`,
     full-pool softmax margin gating `P_softmax(best) - P_softmax(expert) >= min_margin`,
     stack-allocated for `K <= 64`, using `libm::exp` for native/`wasm32`
     bit-parity).
   - **`WarDecisionRanker`**: 24 named, bounded fog-honest war-readiness and
     target-choice features (`WAR_FEATURE_NAMES`) comparing `StayAtPeace`
     against each legal `Declare(target)` action: public HUD power/score/tech
     and victory progress, strictly visible local front power
     (`unit_visible_to`), explored rival city proximity/border contact,
     visible-or-remembered wall tier and city defense gap (`remembered_cities`
     under fog, never live hidden walls/pop), siege/breaker readiness, active
     major wars (ours and target's), economy strength, Casus Belli availability,
     hostile diplomatic state, and domain interaction terms
     (`ix_power_x_proximity`, `ix_power_x_unwalled`). Schema
     `civvis-war-decision-ranker-v2`.
   - Malformed, non-finite, or feature-mismatched artifacts fail closed, and
     weak margins abstain to the scripted `AdvancedAi` choice.

3. **Counterfactual Deity corpus collector and paired evaluator
   (`src/bin/decision_corpus.rs`, behind `--features developer-tools`)**:
   - `collect --domain city-site`: clones at unsampled seat-0 Settler decisions
     on `Game::player_decision_view(0)`, pins up to 4 diverse legal plots, and
     rolls forward 40–50 Online turns under full `HostTacticsSeat<PacedSeat>`
     rivals.
   - `collect --domain war-go-no-go`: clones at eligible seat-0 war-readiness
     and declaration checkpoints (`turn >= 25`, `>= 2` cities, legal explored
     major rival targets), intervenes for one turn (`StayAtPeace` vs
     `Declare(rival)`), and rolls forward 40 Online turns to measure matched
     causal war payoff (win, survival, net city captures/losses, score ratio,
     production/science yields, city count).
   - `eval`: loads optional `--city-ranker` (alias `--ranker`) and/or
     `--war-ranker` artifacts (or `--baseline-only`) and runs exact paired
     unseen Deity maps, reporting wins, survival at t80/t100, cities lost by
     t100, t100 production, score ratio (`delta`, `z`), cities founded/taken,
     rival/own war counts, and ranker override rates.

4. **Pure-stdlib reproducible trainer (`tools/train_decision_ranker.py`,
   unit tests in `tools/test_train_decision_ranker.py`)**:
   - Zero external ML dependencies (Python standard library only).
   - Supports `--domain {city-site,war-go-no-go}` and
     `--objective {listwise,pairwise}`.
   - Default `--objective listwise` fits convex L2-regularized tie-aware
     **Plackett-Luce** listwise regression via Armijo backtracking gradient
     descent, selects L2 penalty and full-pool softmax temperature `T` strictly
     via inner seed-grouped 4-fold CV on training seeds minimizing out-of-fold
     listwise top-1 NLL, and enforces strict disjoint seed splits.
   - **Fail-closed quality gate**: refuses to write weights unless held-out
     disjoint validation beats baseline pairwise BCE, Brier, ROC-AUC (`>= 0.53`),
     uniform listwise top-1 NLL (`< uniform - 1e-3`), override coverage
     (`>= 5%`), and positive gated payoff lift (`> 0.0`).

## 2. Reproducibility Commands

```bash
# Build developer-tools binary
cargo build --profile ci --locked --features developer-tools --bin decision_corpus

# 1. Verify RHAI-lib survival cliff in decision_corpus
nice -n 10 ./target/ci/decision_corpus eval --profile rhai-5-live \
    --baseline-only --games 32 --start-seed 97200000 --jobs 4

# 2. Collect disjoint city-site corpora (128 train / 56 val Deity seeds)
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile deity-duel-domination \
    --games 48 --start-seed 95110000 --horizon 50 --max-decisions-per-game 4 --jobs 4 --out /tmp/city_duel_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile deity-duel-domination \
    --games 20 --start-seed 95310000 --horizon 50 --max-decisions-per-game 4 --jobs 4 --out /tmp/city_duel_val.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile rhai-5-live \
    --games 48 --start-seed 95210000 --horizon 40 --max-decisions-per-game 3 --jobs 4 --out /tmp/city_rhai_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile rhai-5-live \
    --games 20 --start-seed 95410000 --horizon 40 --max-decisions-per-game 3 --jobs 4 --out /tmp/city_rhai_val.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile deity-no-diplo-religion \
    --games 32 --start-seed 95510000 --horizon 45 --max-decisions-per-game 3 --jobs 4 --out /tmp/city_nodip_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain city-site --profile deity-no-diplo-religion \
    --games 16 --start-seed 95610000 --horizon 45 --max-decisions-per-game 3 --jobs 4 --out /tmp/city_nodip_val.jsonl

# 3. Train v2 listwise CitySiteRanker models (strict fail-closed gate)
python3 tools/train_decision_ranker.py --domain city-site --objective listwise \
    --train-data /tmp/city_rhai_train.jsonl /tmp/city_nodip_train.jsonl \
    --val-data /tmp/city_rhai_val.jsonl /tmp/city_nodip_val.jsonl \
    --min-payoff-gap 0.03 --min-margin 0.035 --out /tmp/city_ranker_v2_6p.json
python3 tools/train_decision_ranker.py --domain city-site --objective listwise \
    --train-data /tmp/city_duel_train.jsonl --val-data /tmp/city_duel_val.jsonl \
    --min-payoff-gap 0.03 --min-margin 0.045 --out /tmp/city_ranker_v2_duel.json

# 4. Collect disjoint war-go-no-go 40-turn counterfactual corpora (104 train / 44 val seeds)
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile deity-duel-domination \
    --games 44 --start-seed 95720000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_duel_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile deity-duel-domination \
    --games 20 --start-seed 95820000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_duel_val.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile rhai-5-live \
    --games 36 --start-seed 95710000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_rhai_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile rhai-5-live \
    --games 12 --start-seed 95810000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_rhai_val.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile deity-no-diplo-religion \
    --games 24 --start-seed 95730000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_nodip_train.jsonl
nice -n 10 ./target/ci/decision_corpus collect --domain war-go-no-go --profile deity-no-diplo-religion \
    --games 12 --start-seed 95830000 --horizon 40 --max-decisions-per-game 4 --jobs 4 --out /tmp/war_nodip_val.jsonl

# 5. Train WarDecisionRanker v2 (diagnostic artifact; coverage=0% on all-peace val)
python3 tools/train_decision_ranker.py --domain war-go-no-go --objective listwise \
    --train-data /tmp/war_duel_train.jsonl /tmp/war_rhai_train.jsonl /tmp/war_nodip_train.jsonl \
    --val-data /tmp/war_duel_val.jsonl /tmp/war_rhai_val.jsonl /tmp/war_nodip_val.jsonl \
    --min-payoff-gap 0.03 --min-margin 0.06 --out /tmp/war_ranker_v2.json --allow-nonimproving

# 6. Evaluate on strictly unseen paired Deity seeds
nice -n 10 ./target/ci/decision_corpus eval --profile deity-duel-domination \
    --city-ranker /tmp/city_ranker_v2_duel.json --games 64 --start-seed 96110000 --jobs 4
nice -n 10 ./target/ci/decision_corpus eval --profile rhai-5-live \
    --city-ranker /tmp/city_ranker_v2_6p.json --games 48 --start-seed 96210000 --jobs 4
nice -n 10 ./target/ci/decision_corpus eval --profile deity-no-diplo-religion \
    --city-ranker /tmp/city_ranker_v2_6p.json --games 48 --start-seed 96310000 --jobs 4
nice -n 10 ./target/ci/decision_corpus eval --profile deity-duel-domination \
    --war-ranker /tmp/war_ranker_v2.json --games 48 --start-seed 96410000 --jobs 4
nice -n 10 ./target/ci/decision_corpus eval --profile rhai-5-live \
    --war-ranker /tmp/war_ranker_v2.json --games 32 --start-seed 96420000 --jobs 4
nice -n 10 ./target/ci/decision_corpus eval --profile deity-no-diplo-religion \
    --war-ranker /tmp/war_ranker_v2.json --games 32 --start-seed 96430000 --jobs 4
```

## 3. Empirical Results — Round 4 (2026-12-24, `mbp-m5-max-128`)

### A. RHAI-Lib Survival Cliff Verification (`civvis::rival_war_pace`)

Moving `rival_war_pace`, `rival_army`, and `rival_moods` into `civvis` library
code immediately exposed the real Deity RHAI early-war elimination cliff inside
`decision_corpus`:

| Harness (`rhai-5-live`, 120t) | Maps (Seeds) | Rival Wars / Game | Alive t80 | Alive t100 | Cities Lost t100 | t100 Prod |
|---|---:|---:|---:|---:|---:|---:|
| `#9074` (no `rival_war_pace` / `rival_army`) | 48 (`96200000..47`) | — | `100.0%` | `100.0%` | `0.19` | `102.0` |
| **Library `civvis::rival_war_pace` (`war_pace=525`)** | 32 (`97200000..31`) | `2.38` | **`78.1%`** | **`40.6%`** | **`4.16`** | `21.4` |
| **Library `civvis::rival_war_pace` (`war_pace=525`)** | 48 (`96210000..47`) | `2.29` | **`68.8%`** | **`39.6%`** | **`3.85`** | `31.2` |

Counterfactual `city-site` 40-turn rollouts on `rhai-5-live` now include real
seat-0 eliminations and city captures (`93.2%` rollout survival / `84.2%`
founded-city survival on train; `93.5%` / `87.5%` on disjoint val, vs `100.0%`
survival before).

### B. `CitySiteRanker` v2 (Listwise Plackett-Luce) — Disjoint Train / Validation (184 Seeds, 618 Decisions, 2,472 Rollouts)

- **Train split (128 seeds, 432 decisions)**: 48 duel (`95110000..47`, 192 dec),
  48 `rhai-5-live` (`95210000..47`, 144 dec), 32 `deity-no-diplo-religion`
  (`95510000..31`, 96 dec).
- **Disjoint Val split (56 seeds, 186 decisions)**: 20 duel (`95310000..19`, 80
  dec), 20 `rhai-5-live` (`95410000..19`, 58 dec), 16 `deity-no-diplo-religion`
  (`95610000..15`, 48 dec).

| Regime Fit (Listwise v2) | Train / Val Seeds (Dec) | L2 / T | Val BCE (Heur / Const) | Val Brier | Val AUC (Heur) | Val Top-1 NLL (Unif) | `min_margin` | Val Cov (`K=4`) | Gated Lift (`W/T/L`) | Gate |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| **`6p` (`rhai` + `nodip`)** | 80 / 36 (240 / 106) | `0.5 / 1.239` | `0.6908` (`0.6889 / 0.6931`) | `0.2488` | `0.5405` (`0.5650`) | **`1.3769`** (`1.3863`) | `0.035` | `15.1%` (`16/106`) | **`+0.0088`** (`7/1/8`) | **PASS** |
| **`duel` (`deity-duel-domination`)** | 48 / 20 (192 / 80) | `1.5 / 1.218` | **`0.6901`** (`0.7062 / 0.6931`) | **`0.2485`** | **`0.5486`** (`0.5082`) | **`1.3840`** (`1.3863`) | `0.045` | `12.5%` (`10/80`) | **`+0.0011`** (`6/0/4`) | **PASS** |
| `rhai-5-live` alone | 48 / 20 (144 / 58) | `10.0 / 10.00` | `0.6931` (`0.6922 / 0.6931`) | `0.2500` | **`0.5529`** (`0.5442`) | `1.3862` (`1.3863`) | `0.020` | `0.0%` (`0/58`) | `+0.0000` (ranked `+0.0180`) | FAIL (high elim. variance) |
| Pooled `all3` (2P + 6P) | 128 / 56 (432 / 186) | `4.0 / 0.870` | `0.6931` (`0.6934 / 0.6931`) | `0.2500` | `0.5119` (`0.5402`) | `1.3841` (`1.3863`) | `0.025` | `5.4%` (`10/186`) | `-0.0009` (`4/1/5`) | FAIL (regime conflict) |

Note on regime pooling: once `rhai-5-live` exposes the real elimination cliff,
2P duel and 6P RHAI have opposing correlations on greedier Campus/hill features,
so pooling all 3 regimes into one linear model causes inner CV to over-shrink
(`l2=4.0`) and rightly fails the gate, while regime-matched models (`duel` and
`6p`) pass every validation check cleanly.

### C. `CitySiteRanker` v2 — Pool-Size Calibration (`K=4` vs `K<=16`) & Completely Unseen Paired Deity Gameplay (160 Maps = 320 Games)

| Unseen Profile (`war_pace`) | Pairs (Seeds) | Val Cov (`K=4`) -> Live Override (`K<=16`) | Wins (Treat vs Ctrl) | Alive t80 / t100 | Cities Lost t100 | t100 Prod | Score Ratio (`Δ`, `z`) | Changed Games |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `deity-duel-domination` (`1500`) | 64 (`96110000..63`, 250t) | `12.5%` -> **`5.2%`** (`1264/24367`) | `0/64` vs `0/64` (`+0.0 pp`) | `100.0/95.3` vs `100.0/96.9` | **`0.72` vs `0.73`** (`-0.02`) | `94.8` vs `99.0` (`-4.2`) | `0.203x` vs `0.209x` (`-0.0066`, `z=-1.41`) | `16/64` (`25.0%`) |
| `rhai-5-live` (`525`) | 48 (`96210000..47`, 120t) | `15.1%` -> **`21.6%`** (`1388/6414`) | `0/48` vs `0/48` (`+0.0 pp`) | `68.8/39.6` vs `68.8/39.6` | **`3.79` vs `3.85`** (`-0.06`) | **`32.8` vs `31.2`** (`+1.7`) | **`0.091x` vs `0.091x`** (`+0.0003`, `z=+0.33`) | `8/48` (`16.7%`) |
| `deity-no-diplo-religion` (`100`) | 48 (`96310000..47`, 250t) | `15.1%` -> **`22.5%`** (`1694/7526`) | `3/48` vs `3/48` (`+0.0 pp`, `p=1.0`) | `100.0/100.0` vs `100.0/100.0` | `0.10` vs `0.08` (`+0.02`) | `151.5` vs `155.9` (`-4.4`) | `0.558x` vs `0.560x` (`-0.0018`, `z=-0.21`) | `22/48` (`45.8%`) |

**Pool-size calibration comparison vs `#9074` (v1 pairwise max-sibling):**
- **v1 (`#9074`)**: `19.0%` at `K=4` validation inflated to **`34.0%–39.2%`** at
  `K<=16` live (`37.0%` aggregate, `145/160 = 90.6%` games altered).
- **v2 (listwise softmax margin)**: `12.5%–15.1%` at `K=4` validation calibrated
  to **`5.2%`** (duel) and **`21.6%–22.5%`** (6P) at `K<=16` live (`11.3%`
  aggregate, `46/160 = 28.8%` games altered).

### D. `WarDecisionRanker` (`war-go-no-go`) — Disjoint Train / Validation (148 Seeds, 286 Decisions, 626 Rollouts)

- **Train split (104 games / 72 active seeds, 196 decisions, 425 rollouts)**:
  44 duel (`95720000..43`, 58 dec), 36 `rhai-5-live` (`95710000..35`, 47 dec),
  24 `deity-no-diplo-religion` (`95730000..23`, 91 dec).
- **Disjoint Val split (44 games / 33 active seeds, 90 decisions, 201 rollouts)**:
  20 duel (`95820000..19`, 23 dec), 12 `rhai-5-live` (`95810000..11`, 19 dec),
  12 `deity-no-diplo-religion` (`95830000..11`, 48 dec).

| Metric (33 Disjoint Val Seeds, 90 War Decisions) | Constant / Uniform Baseline | Scripted Heuristic Baseline | Trained `WarDecisionRanker` (`l2=1.5, T=0.880`) |
|---|---:|---:|---:|
| Overall Pairwise BCE | `0.6931` | `0.5199` | **`0.5068`** |
| Overall Pairwise Brier | `0.2500` | `0.1695` | **`0.1644`** |
| Overall Pairwise ROC-AUC | `0.5000` | `0.8016` | **`0.8535`** |
| Overall Pairwise Accuracy | `50.0%` | `76.0%` | **`77.0%`** |
| War-vs-Peace Subset (`168` pairs): BCE / Brier / AUC / Acc | `0.6931 / 0.2500 / 0.5000 / 50.0%` | — | **`0.4719 / 0.1484 / 0.8815 / 81.0%`** |
| Target-vs-Target Subset (`32` pairs): BCE / Brier / AUC / Acc | `0.6931 / 0.2500 / 0.5000 / 50.0%` | — | **`0.6900 / 0.2486 / 0.5430 / 56.2%`** |
| Listwise Top-1 NLL | `0.7815` | — | **`0.5719`** |
| Listwise Top-1 Brier | `0.5282` | — | **`0.3361`** |
| Listwise Top-1 Accuracy | — | — | **`77.0%`** |
| Val Override Coverage (`min_margin=0.06`) | — | `0.0%` | `0.0%` (`0/90`; fail-closed gate held) |

**Key empirical insight on Deity war go/no-go:** Across 286 matched 40-turn
Deity counterfactual checkpoints, staying at peace beat an unscripted offensive
war in **77.3%** of resolved contrasts (`167` peace wins vs `49` war wins).
The learned ranker recovered strong causal signal (`AUC = 0.8815` on
war-vs-peace, `AUC = 0.5430` on target choice; positive weights on `tech_lead`
`+0.070`, `score_ratio_ln` `+0.061`, `ln_power_ratio` / `ix_power_x_unwalled`,
`staged_force_share`, and `own_siege_readiness`; negative weight on blind
`is_war_action` `-0.053`), and confirmed that the shipped scripted genome
already abstains from unprovoked Deity wars (`scripted_war = 0` across all 286
checkpoints). Because `coverage = 0.0%` on the all-peace validation set, the
fail-closed trainer rightly refused promotion without `--allow-nonimproving`.

### E. `WarDecisionRanker` v2 — Completely Unseen Paired Deity Gameplay (112 Maps = 224 Games)

| Unseen Profile (`war_pace`) | Pairs (Seeds) | Wins (Treat vs Ctrl) | Alive t80 / t100 | Cities Lost t100 | Score Ratio (`Δ`, `z`) | Own Wars Opened (T vs C) | War Ranker Activity (`changed`) |
|---|---|---:|---:|---:|---:|---:|---:|
| `deity-duel-domination` (`1500`) | 48 (`96410000..47`, 250t) | `0/48` vs `0/48` | `97.9/95.8` vs `97.9/95.8` | `0.79` vs `0.79` | `0.210x` vs `0.210x` (`+0.0000`, `z=0.00`) | `0.00` vs `0.00` | `0/951` (`0.0%`, `0/48`) |
| `rhai-5-live` (`525`) | 32 (`96420000..31`, 120t) | `0/32` vs `0/32` | `56.2/25.0` vs `56.2/25.0` | `3.69` vs `3.69` | `0.072x` vs `0.072x` (`+0.0000`, `z=0.00`) | `0.00` vs `0.00` | `0/1651` (`0.0%`, `0/32`) |
| `deity-no-diplo-religion` (`100`) | 32 (`96430000..31`, 250t) | `1/32` vs `1/32` | `100.0/100.0` vs `100.0/100.0` | `0.25` vs `0.25` | `0.541x` vs `0.543x` (`-0.0019`, `z=-1.06`) | `0.03` vs `0.09` | `29/4331` (`0.7%`, `2/32`) |

Across 112 completely unseen paired Deity maps (`6,933` evaluated war
decisions), `WarDecisionRanker` v2 opened zero spurious unprovoked wars and
vetoed 2 of 3 rare late-game scripted declarations on `deity-no-diplo-religion`
(`cities_taken 0.38 vs 0.44`, `score_ratio -0.0019`, `z=-1.06`). Default
production `AdvancedAi` therefore keeps `war_decision_ranker = None` (`0.0%`
overhead).

## 4. Historical Baseline (`#9074`, v1 Pairwise, Pre-RHAI-Lib)

For reference, `#9074`'s v1 pairwise ranker (`min_probability = 0.56`, trained
before `rival_war_pace` moved into `civvis` lib) scored `BCE 0.6882`, `Brier
0.2475`, `AUC 0.5587`, `coverage 19.0%` (`K=4`), and `gated_lift +0.0013` on
64 disjoint validation seeds, but inflated to `34.0%–39.2%` overrides at
`K<=16` live across 160 unseen paired Deity maps (`+8.5` t100 prod on duel,
`-2.6` on `rhai-5-live` with `100%` survival, `2/48` vs `3/48` wins on
`deity-no-diplo-religion`).

## 5. Follow-Up Directions

1. **War-declaration-triggered sampling (active-war corpus):** Because stock
   `DEPLOYMENT_GENOME` opens only `0.00–0.09` offensive wars per Deity game,
   general-turn sampling yields almost all-peace checkpoints. Collecting
   specifically on **mid/late-game Domination / Prince-to-Immortal-to-Deity
   staged-army turns** where scripted AI actually considers declaring war (or
   choosing between two reachable capitals) will break `is_war_action` /
   `is_scripted_choice` collinearity and give direct leverage on offensive war
   timing and target selection.
2. **Paired-seed variance reduction for RHAI `city-site` training:** On the
   real `rhai-5-live` elimination cliff (`~40%` t100 survival), single-seed
   40-turn counterfactuals have high elimination variance from rival war rolls.
   Evaluating each site across multiple fixed rival-war-pace hash offsets (or
   conditioning on surviving early defense) would sharpen the defensive-siting
   signal (`on_hills`, `shield_ring1_share`, `foreign_border_pressure`).
3. **Production-queue prioritization domain:** Applying the same listwise
   Plackett-Luce counterfactual pipeline to **early-game production queue choice**
   (Settler vs Military vs Walls vs Campus/Monument on turns 1–60 of `rhai-5-live`)
   directly targets the turn 60–100 RHAI survival cliff where individual build
   orders have larger causal leverage than marginal tile siting.
