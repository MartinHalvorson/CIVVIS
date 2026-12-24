# Fog-Honest City-Site Decision Ranker Pipeline

This document records the end-to-end, zero-external-ML-dependency pipeline for
targeted learned + bounded-lookahead decision evaluation in CIVVIS, targeting
**city-site selection (settler siting)** on deterministic, fog-honest Deity
trajectories.

> **Status (2026-12-24): Infrastructure shipped; NOT promoted to default play.**
> On strictly disjoint held-out Deity validation seeds (64 unseen seeds, 216
> matched counterfactual decisions), the calibrated pairwise ranker cleared the
> fail-closed validation gate and beat both the constant and scripted heuristic
> baselines on BCE, Brier, and ROC-AUC. However, across **160 completely unseen
> paired Deity maps** (320 full games across `deity-duel-domination`,
> `rhai-5-live`, and `deity-no-diplo-religion`), full-game outcomes were
> statistically neutral (`+8.5` t100 Production and `-0.12` cities lost on duel,
> `-2.6` t100 Production on `rhai-5-live`, `2/48` vs `3/48` wins on
> `deity-no-diplo-religion`). Stock `AdvancedAi` therefore keeps
> `city_site_ranker = None` (**0.0% overhead**, bit-identical production play,
> and zero opt-in genes added to `genes.rs`).

## 1. Architecture

The pipeline has three cleanly decoupled layers:

1. **Rust fog-honest feature extractor, 40-turn analytical lookahead, and
   schema-validated ranker (`src/ai/decision_ranker.rs`)**:
   - Extracts **26 named, bounded fog-honest features** (`FEATURE_NAMES`) using
     strictly player-visible state: explored tiles (`explored` and
     `terrain != "unknown"`), currently visible units (`unit_visible_to`),
     visible resources (`resource_visible_to`), explored rival cities (reading
     `remembered_cities` population under fog, never live hidden population),
     and own empire geometry.
   - Computes `bounded_city_horizon_payoff`: a deterministic, stack-only,
     allocation-free **40-turn city growth and yield forecast** simulating pop
     growth (`pop 1..=10`), Civ VI fresh-water/coastal/dry housing caps,
     ring-1 vs ring-2 border expansion, walk-turn compounding delay, and
     Campus / Industrial Zone district adjacency payoff.
   - Includes 3 domain interaction terms (`ix_capital_walk`,
     `ix_border_exposed`, `ix_early_growth`) alongside the scripted heuristic
     score (`heuristic_score`).
   - Evaluates candidate sites via `CitySiteRanker` (schema
     `civvis-city-site-ranker-v1`), using `libm::exp` for exact cross-platform
     determinism (native and `wasm32-unknown-unknown`). Malformed, non-finite,
     or feature-mismatched artifacts fail closed, and weak pairwise margins
     abstain to the scripted `AdvancedAi` choice.

2. **Counterfactual Deity corpus collector and paired evaluator
   (`src/bin/decision_corpus.rs`, behind `--features developer-tools`)**:
   - `collect`: plays deterministic Deity trajectories (`deity-duel-domination`,
     `rhai-5-live`, `deity-no-diplo-religion`) under the observed-player fog
     contract (`enable_live_bridge`, `player_decision_view`). At each unsampled
     seat-0 Settler decision, extracts the 26 fog-honest features for up to 4
     diverse legal candidate plots (`expert`, `horizon_best`, `defensive_best`,
     `tempo_nearest`), clones the full world and AI fleet, pins that Settler to
     each candidate in turn, and rolls forward `H` turns (40–50 Online turns)
     to measure each site's matched causal payoff (survival, founding success,
     city survival, score ratio, production/science yields, and win/loss).
   - `eval`: loads a schema-validated `CitySiteRanker` JSON artifact and plays
     exact paired Deity maps (Control = stock deployment genome; Treatment =
     identical deployment genome + attached ranker) on unseen seeds, reporting
     wins, survival at t80/t100, cities lost by t100, turn-100 production,
     score ratio, cities founded/taken, and ranker override activity.

3. **Pure-stdlib reproducible trainer (`tools/train_decision_ranker.py`,
   unit tests in `tools/test_train_decision_ranker.py`)**:
   - Zero external ML dependencies (Python standard library only).
   - Enforces **strictly disjoint seed splits** between training and
     validation (fails closed if any seed overlaps).
   - Fits feature standardization `(mean, std)` strictly on training seeds,
     selects L2 regularization and Platt/temperature calibration `T` strictly
     via inner seed-grouped 4-fold cross-validation on training seeds, and
     trains deterministic L2-regularized pairwise logistic regression via
     backtracking Armijo gradient descent.
   - **Fail-closed quality gate**: refuses to write weights unless held-out
     disjoint validation beats the constant baseline on BCE (`< ln 2 - 1e-3`),
     Brier (`< 0.25 - 5e-4`), ROC-AUC (`>= 0.53`), override coverage
     (`>= 5%`), and positive gated payoff lift (`> 0.0`).

