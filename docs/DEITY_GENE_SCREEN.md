# Deity and `rhai-5-live` Graded Gene Screen

`tools/deity_gene_screen.py` prices candidate genes on calibrated Deity fields
using graded per-game metrics, instead of relying solely on six-seat Prince
self-play (`GENE_HEURISTIC_RANKING.md`).

This implements Objective #5 of [`docs/ROADMAP.md`](ROADMAP.md): price genes on
a screen whose opponents fight and scale like the live Deity AI
([`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md)), and read graded outcomes — survival
marks, cities lost, score ratio, turn margin to victory/elimination, captures,
turn-100 production, and combat K/D — so a gene's sign resolves in tens of
paired maps instead of the hundreds a binary win rate demands.

`tools/deity_gene_screen.py` wraps the compiled `gene_screen` binary using its
existing CLI (`--deployment-genome`, `--live-genome`, `--genes`, `--trace`,
`--rival-mod`, `--rival-host-tactics`, `--rival-war-pace`). It never modifies
the gene ledger (`docs/gene_ledger.json`) or `GENE_HEURISTIC_RANKING.md`, and
never launches Civilization VI.

## Named Evaluation Profiles

Run `python3 tools/deity_gene_screen.py profiles` to print the current profile
definitions and flags.

| Profile | Board & Opponents | Key `gene_screen` Flags | Primary Graded Metrics |
|---|---|---|---|
| `rhai-5-live` | Deity 6P Continents (74×46, 9 CS, Online, 120 turns) vs 5 RHAI v5.222 live-combat chairs | `--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 1200 --turns 120 --trace` | `alive_t80_pp`, `alive_t100_pp`, `cities_lost_100`, `score_ratio`, `win_pp` |
| `deity-no-diplo-religion` | Deity 6P Continents (74×46, 9 CS, Online, 250 turns), Diplomatic & Religious closed, vs 5 calibrated Firaxis chairs | `--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-rung -2 --rival-pace --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 --rival-host-tactics --rival-war-pace 100 --victories domination,science,culture,score --target-mix science,culture,domination,civvis --turns 250 --trace` | `win_pp`, `turn_margin`, `score_ratio`, `cities_taken`, `t100_production` |
| `deity-duel-domination` | Deity 2P Pangaea Duel (44×26, 3 CS, Online, 250 turns, Domination/Score) vs 1 handicapped RHAI v5 chair | `--difficulty deity --players 2 --width 44 --height 26 --city-states 3 --map pangaea --rivals firaxis-faithful --handicap rivals --rival-chairs 1 --rival-pace --rival-mod rhai-5 --rival-host-tactics --rival-war-pace 1500 --victories domination,score --target-mix domination,civvis --turns 250 --trace` | `win_pp`, `cities_taken`, `kd_ratio`, `score_ratio` |

Note on `--turns 120` in `rhai-5-live`: the 120-turn horizon matches the live
survival calibration window in [`docs/CHEAT_SCALE.md`](CHEAT_SCALE.md) (turn-80
and turn-100 survival and cities lost) at roughly half the compute cost of full
250-turn games. Pass `--turns 250` whenever measuring late-game win rates or
avoiding proportional phase-clock shifts (`docs/GENE_SCREEN.md`).

## Screening Modes

1. **`--mode paired`** (one-at-a-time counterfactuals): runs the baseline genome
   once on seeds `S..S+N-1`, then runs one toggled arm per candidate gene on the
   exact same seeds. Every contrast is oriented **ON minus OFF**. When turning
   on a non-default version in a version family (e.g. `battle-planner` while
   `battle-planner-3` is default-on), the active sibling is swapped off and
   explicitly labelled `(vs <sibling>)`.
2. **`--mode bundle`**: compares a combined `--with TAG,... --without TAG,...`
   patch against the baseline on identical seeds.
3. **`--mode paired-random`** (paired-seed orthogonal foldover): partitions `N`
   maps across `B` equal-size blocks and runs each block with genome vector
   `+v_b` and its exact complement `-v_b` on the exact same map seeds. When `B`
   is a supported Hadamard / Plackett-Burman order (`4`, `8`, `12`, `16`, `32`)
   and the number of distinct gene families is at most `B - 1`, the block matrix
   is **Resolution IV orthogonal**: every gene receives `N` exact paired maps,
   every pair of candidate genes is strictly orthogonal (`sum x_i x_j = 0`), and
   main effects are unconfounded with all two-factor interactions — screening up
   to 11 genes on 48 paired maps in 96 total games instead of 576.
4. **`--mode random`**: runs a single `gene_screen --genes ...` randomized
   multi-gene batch (auto-expanding version families when a default-on sibling
   exists) and scores each gene with stratified bootstrap CIs and Welch z-scores.

## Graded Metrics & Prince-vs-Deity Cross-Reference

Every metric is defined on 100% of finished games (no missing-value conditioning
bias):

- **`win_pp`**: `100` if our measured seat won, else `0`.
- **`alive_t80_pp` / `alive_t100_pp`**: `100` if our seat was alive at turn 80 /
  turn 100 (read from `--trace`), else `0`.
- **`cities_lost_100` / `cities_lost`**: founded cities held by rivals at turn
  100 / game end (lower is better; sign-inverted when computing `signed_z` and
  `P(beneficial)`).
- **`score_ratio`**: our final score divided by the highest rival's final score.
- **`turn_margin`**: unified signed clock margin in exact game turns relative to
  turn limit `L`: `+(L - win_turn)` when we win (earlier win is more positive),
  `-(L - death_turn)` when eliminated (later death is less negative), and
  `-(L - rival_win_turn)` on a rival victory (delaying a rival victory is less
  negative; reaching the clock is `0`).
- **`cities_taken`**: foreign cities captured during the game.
- **`t100_production`**: total city Production/turn at turn 100 (`0.0` if
  eliminated before turn 100).
- **`kd_ratio`**: `units_killed / max(1, units_lost)`.

For each metric, paired arms compute exact seed-paired differences `d_s = on_s - off_s`,
paired SE, z-score, deterministic paired bootstrap 95% CI (default 2,000
resamples), and `P(beneficial)`. Each candidate is cross-referenced against
`GENE_HEURISTIC_RANKING.md` (Prince self-play rank, default state, `Diff`,
`P(>0)`). A profile-level `composite_z` (mean `signed_z` over active primary
metrics) summarizes overall Deity direction, computes Spearman rank correlation
against Prince `Diff`, and classifies each gene as `AGREE`, `INVERSION`
(`strong` when `|composite_z| >= 1.5` or a primary metric reaches `|signed_z| >= 1.96`
opposite Prince; `leaning` for `0.75 <= |composite_z| < 1.5`), or `unresolved`.

## Usage

```sh
# List profiles and exact gene_screen flags
python3 tools/deity_gene_screen.py profiles

# Resolution-IV H12 orthogonal foldover screen (up to 11 genes, 48 paired maps = 96 games)
python3 tools/deity_gene_screen.py run \
  --profile rhai-5-live --mode paired-random \
  --genes battle-planner,culture-building-debt,settle-sooner,connect-the-luxury-2,surge-arm-yields-to-the-capture,medina-quarter-houses-the-districts,raids-cut-tourism \
  --games 48 --blocks 12 --start-seed 92600000 --jobs 4 --nice 10 \
  --work-dir /tmp/deity_rhai_screen --resume \
  --json /tmp/deity_rhai_screen/report.json \
  --markdown /tmp/deity_rhai_screen/report.md

# Single-gene paired counterfactuals against shared baseline on Deity (no Diplo/Religion)
python3 tools/deity_gene_screen.py run \
  --profile deity-no-diplo-religion --mode paired \
  --genes connect-the-luxury-2,surge-arm-yields-to-the-capture \
  --games 48 --jobs 4 --work-dir /tmp/deity_nodip --resume

# Bundle A/B test (--with / --without) on Deity 2P Pangaea Duel
python3 tools/deity_gene_screen.py run \
  --profile deity-duel-domination --mode bundle \
  --with siege-train,first-builder-reserve \
  --without napoleon-establishments-before-the-army \
  --games 48 --jobs 4

# Re-analyze saved JSONLs without re-running simulations
python3 tools/deity_gene_screen.py analyze --manifest /tmp/deity_rhai_screen/manifest.json
```

---

## Dated Snapshot — 2026-12-23 UTC (`rhai-5-live`, 48 Paired Maps)

**A dated snapshot, not a live status; do not update by hand.**

- **Date (UTC):** 2026-12-23 06:46 UTC
- **Profile:** `rhai-5-live` (Deity 6P Continents, 120 turns, `--rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 1200 --trace`)
- **Design:** `paired-random` (`orthogonal-hadamard-12`: 12 Plackett-Burman $H_{12}$ foldover blocks × 4 maps/block = **48 exact paired maps per gene**, 96 total games, seeds `92600000..92600047`)
- **Binary:** commit `fa64d8e2ae74` · 828 genes sha `4fe68592df2b` · binary sha `61315a01c7b6` · baseline genome from `docs/gene_ledger.json` (477 default-on genes)
- **Cohort mean (96 games):** win `0.0%` (0/96), alive at t80 `75.0%`, alive at t100 `58.3%`, cities lost at t100 `2.43`, score ratio `0.099x`, turn margin `-17.6t`, t100 production `36.7` (tracking `docs/CHEAT_SCALE.md`'s live RHAI v5.222 survival calibration: 79% alive t80, 64% alive t100, 2.03 cities lost)
- **Cohort:** 4 top Prince default-OFF candidates (`battle-planner`, `culture-building-debt`, `settle-sooner`, `connect-the-luxury-2`), 3 worst Prince default-ON candidates (`surge-arm-yields-to-the-capture`, `medina-quarter-houses-the-districts`, `raids-cut-tourism`), plus 4 survival/combat anchors accommodated for free in $H_{12}$ (`garrison-under-fire`, `napoleon-establishments-before-the-army`, `siege-train`, `first-builder-reserve`)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.409` across all 11 genes · **Inversions:** 3 (`culture-building-debt`, `settle-sooner`, `napoleon-establishments-before-the-army`)

All deltas below are **ON minus OFF** over 48 exact paired maps (bootstrap 95% CIs from 2,000 resamples). Note that binary win rate (`Win Δ`) was `0.0pp` for every gene at 120 turns, whereas the graded metrics resolved clear `|z| > 2` effects in 96 total games.

| Deity Rank | Gene | Prince Rank / Default / Diff (P(>0)) | Alive t80 Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Turn margin Δ | t100 Prod Δ | K/D Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | `garrison-under-fire` | #6 · **on** · +1.98% (100.0%) | **+12.5pp** [+2.1, +23.0] (z=+2.21) | +12.5pp [-2.1, +27.1] (z=+1.63) | +0.02 [-0.48, +0.58] (z=+0.08) | +0.007x [-0.008, +0.024] (z=+0.91) | **+6.3t** [+0.5, +12.5] (z=+2.04) | +7.4 (z=+1.19) | -0.32x (z=-0.83) | +1.17 | AGREE (strong) |
| 2 | `connect-the-luxury-2` (vs `connect-the-luxury`) | #40 · off · +0.53% (99.8%) | -8.3pp [-20.8, +2.1] (z=-1.43) | +8.3pp [-6.2, +22.9] (z=+1.07) | -0.48 [-1.00, +0.04] (z=-1.85) | +0.008x [-0.007, +0.024] (z=+1.02) | +0.3t [-6.1, +6.4] (z=+0.10) | **+14.5** [+3.0, +26.0] (z=+2.46) | +0.67x (z=+1.76) | +0.63 | unresolved |
| 3 | `first-builder-reserve` | #32 · off · +0.59% (100.0%) | -4.2pp [-14.6, +8.3] (z=-0.70) | +12.5pp [-2.1, +27.1] (z=+1.63) | **-0.52** [-1.04, -0.04] (z=-2.02) | -0.007x [-0.023, +0.008] (z=-0.88) | -0.4t [-7.0, +5.7] (z=-0.12) | -0.1 (z=-0.02) | -0.15x (z=-0.38) | +0.52 | AGREE (strong) |
| 4 | `siege-train` | #28 · off · +0.63% (99.5%) | -4.2pp [-14.6, +6.2] (z=-0.70) | +4.2pp [-10.4, +20.8] (z=+0.53) | **-0.56** [-1.06, -0.06] (z=-2.20) | -0.000x [-0.016, +0.017] (z=-0.04) | -2.1t [-8.1, +3.8] (z=-0.65) | +7.6 (z=+1.22) | -0.36x (z=-0.93) | +0.50 | AGREE (strong) |
| 5 | `raids-cut-tourism` | #818 · **on** · -0.47% (3.3%) | +4.2pp [-8.3, +16.7] (z=+0.70) | +0.0pp [-14.6, +16.7] (z=+0.00) | +0.23 [-0.25, +0.77] (z=+0.86) | +0.003x [-0.013, +0.018] (z=+0.31) | +2.5t [-3.5, +9.0] (z=+0.79) | -1.7 (z=-0.27) | +0.36x (z=+0.92) | +0.04 | unresolved |
| 6 | `medina-quarter-houses-the-districts` | #759 · **on** · -0.28% (8.4%) | +4.2pp [-8.3, +14.6] (z=+0.70) | +4.2pp [-10.4, +20.8] (z=+0.53) | +0.15 [-0.35, +0.73] (z=+0.54) | -0.007x [-0.022, +0.009] (z=-0.86) | +0.8t [-5.3, +7.1] (z=+0.25) | -5.6 (z=-0.91) | **+0.97x** [+0.33, +1.74] (z=+2.64) | -0.04 | unresolved |
| 7 | `battle-planner` (vs `battle-planner-3`) | #21 · off · +0.86% (100.0%) | +4.2pp [-8.3, +16.7] (z=+0.70) | -4.2pp [-20.8, +10.4] (z=-0.53) | +0.02 [-0.48, +0.54] (z=+0.08) | -0.010x [-0.026, +0.005] (z=-1.29) | -2.4t [-8.5, +3.7] (z=-0.75) | +3.0 (z=+0.49) | -0.70x [-1.51, -0.05] (z=-1.84) | -0.30 | unresolved |
| 8 | `culture-building-debt` | #118 · off · +0.28% (86.5%) | **-12.5pp** [-25.0, -2.1] (z=-2.21) | -12.5pp [-27.1, +2.1] (z=-1.63) | -0.10 [-0.60, +0.42] (z=-0.39) | +0.001x [-0.016, +0.017] (z=+0.18) | -5.3t [-11.3, +1.0] (z=-1.71) | -2.7 (z=-0.43) | +0.30x (z=+0.78) | -0.82 | **INVERSION (strong)** |
| 9 | `surge-arm-yields-to-the-capture` | #778 · **on** · -0.32% (16.8%) | -4.2pp [-16.7, +6.2] (z=-0.70) | -12.5pp [-27.1, +2.1] (z=-1.63) | +0.23 [-0.25, +0.77] (z=+0.86) | -0.006x [-0.023, +0.010] (z=-0.79) | -5.4t [-11.3, +0.3] (z=-1.74) | -7.6 (z=-1.24) | -0.20x (z=-0.52) | -1.00 | AGREE (leaning) |
| 10 | `settle-sooner` | #34 · off · +0.58% (98.4%) | +0.0pp [-10.4, +12.5] (z=+0.00) | -4.2pp [-18.8, +10.4] (z=-0.53) | +0.31 [-0.19, +0.83] (z=+1.18) | **-0.020x** [-0.037, -0.006] (z=-2.64) | -2.2t [-8.8, +3.8] (z=-0.69) | -9.0 (z=-1.47) | -0.10x (z=-0.25) | -1.09 | **INVERSION (strong)** |
| 11 | `napoleon-establishments-before-the-army` | #72 · **on** · +0.39% (97.5%) | -4.2pp [-16.7, +8.3] (z=-0.70) | -8.3pp [-22.9, +6.2] (z=-1.07) | +0.40 [-0.08, +0.92] (z=+1.51) | -0.013x [-0.028, +0.003] (z=-1.64) | -4.3t [-10.5, +1.4] (z=-1.36) | -4.2 (z=-0.67) | -0.41x (z=-1.06) | -1.23 | **INVERSION (leaning)** |

### Key Takeaways from the 2026-12-23 Snapshot

1. **Three clear Prince-vs-Deity inversions emerged in 96 games:**
   - **`settle-sooner`** (Prince #34, +0.58%, `P(>0) = 98.4%`, off): dropped final
     score ratio by **`-0.020x`** (`0.110x` → `0.089x`, `z = -2.64`,
     `P(beneficial) = 0.3%`), cost `-9.0` t100 Production (`z = -1.47`), and
     increased cities lost by `+0.31`. Rushing Settlers onto nearer/weaker sites
     pays on Prince self-play but leaves cities weaker and harder to hold under
     Deity RHAI pressure.
   - **`culture-building-debt`** (Prince #118, +0.28%, `P(>0) = 86.5%`, off):
     dropped turn-80 survival by **`-12.5pp`** (`81.2%` → `68.8%`, `z = -2.21`,
     `P(beneficial) = 1.1%`), turn-100 survival by `-12.5pp` (`z = -1.63`), and
     turn margin by `-5.3t` (`z = -1.71`). Prioritizing Theater Square building
     debt diverts hammers away from defense during the early war window.
   - **`napoleon-establishments-before-the-army`** (Prince #72, +0.39%,
     `P(>0) = 97.5%`, **currently default ON**): ranked **dead last (#11/11)**
     on `rhai-5-live` (`composite_z = -1.23`), hurting every primary metric
     (`score_ratio -0.013x z=-1.64`, `cities_lost_100 +0.40 z=+1.51`,
     `turn_margin -4.3t z=-1.36`, `alive_t100 -8.3pp z=-1.07`). Lowering the
     peacetime army floor to 0.6× pays in peaceful self-play and leaves the seat
     under-defended against RHAI's sudden joint wars.
2. **Positive controls and Deity-validated promotions:**
   - **`garrison-under-fire`** (Prince #6, **on**) ranked **#1/11** on Deity
     (`Alive t80 +12.5pp z=+2.21`, `Turn margin +6.3t z=+2.04`, `Alive t100 +12.5pp`),
     confirming sensitivity of the 48-pair design.
   - **`connect-the-luxury-2`** (replacing default-on `connect-the-luxury`,
     Prince #40) produced the strongest economic lift of the cohort
     (**`t100 Prod +14.5 [+3.0, +26.0] z=+2.46`**, `44.0` vs `29.4`), cut cities
     lost by `-0.48` (`z = -1.85`), and improved K/D by `+0.67x` (`z = +1.76`).
   - **`first-builder-reserve`** (`cities_lost_100 -0.52 z=-2.02`,
     `Alive t100 +12.5pp z=+1.63`) and **`siege-train`** (`cities_lost_100 -0.56 z=-2.20`)
     both significantly reduced city losses under RHAI siege pressure.
   - **`battle-planner`** (v1 replacing default-on `battle-planner-3`, Prince
     #21) did **not** beat `battle-planner-3` on Deity (`Score ratio -0.010x z=-1.29`,
     `K/D -0.70x [-1.51, -0.05] z=-1.84`), cautioning against promoting v1 over v3
     from Prince rankings alone.
3. **Worst Prince default-ON candidates:**
   - **`surge-arm-yields-to-the-capture`** (Prince #778, **on**) hurt across
     every survival and economy axis (`Alive t100 -12.5pp z=-1.63`,
     `Turn margin -5.4t z=-1.74`, `t100 Prod -7.6 z=-1.24`), agreeing with
     Prince that it is a prime withhold/cull candidate.
   - **`raids-cut-tourism`** (Prince #818, **on**) and
     **`medina-quarter-houses-the-districts`** (Prince #759, **on**) were flat on
     early-game survival (`composite_z` `+0.04` and `-0.04`) and require full
     250-turn `deity-no-diplo-religion` confirmation before a Deity verdict.
