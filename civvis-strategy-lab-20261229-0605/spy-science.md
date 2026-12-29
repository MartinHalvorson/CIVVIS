# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 13:43 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 800 paired maps per arm across 2 independent blocks (400/block; seeds `1866500000..1866500399`, `1866600000..1866600399`)
- **Pooled baseline (2 independent blocks):** win 50.0% (400/800), alive t80 100.0%, alive t100 99.9%, cities lost t100 0.24, score ratio 0.744x, turn margin +2.2t, captures 0.38, t100 prod 526.1
  - **Block 0 baseline** (seeds `1866500000..1866500399`, n=400): win 52.2% (209/400), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.24, score ratio 0.755x, turn margin +5.5t, t100 prod 536.0
  - **Block 1 baseline** (seeds `1866600000..1866600399`, n=400): win 47.8% (191/400), alive t80 100.0%, alive t100 99.8%, cities lost t100 0.23, score ratio 0.732x, turn margin -1.1t, t100 prod 516.2
- **Shared-baseline butterfly-bias check:** clean (Block 0: 1 better / 0 worse vs baseline, Block 1: 1 better / 0 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-denial-trains-spies` | #704 · off · -0.18% | +0.8pp (z=+0.65) | +1.3t (z=+0.67) | +0.008x (z=+1.93) | +0.0pp (z=+0.00) | +1.09 | B0:+0.46 / B1:+1.10 | consistent-weak (2/2) | **INVERSION (leaning)** |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-denial-trains-spies` (leans-helps · INVERSION (leaning))

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=790/800):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1866500000..1866500399` | 396/400 | +0.46 | +0.46 | +0.0pp (z=+0.00) | +0.4t (z=+0.15) | +0.008x (z=+1.22) | +0.0pp (z=+0.00) | flat |
| 1 | `1866600000..1866600399` | 394/400 | +1.10 | +1.10 | +1.5pp (z=+0.97) | +2.2t (z=+0.83) | +0.009x (z=+1.51) | +0.0pp (z=+0.00) | leans-helps |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.8pp | 50.0pp | +0.8pp [-1.5, +2.9] (z=+0.65) | 71.9% |
| Turn margin Δ | 3.6t | 2.2t | +1.3t [-2.4, +5.4] (z=+0.67) | 75.5% |
| Score ratio Δ | 0.752x | 0.744x | +0.008x [+0.000, +0.017] (z=+1.93) | 97.6% |
| Alive t100 Δ | 99.9pp | 99.9pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.25 | 0.24 | +0.01 [-0.00, +0.02] (z=+1.42) | 6.8% |
| Cities taken Δ | 0.46 | 0.38 | +0.08 [-0.02, +0.17] (z=+1.51) | 93.8% |
| t100 Prod Δ | 528.2 | 526.1 | +2.0 [-1.3, +5.6] (z=+1.13) | 87.2% |
| K/D Δ | 4.60x | 4.69x | -0.09x [-0.26, +0.08] (z=-1.02) | 16.3% |