## 2. Reproducibility Commands

```bash
# Build the developer-tools binary
cargo build --release --locked --features developer-tools --bin decision_corpus

# 1. Collect strictly disjoint train and validation counterfactual Deity corpora
nice -n 10 ./target/release/decision_corpus collect --profile deity-duel-domination \
    --games 64 --start-seed 95100000 --horizon 50 --jobs 4 --out /tmp/duel_train.jsonl
nice -n 10 ./target/release/decision_corpus collect --profile deity-duel-domination \
    --games 24 --start-seed 95300000 --horizon 50 --jobs 4 --out /tmp/duel_val.jsonl
nice -n 10 ./target/release/decision_corpus collect --profile rhai-5-live \
    --games 64 --start-seed 95200000 --horizon 40 --max-decisions-per-game 3 --jobs 4 --out /tmp/rhai_train.jsonl
nice -n 10 ./target/release/decision_corpus collect --profile rhai-5-live \
    --games 24 --start-seed 95400000 --horizon 40 --max-decisions-per-game 3 --jobs 4 --out /tmp/rhai_val.jsonl
nice -n 10 ./target/release/decision_corpus collect --profile deity-no-diplo-religion \
    --games 32 --start-seed 95500000 --horizon 45 --max-decisions-per-game 3 --jobs 4 --out /tmp/nodip_train.jsonl
nice -n 10 ./target/release/decision_corpus collect --profile deity-no-diplo-religion \
    --games 16 --start-seed 95600000 --horizon 45 --max-decisions-per-game 3 --jobs 4 --out /tmp/nodip_val.jsonl

# 2. Train with strict fail-closed disjoint seed validation
python3 tools/train_decision_ranker.py \
    --train-data /tmp/duel_train.jsonl /tmp/rhai_train.jsonl /tmp/nodip_train.jsonl \
    --val-data /tmp/duel_val.jsonl /tmp/rhai_val.jsonl /tmp/nodip_val.jsonl \
    --min-payoff-gap 0.03 --min-probability 0.56 --out /tmp/city_site_ranker.json

# 3. Evaluate on completely unseen paired Deity seeds
nice -n 10 ./target/release/decision_corpus eval --profile deity-duel-domination \
    --ranker /tmp/city_site_ranker.json --games 64 --start-seed 96100000 --jobs 4
nice -n 10 ./target/release/decision_corpus eval --profile rhai-5-live \
    --ranker /tmp/city_site_ranker.json --games 48 --start-seed 96200000 --jobs 4
nice -n 10 ./target/release/decision_corpus eval --profile deity-no-diplo-religion \
    --ranker /tmp/city_site_ranker.json --games 48 --start-seed 96300000 --jobs 4
```

## 3. Empirical Results (2026-12-24, `mbp-m5-max-128`)

### A. Disjoint Train / Validation Corpus (224 Deity Seeds, 760 Decisions, 3,040 Rollouts)

- **Training split**: 160 seeds (`95100000..95100063` duel, `95200000..95200063`
  `rhai-5-live`, `95500000..95500031` `deity-no-diplo-religion`), 544 decisions,
  2,176 counterfactual rollouts.
- **Validation split**: 64 strictly disjoint seeds (`95300000..95300023` duel,
  `95400000..95400023` `rhai-5-live`, `95600000..95600015`
  `deity-no-diplo-religion`), 216 decisions, 864 rollouts, 1,532 resolved
  ordered pairs (`|payoff_i - payoff_j| >= 0.03`).

| Metric (64 Disjoint Val Seeds) | Constant Baseline | Scripted Heuristic Baseline | Trained Ranker (`l2=0.2, T=1.109`) |
|---|---:|---:|---:|
| Pairwise BCE | `0.6931` | `0.6891` | **`0.6882`** |
| Pairwise Brier | `0.2500` | `0.2480` | **`0.2475`** |
| Pairwise ROC-AUC | `0.5000` | `0.5476` | **`0.5587`** |
| Pairwise Accuracy | `50.0%` | `53.0%` | `52.5%` |
| Override Coverage (`min_prob=0.56`) | — | `0.0%` | `19.0%` (`41/216`) |
| Gated Payoff Lift vs Expert | — | `0.0000` | **`+0.0013`** (`20+ / 2= / 19-`) |
| Fail-Closed Gate | — | — | **PASS (6/6)** |

Top standardized learned weights (joint Deity fit):
- `visible_hostile_threat`: `-0.1031` (avoids settling into visible hostile armies)
- `ring1_top3_prod`: `+0.1011` (prioritizes immediate ring-1 production)
- `ix_early_growth`: `+0.0789` (early fresh-water × ring-1 production snowball)
- `heuristic_score`: `+0.0713` (retains signal from shipped site valuation)
- `walk_turns`: `-0.0601` (penalizes slow marches on Online speed)

