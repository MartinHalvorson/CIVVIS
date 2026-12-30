# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-30 22:19 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 642 genes, the rules a live science seat plays
- **Binary:** commit `f7147e4a84dc` · genes sha `714cc7647330` · binary sha `b4f325f7cef9`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1972400000..1972400149`, `1972500000..1972500149`)
- **Pooled baseline (2 independent blocks):** win 52.7% (158/300), alive t80 100.0%, alive t100 99.7%, cities lost t100 0.33, score ratio 0.729x, turn margin +5.6t, captures 0.42, t100 prod 526.3
  - **Block 0 baseline** (seeds `1972400000..1972400149`, n=150): win 52.0% (78/150), alive t80 100.0%, alive t100 99.3%, cities lost t100 0.25, score ratio 0.724x, turn margin +5.1t, t100 prod 532.2
  - **Block 1 baseline** (seeds `1972500000..1972500149`, n=150): win 53.3% (80/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.40, score ratio 0.735x, turn margin +6.1t, t100 prod 520.5
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `trade-growth-to-district` (B0=+0.66, B1=-0.10)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `early-route-feeds-production` | #21 · **on** · +0.68% | +5.0pp (z=+2.07) | +8.2t (z=+1.93) | +0.011x (z=+0.92) | +0.0pp (z=+0.00) | +2.8pp (z=+2.19) | +15 (z=+2.31) | +1.64 | B0:+0.30 / B1:+2.13 | confirmed-helps (2/2) | AGREE (strong) |
| 2 | `trade-growth-to-district` | #273 · **on** · +0.11% | +0.7pp (z=+0.71) | +0.3t (z=+0.19) | +0.002x (z=+0.38) | +0.0pp (z=+0.00) | +1.3pp (z=+2.50) | +3 (z=+1.34) | +0.43 | B0:+0.66 / B1:-0.10 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `early-route-feeds-production` (helps · AGREE (strong))

Per-block confirmation (`confirmed-helps`, sign_consistent=True, changed_pairs=295/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1972400000..1972400149` | 148/150 | +0.30 | -0.30 | +2.0pp (z=+0.54) | +2.9t (z=+0.44) | -0.001x (z=-0.07) | +0.0pp (z=+0.00) | flat |
| 1 | `1972500000..1972500149` | 147/150 | +2.13 | -2.13 | +8.0pp (z=+2.61) | +13.5t (z=+2.49) | +0.022x (z=+1.28) | +0.0pp (z=+0.00) | helps |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.7pp | 47.7pp | +5.0pp [+0.3, +9.7] (z=+2.07) | 98.3% |
| Turn margin Δ | 5.6t | -2.6t | +8.2t [+0.4, +16.7] (z=+1.93) | 98.2% |
| Score ratio Δ | 0.729x | 0.719x | +0.011x [-0.011, +0.033] (z=+0.92) | 83.2% |
| Alive t100 Δ | 99.7pp | 99.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.29 | +0.04 [-0.03, +0.10] (z=+1.08) | 13.7% |
| Cities taken Δ | 0.42 | 0.39 | +0.04 [-0.11, +0.19] (z=+0.48) | 69.2% |
| t100 Prod Δ | 526.3 | 508.5 | +17.8 [+3.1, +31.7] (z=+2.34) | 99.0% |
| K/D Δ | 4.42x | 4.46x | -0.04x [-0.35, +0.26] (z=-0.26) | 40.6% |
| Finish Δ | 78.7pp | 75.9pp | +2.8pp [+0.3, +5.3] (z=+2.19) | 98.7% |
| Game Elo Δ | 242 | 226 | +15 [+3, +28] (z=+2.31) | 99.2% |

### `trade-growth-to-district` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=120/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1972400000..1972400149` | 62/150 | +0.66 | -0.66 | +0.7pp (z=+0.58) | +0.6t (z=+0.32) | +0.008x (z=+1.09) | +0.0pp (z=+0.00) | flat |
| 1 | `1972500000..1972500149` | 58/150 | -0.10 | +0.10 | +0.7pp (z=+0.45) | +0.0t (z=+0.02) | -0.004x (z=-0.75) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.7pp | 52.0pp | +0.7pp [-1.3, +2.7] (z=+0.71) | 75.1% |
| Turn margin Δ | 5.6t | 5.3t | +0.3t [-2.6, +3.3] (z=+0.19) | 56.8% |
| Score ratio Δ | 0.729x | 0.728x | +0.002x [-0.007, +0.011] (z=+0.38) | 66.1% |
| Alive t100 Δ | 99.7pp | 99.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.32 | +0.00 [-0.02, +0.03] (z=+0.28) | 37.6% |
| Cities taken Δ | 0.42 | 0.35 | +0.08 [+0.00, +0.16] (z=+1.89) | 97.4% |
| t100 Prod Δ | 526.3 | 526.8 | -0.5 [-6.8, +5.4] (z=-0.16) | 42.9% |
| K/D Δ | 4.42x | 4.38x | +0.04x [-0.11, +0.17] (z=+0.59) | 71.5% |
| Finish Δ | 78.7pp | 77.5pp | +1.3pp [+0.3, +2.3] (z=+2.50) | 99.7% |
| Game Elo Δ | 242 | 238 | +3 [-1, +9] (z=+1.34) | 92.0% |
