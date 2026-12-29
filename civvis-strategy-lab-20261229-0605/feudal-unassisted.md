# Deity Graded Gene Screen — `rhai-5-science-unassisted`

- **Date (UTC):** 2026-12-29 06:50 UTC
- **Mode:** `paired`
- **Profile:** RHAI 5 Science, no seat handicap bonus
- **Calibration note:** Sensitivity check on the same settings as the calibrated Science screen with the seat bonus removed.
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `765837a48434` · genes sha `8191f41380df` · binary sha `8bd0154b5951`
- **Sample:** 32 paired maps per arm (seeds `1862925000..1862925031`)
- **Baseline:** win 0.0% (0/32), alive t80 87.5%, alive t100 84.4%, cities lost t100 1.12, score ratio 0.176x, turn margin -111.5t, captures 0.00, t100 prod 89.5

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `science-feudalism-for-builders` | — | +0.0pp (z=+0.00) | +0.8t (z=+0.49) | -0.019x (z=-1.10) | +0.0pp (z=+0.00) | -0.30 | no-prince-ref |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-feudalism-for-builders` (flat · no-prince-ref)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 0.0pp | 0.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -110.7t | -111.5t | +0.8t [-2.2, +4.1] (z=+0.49) | 69.2% |
| Score ratio Δ | 0.157x | 0.176x | -0.019x [-0.053, +0.011] (z=-1.10) | 12.0% |
| Alive t100 Δ | 84.4pp | 84.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 87.5pp | 87.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.19 | 1.12 | +0.06 [-0.16, +0.28] (z=+0.57) | 27.6% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 82.1 | 89.5 | -7.4 [-18.1, +0.6] (z=-1.49) | 4.0% |
| K/D Δ | 1.29x | 1.43x | -0.13x [-0.38, +0.10] (z=-1.08) | 13.7% |
