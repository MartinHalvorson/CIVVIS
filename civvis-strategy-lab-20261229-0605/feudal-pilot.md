# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 06:44 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `765837a48434` · genes sha `8191f41380df` · binary sha `8bd0154b5951`
- **Sample:** 32 paired maps per arm (seeds `1862925000..1862925031`)
- **Baseline:** win 40.6% (13/32), alive t80 96.9%, alive t100 93.8%, cities lost t100 0.47, score ratio 0.684x, turn margin -20.6t, captures 0.19, t100 prod 484.0

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `science-feudalism-for-builders` | — | +3.1pp (z=+0.57) | +5.7t (z=+0.67) | +0.012x (z=+0.42) | +0.0pp (z=+0.00) | +0.56 | no-prince-ref |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-feudalism-for-builders` (flat · no-prince-ref)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.8pp | 40.6pp | +3.1pp [-6.2, +12.5] (z=+0.57) | 70.8% |
| Turn margin Δ | -14.8t | -20.6t | +5.7t [-10.3, +21.7] (z=+0.67) | 77.2% |
| Score ratio Δ | 0.696x | 0.684x | +0.012x [-0.044, +0.066] (z=+0.42) | 66.6% |
| Alive t100 Δ | 93.8pp | 93.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 96.9pp | 96.9pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.38 | 0.47 | -0.09 [-0.22, +0.00] (z=-1.79) | 97.7% |
| Cities taken Δ | 0.44 | 0.19 | +0.25 [-0.06, +0.72] (z=+1.24) | 92.8% |
| t100 Prod Δ | 503.5 | 484.0 | +19.4 [-12.3, +47.9] (z=+1.21) | 88.0% |
| K/D Δ | 4.43x | 3.33x | +1.10x [+0.07, +2.46] (z=+1.65) | 99.0% |
