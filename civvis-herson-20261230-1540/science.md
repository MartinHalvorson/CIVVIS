# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-30 16:27 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 642 genes, the rules a live science seat plays
- **Binary:** commit `52ec1c3e0e23` · genes sha `714cc7647330` · binary sha `66db156757e9`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1960400000..1960400149`, `1960500000..1960500149`)
- **Pooled baseline (2 independent blocks):** win 54.0% (162/300), alive t80 99.7%, alive t100 99.7%, cities lost t100 0.30, score ratio 0.734x, turn margin +7.7t, captures 0.39, t100 prod 515.6
  - **Block 0 baseline** (seeds `1960400000..1960400149`, n=150): win 58.7% (88/150), alive t80 99.3%, alive t100 99.3%, cities lost t100 0.29, score ratio 0.749x, turn margin +15.4t, t100 prod 521.0
  - **Block 1 baseline** (seeds `1960500000..1960500149`, n=150): win 49.3% (74/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.31, score ratio 0.719x, turn margin -0.0t, t100 prod 510.1
- **Shared-baseline butterfly-bias check:** clean (Block 0: 0 better / 2 worse vs baseline, Block 1: 0 better / 2 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `settler-founds-close-to-home` | #9 · **on** · +1.39% | +11.7pp (z=+4.15) | +20.7t (z=+4.26) | +0.044x (z=+3.02) | +0.0pp (z=+0.00) | +4.6pp (z=+2.56) | +33 (z=+3.95) | +2.86 | B0:+2.07 / B1:+1.94 | confirmed-helps (2/2) | AGREE (strong) |
| 2 | `settle-sooner` | #30 · off · +0.50% | -7.0pp (z=-2.48) | -11.2t (z=-2.23) | +0.003x (z=+0.22) | +0.0pp (z=+0.00) | -1.4pp (z=-0.82) | -18 (z=-2.16) | -1.12 | B0:-0.66 / B1:-1.21 | confirmed-hurts (2/2) | **INVERSION (strong)** |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `settler-founds-close-to-home` (helps · AGREE (strong))

Per-block confirmation (`confirmed-helps`, sign_consistent=True, changed_pairs=300/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960400000..1960400149` | 150/150 | +2.07 | -2.07 | +15.3pp (z=+3.74) | +25.9t (z=+3.64) | +0.036x (z=+1.90) | -0.7pp (z=-1.00) | helps |
| 1 | `1960500000..1960500149` | 150/150 | +1.94 | -1.94 | +8.0pp (z=+2.08) | +15.6t (z=+2.35) | +0.052x (z=+2.34) | +0.7pp (z=+1.00) | helps |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.0pp | 42.3pp | +11.7pp [+6.3, +17.3] (z=+4.15) | 100.0% |
| Turn margin Δ | 7.7t | -13.0t | +20.7t [+11.2, +30.6] (z=+4.26) | 100.0% |
| Score ratio Δ | 0.734x | 0.690x | +0.044x [+0.016, +0.072] (z=+3.02) | 99.9% |
| Alive t100 Δ | 99.7pp | 99.7pp | +0.0pp [-1.0, +1.0] (z=+0.00) | 50.3% |
| Alive t80 Δ | 99.7pp | 99.7pp | +0.0pp [-1.0, +1.0] (z=+0.00) | 48.5% |
| Cities lost t100 Δ | 0.30 | 0.35 | -0.05 [-0.14, +0.04] (z=-1.12) | 88.0% |
| Cities taken Δ | 0.39 | 0.37 | +0.02 [-0.12, +0.18] (z=+0.30) | 62.0% |
| t100 Prod Δ | 515.6 | 483.4 | +32.1 [+12.9, +51.7] (z=+3.20) | 99.9% |
| K/D Δ | 4.42x | 4.25x | +0.17x [-0.22, +0.54] (z=+0.91) | 82.2% |
| Finish Δ | 77.3pp | 72.7pp | +4.6pp [+1.1, +8.0] (z=+2.56) | 99.5% |
| Game Elo Δ | 243 | 209 | +33 [+17, +49] (z=+3.95) | 100.0% |

### `settle-sooner` (hurts · INVERSION (strong))

Per-block confirmation (`confirmed-hurts`, sign_consistent=True, changed_pairs=300/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960400000..1960400149` | 150/150 | -0.66 | -0.66 | -6.7pp (z=-1.73) | -10.7t (z=-1.56) | +0.013x (z=+0.63) | +0.0pp (z=+0.00) | flat |
| 1 | `1960500000..1960500149` | 150/150 | -1.21 | -1.21 | -7.3pp (z=-1.77) | -11.6t (z=-1.59) | -0.006x (z=-0.27) | +0.0pp (z=+0.00) | leans-hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 47.0pp | 54.0pp | -7.0pp [-12.7, -1.3] (z=-2.48) | 0.8% |
| Turn margin Δ | -3.5t | 7.7t | -11.2t [-21.1, -1.4] (z=-2.23) | 1.2% |
| Score ratio Δ | 0.738x | 0.734x | +0.003x [-0.028, +0.034] (z=+0.22) | 59.7% |
| Alive t100 Δ | 99.7pp | 99.7pp | +0.0pp [-1.0, +1.0] (z=+0.00) | 48.9% |
| Alive t80 Δ | 99.7pp | 99.7pp | +0.0pp [-1.0, +1.0] (z=+0.00) | 51.1% |
| Cities lost t100 Δ | 0.27 | 0.30 | -0.03 [-0.12, +0.05] (z=-0.74) | 77.4% |
| Cities taken Δ | 0.52 | 0.39 | +0.12 [-0.03, +0.29] (z=+1.45) | 93.8% |
| t100 Prod Δ | 524.1 | 515.6 | +8.6 [-14.0, +32.2] (z=+0.70) | 75.6% |
| K/D Δ | 4.84x | 4.42x | +0.42x [+0.05, +0.83] (z=+2.11) | 98.4% |
| Finish Δ | 76.0pp | 77.3pp | -1.4pp [-4.7, +1.9] (z=-0.82) | 19.0% |
| Game Elo Δ | 225 | 243 | -18 [-34, -1] (z=-2.16) | 1.9% |