Per-profile disjoint validation breakdown (`min_payoff_gap = 0.03`, `min_probability = 0.56`):
- **6P Deity (`rhai-5-live` + `deity-no-diplo-religion`, 96 train / 40 val seeds)**:
  `BCE = 0.6805` (const `0.6931`, heur `0.6804`), `Brier = 0.2439`,
  `AUC = 0.5834`, `acc = 55.0%` (heur `54.5%`), `ranked_lift = +0.0025`,
  `gated_lift = +0.0011`, **gate PASS**.
- **`rhai-5-live` only (64 train / 24 val seeds)**: `BCE = 0.6826` (heur `0.6833`),
  `Brier = 0.2449`, `AUC = 0.5745`, `acc = 54.9%` (heur `53.7%`),
  `ranked_lift = +0.0024`, `gated_lift = -0.0013` (gate FAIL on gated lift).

### B. Completely Unseen Paired Deity Gameplay Gate (160 Paired Maps = 320 Full Games)

All evaluation seeds (`96100000+`, `96200000+`, `96300000+`) were strictly
unseen during corpus collection, CV, and calibration. Control = stock
`DEPLOYMENT_GENOME` (`enable_live_bridge`); Treatment = identical genome with
the trained `ranker_all3_strict.json` attached.

| Unseen Profile | Pairs (Seeds) | Wins (Treat vs Ctrl) | Alive t80 / t100 | Cities Lost t100 | t100 Prod | Score Ratio (Δ, z) | Overrides (`changed`) |
|---|---|---:|---:|---:|---:|---:|---:|
| `deity-duel-domination` | 64 (`96100000..63`, 250t) | `0/64` vs `0/64` (`+0.0 pp`) | `98.4/98.4` vs `98.4/98.4` | **`0.06` vs `0.19`** (`-0.12`) | **`139.6` vs `131.1`** (`+8.5`) | `0.413x` vs `0.402x` (`+0.0101`, `z=+0.44`) | `6173/15760` (`39.2%`, `60/64`) |
| `rhai-5-live` | 48 (`96200000..47`, 120t) | `0/48` vs `0/48` (`+0.0 pp`) | `100.0/100.0` vs `100.0/100.0` | `0.27` vs `0.19` (`+0.08`) | `99.4` vs `102.0` (`-2.6`) | `0.246x` vs `0.250x` (`-0.0038`, `z=-0.55`) | `1706/4947` (`34.5%`, `39/48`) |
| `deity-no-diplo-religion` | 48 (`96300000..47`, 250t) | `2/48` vs `3/48` (`-2.1 pp`, `p=1.0`) | `100.0/100.0` vs `100.0/100.0` | `0.00` vs `0.00` | **`139.4` vs `136.1`** (`+3.3`) | `0.600x` vs `0.601x` (`-0.0013`, `z=-0.08`) | `2349/6906` (`34.0%`, `46/48`) |

> **Harness note on `rhai-5-live` survival:** `decision_corpus` uses pure
> library `civvis` mechanics (`HostTactics`, `RHAI_RATES`, `rhai5` modifiers,
> `+3` RHAI combat edge, frozen `rhai_live_chairs.txt` genome) without
> `gene_screen`'s private synthetic `--rival-war-pace 1200` / `rival_army`
> escalation wrappers. As a result, seat-0 survival at turn 100 in
> `decision_corpus` is `100%` rather than `gene_screen`'s ~`53%` survival cliff.

## 4. Diagnostic Findings & Follow-Up Directions

1. **Multi-candidate override inflation (K=16 vs M=4):** On the 4-candidate
   validation corpus, `min_probability = 0.56` yielded `19.0%` overrides; in
   live gameplay over `RANKER_POOL_CAP = 16` candidates, taking the maximum
   across 15 siblings pushed overrides to `34–39%` (`145/160` games altered).
   Bonferroni / pool-size-adjusted abstention or softmax-over-pool probability
   calibration (rather than binary max-sibling probability) is the cleanest
   next refinement before re-screening.
2. **Exposing `rival_war_pace` / `rival_army` to the library:** Moving
   `gene_screen`'s RHAI early-war escalation into `civvis` lib would expose
   counterfactual rollouts to the real turn 60–100 Deity elimination cliff so
   defensive siting (`on_hills`, `shield_ring1_share`, `foreign_border_pressure`)
   is priced against true elimination losses rather than peaceful survival.
3. **Additional decision domains on the same pipeline:** The same
   fog-honest counterfactual rollout → disjoint-seed calibrated trainer →
   schema-validated abstaining Rust evaluator pattern directly generalizes to
   **war go/no-go & target choice** (pricing declaration timing and front
   choice against 40-turn war outcomes) and **production queue prioritization**
   (early military vs settler vs district timing).
