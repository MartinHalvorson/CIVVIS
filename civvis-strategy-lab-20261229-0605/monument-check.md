# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 13:06 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1868700000..1868700299`, `1868800000..1868800299`)
- **Pooled baseline (2 independent blocks):** win 51.7% (310/600), alive t80 99.2%, alive t100 99.2%, cities lost t100 0.26, score ratio 0.745x, turn margin +4.0t, captures 0.51, t100 prod 533.5
  - **Block 0 baseline** (seeds `1868700000..1868700299`, n=300): win 54.0% (162/300), alive t80 99.7%, alive t100 99.7%, cities lost t100 0.29, score ratio 0.755x, turn margin +8.6t, t100 prod 542.1
  - **Block 1 baseline** (seeds `1868800000..1868800299`, n=300): win 49.3% (148/300), alive t80 98.7%, alive t100 98.7%, cities lost t100 0.24, score ratio 0.735x, turn margin -0.6t, t100 prod 525.0
- **Shared-baseline butterfly-bias check:** clean (Block 0: 0 better / 0 worse vs baseline, Block 1: 0 better / 0 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-seat-monuments` | #542 · off · -0.04% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | B0:+0.00 / B1:+0.00 | inert | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-seat-monuments` (flat · unresolved)

Per-block confirmation (`inert`, sign_consistent=False, changed_pairs=0/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1868700000..1868700299` | 0/300 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |
| 1 | `1868800000..1868800299` | 0/300 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 51.7pp | 51.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 4.0t | 4.0t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.745x | 0.745x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.2pp | 99.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 99.2pp | 99.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.26 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.51 | 0.51 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 533.5 | 533.5 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.56x | 4.56x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |
