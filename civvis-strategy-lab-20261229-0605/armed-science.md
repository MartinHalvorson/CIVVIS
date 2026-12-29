# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 16:58 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 800 paired maps per arm across 2 independent blocks (400/block; seeds `1870200000..1870200399`, `1870300000..1870300399`)
- **Pooled baseline (2 independent blocks):** win 50.2% (402/800), alive t80 99.5%, alive t100 99.2%, cities lost t100 0.26, score ratio 0.744x, turn margin +1.7t, captures 0.49, t100 prod 535.4
  - **Block 0 baseline** (seeds `1870200000..1870200399`, n=400): win 49.0% (196/400), alive t80 99.5%, alive t100 99.2%, cities lost t100 0.24, score ratio 0.725x, turn margin -1.0t, t100 prod 524.2
  - **Block 1 baseline** (seeds `1870300000..1870300399`, n=400): win 51.5% (206/400), alive t80 99.5%, alive t100 99.2%, cities lost t100 0.27, score ratio 0.762x, turn margin +4.3t, t100 prod 546.6
- **Shared-baseline butterfly-bias check:** clean (Block 0: 0 better / 0 worse vs baseline, Block 1: 0 better / 0 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `outgunned-seat-opens-armed` | #272 · off · +0.14% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | B0:+0.00 / B1:+0.00 | inert | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `outgunned-seat-opens-armed` (flat · unresolved)

Per-block confirmation (`inert`, sign_consistent=False, changed_pairs=0/800):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1870200000..1870200399` | 0/400 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |
| 1 | `1870300000..1870300399` | 0/400 | +0.00 | -0.00 | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.2pp | 50.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 1.7t | 1.7t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.744x | 0.744x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.2pp | 99.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 99.5pp | 99.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.26 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.49 | 0.49 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 535.4 | 535.4 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.65x | 4.65x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |
