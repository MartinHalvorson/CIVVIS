# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-31 10:26 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 643 genes, the rules a live science seat plays
- **Binary:** commit `895722016967` · genes sha `714cc7647330` · binary sha `a6c5bcf96f89`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1973400000..1973400149`, `1973500000..1973500149`)
- **Pooled baseline (2 independent blocks):** win 56.0% (168/300), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.26, score ratio 0.734x, turn margin +14.3t, captures 0.38, t100 prod 539.7
  - **Block 0 baseline** (seeds `1973400000..1973400149`, n=150): win 53.3% (80/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.25, score ratio 0.752x, turn margin +8.5t, t100 prod 537.6
  - **Block 1 baseline** (seeds `1973500000..1973500149`, n=150): win 58.7% (88/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.27, score ratio 0.717x, turn margin +20.2t, t100 prod 541.8
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Strong cross-block sign flip on `chemistry-before-the-rocket` (B0=+1.76, B1=-1.54)
  - Cross-block sign flip on `campus-building-claims-the-queue` (B0=+0.21, B1=-0.43)
- **Prince vs Deity rank correlation (Spearman ρ):** `-1.000` · **Inversions:** 0 (none)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `chemistry-before-the-rocket` | #731 · off · -0.15% | +0.7pp (z=+0.45) | +1.4t (z=+0.53) | +0.002x (z=+0.44) | +0.0pp (z=+0.00) | +0.8pp (z=+1.08) | +3 (z=+0.68) | +0.47 | B0:+1.76 / B1:-1.54 | **sign-flip** (1+/1-) | unresolved |
| 2 | `power-the-laboratory-2` | #403 · off · +0.03% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0 (z=+0.00) | +0.00 | B0:+0.00 / B1:+0.00 | inert | unresolved |
| 3 | `campus-building-claims-the-queue` | #305 · off · +0.08% | -0.3pp (z=-0.33) | -0.7t (z=-0.42) | -0.001x (z=-0.31) | +0.0pp (z=+0.00) | +0.1pp (z=+0.13) | -1 (z=-0.21) | -0.36 | B0:+0.21 / B1:-0.43 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `chemistry-before-the-rocket` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=84/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973400000..1973400149` | 41/150 | +1.76 | +1.76 | +4.7pp (z=+1.96) | +8.9t (z=+2.09) | +0.010x (z=+1.23) | +0.0pp (z=+0.00) | helps |
| 1 | `1973500000..1973500149` | 43/150 | -1.54 | -1.54 | -3.3pp (z=-1.91) | -6.1t (z=-1.98) | -0.005x (z=-0.74) | +0.0pp (z=+0.00) | hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.7pp | 56.0pp | +0.7pp [-2.3, +3.7] (z=+0.45) | 68.4% |
| Turn margin Δ | 15.8t | 14.3t | +1.4t [-4.0, +7.0] (z=+0.53) | 70.7% |
| Score ratio Δ | 0.737x | 0.734x | +0.002x [-0.008, +0.013] (z=+0.44) | 68.5% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.26 | +0.00 [-0.02, +0.02] (z=+0.00) | 50.8% |
| Cities taken Δ | 0.32 | 0.38 | -0.05 [-0.13, +0.02] (z=-1.37) | 7.6% |
| t100 Prod Δ | 538.3 | 539.7 | -1.4 [-8.5, +6.1] (z=-0.38) | 35.4% |
| K/D Δ | 4.24x | 4.33x | -0.09x [-0.28, +0.06] (z=-1.09) | 13.6% |
| Finish Δ | 81.3pp | 80.4pp | +0.8pp [-0.6, +2.3] (z=+1.08) | 87.0% |
| Game Elo Δ | 255 | 252 | +3 [-5, +11] (z=+0.68) | 74.1% |

### `power-the-laboratory-2` (flat · unresolved)

Per-block confirmation (`inert`, sign_consistent=False, changed_pairs=0/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973400000..1973400149` | 0/150 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |
| 1 | `1973500000..1973500149` | 0/150 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.0pp | 56.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 14.3t | 14.3t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.734x | 0.734x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.26 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.38 | 0.38 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 539.7 | 539.7 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.33x | 4.33x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |
| Finish Δ | 80.4pp | 80.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Game Elo Δ | 252 | 252 | +0 [+0, +0] (z=+0.00) | 50.0% |

### `campus-building-claims-the-queue` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=53/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1973400000..1973400149` | 29/150 | +0.21 | -0.21 | +0.7pp (z=+0.58) | +1.3t (z=+0.71) | -0.004x (z=-0.65) | +0.0pp (z=+0.00) | flat |
| 1 | `1973500000..1973500149` | 24/150 | -0.43 | +0.43 | -1.3pp (z=-0.82) | -2.8t (z=-0.96) | +0.002x (z=+0.48) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.0pp | 56.3pp | -0.3pp [-2.3, +1.7] (z=-0.33) | 38.2% |
| Turn margin Δ | 14.3t | 15.1t | -0.7t [-4.2, +2.6] (z=-0.42) | 34.0% |
| Score ratio Δ | 0.734x | 0.735x | -0.001x [-0.008, +0.005] (z=-0.31) | 38.2% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.26 | +0.00 [-0.01, +0.01] (z=+0.00) | 51.6% |
| Cities taken Δ | 0.38 | 0.36 | +0.01 [-0.02, +0.06] (z=+0.62) | 72.3% |
| t100 Prod Δ | 539.7 | 541.9 | -2.2 [-5.6, +1.2] (z=-1.21) | 10.8% |
| K/D Δ | 4.33x | 4.35x | -0.01x [-0.11, +0.08] (z=-0.22) | 41.2% |
| Finish Δ | 80.4pp | 80.4pp | +0.1pp [-1.0, +1.1] (z=+0.13) | 57.9% |
| Game Elo Δ | 252 | 253 | -1 [-7, +5] (z=-0.21) | 40.2% |
