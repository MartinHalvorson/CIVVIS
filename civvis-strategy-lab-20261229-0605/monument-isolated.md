# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 14:24 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 646 genes, read from science-without-adaptive-monuments.txt
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1868700000..1868700299`, `1868800000..1868800299`)
- **Pooled baseline (2 independent blocks):** win 51.7% (310/600), alive t80 99.2%, alive t100 99.2%, cities lost t100 0.26, score ratio 0.745x, turn margin +4.0t, captures 0.51, t100 prod 533.5
  - **Block 0 baseline** (seeds `1868700000..1868700299`, n=300): win 54.0% (162/300), alive t80 99.7%, alive t100 99.7%, cities lost t100 0.29, score ratio 0.755x, turn margin +8.6t, t100 prod 542.1
  - **Block 1 baseline** (seeds `1868800000..1868800299`, n=300): win 49.3% (148/300), alive t80 98.7%, alive t100 98.7%, cities lost t100 0.24, score ratio 0.735x, turn margin -0.6t, t100 prod 525.0
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Strong cross-block sign flip on `science-seat-monuments` (B0=+1.27, B1=-0.33)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-seat-monuments` | #542 · off · -0.04% | +3.0pp (z=+1.52) | +5.7t (z=+1.59) | -0.007x (z=-0.71) | +0.0pp (z=+0.00) | +0.60 | B0:+1.27 / B1:-0.33 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-seat-monuments` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=578/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1868700000..1868700299` | 293/300 | +1.27 | -1.27 | +7.0pp (z=+2.81) | +12.7t (z=+2.83) | -0.008x (z=-0.57) | +0.0pp (z=+0.00) | helps |
| 1 | `1868800000..1868800299` | 285/300 | -0.33 | +0.33 | -1.0pp (z=-0.33) | -1.3t (z=-0.23) | -0.006x (z=-0.44) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 51.7pp | 48.7pp | +3.0pp [-0.7, +6.8] (z=+1.52) | 93.4% |
| Turn margin Δ | 4.0t | -1.7t | +5.7t [-1.4, +12.7] (z=+1.59) | 94.2% |
| Score ratio Δ | 0.745x | 0.752x | -0.007x [-0.024, +0.012] (z=-0.71) | 24.8% |
| Alive t100 Δ | 99.2pp | 99.2pp | +0.0pp [-0.5, +0.5] (z=+0.00) | 50.2% |
| Alive t80 Δ | 99.2pp | 99.3pp | -0.2pp [-0.5, +0.0] (z=-1.00) | 17.9% |
| Cities lost t100 Δ | 0.26 | 0.25 | +0.01 [-0.04, +0.07] (z=+0.56) | 27.7% |
| Cities taken Δ | 0.51 | 0.47 | +0.04 [-0.10, +0.19] (z=+0.53) | 70.7% |
| t100 Prod Δ | 533.5 | 534.0 | -0.5 [-12.5, +11.1] (z=-0.08) | 45.9% |
| K/D Δ | 4.56x | 4.73x | -0.17x [-0.46, +0.12] (z=-1.18) | 13.0% |
