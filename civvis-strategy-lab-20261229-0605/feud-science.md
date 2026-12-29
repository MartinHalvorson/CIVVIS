# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 08:45 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e1489a49eb54` · genes sha `8191f41380df` · binary sha `0d924d5b454e`
- **Sample:** 800 paired maps per arm across 2 independent blocks (400/block; seeds `1863600000..1863600399`, `1863700000..1863700399`)
- **Pooled baseline (2 independent blocks):** win 48.9% (391/800), alive t80 99.9%, alive t100 99.6%, cities lost t100 0.28, score ratio 0.755x, turn margin +0.2t, captures 0.42, t100 prod 535.9
  - **Block 0 baseline** (seeds `1863600000..1863600399`, n=400): win 47.5% (190/400), alive t80 99.8%, alive t100 99.5%, cities lost t100 0.30, score ratio 0.752x, turn margin -2.0t, t100 prod 534.6
  - **Block 1 baseline** (seeds `1863700000..1863700399`, n=400): win 50.2% (201/400), alive t80 100.0%, alive t100 99.8%, cities lost t100 0.26, score ratio 0.757x, turn margin +2.3t, t100 prod 537.2
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `science-feudalism-for-builders` (B0=+0.41, B1=-0.36)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-feudalism-for-builders` | — | -0.5pp (z=-0.35) | -0.3t (z=-0.13) | -0.001x (z=-0.09) | +0.1pp (z=+0.58) | +0.00 | B0:+0.41 / B1:-0.36 | **sign-flip** (1+/1-) | no-prince-ref |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-feudalism-for-builders` (flat · no-prince-ref)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=676/800):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1863600000..1863600399` | 338/400 | +0.41 | +0.41 | -0.2pp (z=-0.12) | +0.1t (z=+0.02) | +0.006x (z=+0.74) | +0.2pp (z=+1.00) | flat |
| 1 | `1863700000..1863700399` | 338/400 | -0.36 | -0.36 | -0.8pp (z=-0.39) | -0.8t (z=-0.22) | -0.007x (z=-0.82) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 48.4pp | 48.9pp | -0.5pp [-3.4, +2.4] (z=-0.35) | 37.1% |
| Turn margin Δ | -0.2t | 0.2t | -0.3t [-5.4, +5.0] (z=-0.13) | 45.5% |
| Score ratio Δ | 0.754x | 0.755x | -0.001x [-0.012, +0.011] (z=-0.09) | 44.1% |
| Alive t100 Δ | 99.8pp | 99.6pp | +0.1pp [-0.2, +0.5] (z=+0.58) | 72.6% |
| Alive t80 Δ | 99.8pp | 99.9pp | -0.1pp [-0.4, +0.0] (z=-1.00) | 17.5% |
| Cities lost t100 Δ | 0.28 | 0.28 | +0.00 [-0.03, +0.03] (z=+0.08) | 46.8% |
| Cities taken Δ | 0.40 | 0.42 | -0.02 [-0.12, +0.08] (z=-0.33) | 38.7% |
| t100 Prod Δ | 534.6 | 535.9 | -1.3 [-9.5, +6.9] (z=-0.30) | 38.5% |
| K/D Δ | 4.41x | 4.57x | -0.16x [-0.33, +0.01] (z=-1.79) | 3.4% |
