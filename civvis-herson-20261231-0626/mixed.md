# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-31 09:55 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 631 genes, the rules every live seat plays
- **Binary:** commit `895722016967` · genes sha `714cc7647330` · binary sha `a6c5bcf96f89`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1973100000..1973100149`, `1973200000..1973200149`)
- **Pooled baseline (2 independent blocks):** win 42.0% (126/300), alive t80 94.0%, alive t100 87.7%, cities lost t100 1.07, score ratio 0.229x, turn margin -25.4t, captures 0.02, t100 prod 84.6
  - **Block 0 baseline** (seeds `1973100000..1973100149`, n=150): win 44.0% (66/150), alive t80 94.0%, alive t100 86.7%, cities lost t100 1.09, score ratio 0.238x, turn margin -21.6t, t100 prod 85.2
  - **Block 1 baseline** (seeds `1973200000..1973200149`, n=150): win 40.0% (60/150), alive t80 94.0%, alive t100 88.7%, cities lost t100 1.05, score ratio 0.221x, turn margin -29.2t, t100 prod 84.0
- **Field v live games:** wars opened on us by t100 2.11 (live 1.97), at war by t45 0.47 (live 0.42), rivals met by t100 4.22 (live 3.72, **off**), turns at peace as friends to t90 0.06 (live 0.05), alive at t100 0.88 (live 0.67, **off**), turn of a rival's Science win 163.39 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `chemistry-before-the-rocket` (B0=-0.31, B1=+0.11)
  - Primary-metric cross-block sign flip on `campus-building-claims-the-queue`: score_ratio (+0.78/-1.54)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.500` · **Inversions:** 0 (none)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `power-the-laboratory-2` | #403 · off · +0.03% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0 (z=+0.00) | +0.00 | B0:+0.00 / B1:+0.00 | inert | unresolved |
| 2 | `chemistry-before-the-rocket` | #731 · off · -0.15% | -0.3pp (z=-0.58) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.50) | -0.1pp (z=-0.20) | -1 (z=-0.44) | -0.04 | B0:-0.31 / B1:+0.11 | **sign-flip** (1+/1-) | unresolved |
| 3 | `campus-building-claims-the-queue` | #305 · off · +0.08% | -2.3pp (z=-1.26) | -0.3pp (z=-1.00) | -0.00 (z=-0.18) | -0.000x (z=-0.03) | -0.7pp (z=-0.49) | -6 (z=-1.01) | -0.53 | B0:-0.26 / B1:-0.84 | consistent-weak (2/2) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `power-the-laboratory-2` (flat · unresolved)

Per-block confirmation (`inert`, sign_consistent=False, changed_pairs=0/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973100000..1973100149` | 0/150 | +0.00 | +0.00 | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | flat |
| 1 | `1973200000..1973200149` | 0/150 | +0.00 | +0.00 | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.0pp | 42.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 87.7pp | 87.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.07 | 1.07 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.229x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t80 Δ | 94.0pp | 94.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -25.4t | -25.4t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 84.6 | 84.6 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.91x | 1.91x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |
| Finish Δ | 52.5pp | 52.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Game Elo Δ | 176 | 176 | +0 [+0, +0] (z=+0.00) | 50.0% |

### `chemistry-before-the-rocket` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=27/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973100000..1973100149` | 13/150 | -0.31 | -0.31 | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.001x (z=-0.62) | flat |
| 1 | `1973200000..1973200149` | 14/150 | +0.11 | +0.11 | -0.7pp (z=-1.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.002x (z=+1.23) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 41.7pp | 42.0pp | -0.3pp [-1.7, +0.7] (z=-0.58) | 27.6% |
| Alive t100 Δ | 87.7pp | 87.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.07 | 1.07 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.230x | 0.229x | +0.000x [-0.001, +0.002] (z=+0.50) | 70.0% |
| Alive t80 Δ | 94.0pp | 94.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -26.0t | -25.4t | -0.6t [-2.3, +1.1] (z=-0.62) | 25.3% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 84.8 | 84.6 | +0.2 [-0.0, +0.7] (z=+1.23) | 95.5% |
| K/D Δ | 1.90x | 1.91x | -0.00x [-0.03, +0.02] (z=-0.27) | 42.1% |
| Finish Δ | 52.4pp | 52.5pp | -0.1pp [-1.1, +0.8] (z=-0.20) | 42.0% |
| Game Elo Δ | 176 | 176 | -1 [-5, +3] (z=-0.44) | 35.6% |

### `campus-building-claims-the-queue` (flat · unresolved)

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=166/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973100000..1973100149` | 85/150 | -0.26 | +0.26 | -3.3pp (z=-1.21) | -0.7pp (z=-1.00) | -0.01 (z=-0.39) | +0.004x (z=+0.78) | flat |
| 1 | `1973200000..1973200149` | 81/150 | -0.84 | +0.84 | -1.3pp (z=-0.53) | +0.0pp (z=+0.00) | +0.01 (z=+0.45) | -0.005x (z=-1.54) | leans-hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.0pp | 44.3pp | -2.3pp [-6.0, +1.0] (z=-1.26) | 10.3% |
| Alive t100 Δ | 87.7pp | 88.0pp | -0.3pp [-1.0, +0.0] (z=-1.00) | 17.8% |
| Cities lost t100 Δ | 1.07 | 1.07 | -0.00 [-0.04, +0.03] (z=-0.18) | 57.7% |
| Score ratio Δ | 0.229x | 0.229x | -0.000x [-0.006, +0.006] (z=-0.03) | 48.6% |
| Alive t80 Δ | 94.0pp | 94.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -25.4t | -21.5t | -3.9t [-10.8, +2.8] (z=-1.12) | 13.9% |
| Cities taken Δ | 0.02 | 0.01 | +0.01 [+0.00, +0.02] (z=+1.74) | 97.6% |
| t100 Prod Δ | 84.6 | 84.8 | -0.2 [-1.8, +1.5] (z=-0.20) | 43.0% |
| K/D Δ | 1.91x | 1.88x | +0.03x [-0.11, +0.20] (z=+0.37) | 64.0% |
| Finish Δ | 52.5pp | 53.2pp | -0.7pp [-3.6, +2.2] (z=-0.49) | 29.9% |
| Game Elo Δ | 176 | 183 | -6 [-19, +6] (z=-1.01) | 14.8% |
