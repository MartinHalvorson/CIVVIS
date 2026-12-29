# Deity Graded Gene Screen — `rhai-5-science-unassisted`

- **Date (UTC):** 2026-12-29 07:08 UTC
- **Mode:** `paired`
- **Profile:** RHAI 5 Science, no seat handicap bonus
- **Calibration note:** Sensitivity check on the same settings as the calibrated Science screen with the seat bonus removed.
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `4b77889435a4`
- **Sample:** 32 paired maps per arm (seeds `1862920000..1862920031`)
- **Baseline:** win 3.1% (1/32), alive t80 90.6%, alive t100 87.5%, cities lost t100 0.97, score ratio 0.164x, turn margin -93.8t, captures 0.00, t100 prod 83.6
- **Shared-baseline butterfly-bias check:** clean (Block 0: 2 better / 2 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.800` · **Inversions:** 0 (none)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `early-route-feeds-production` | #45 · **on** · +0.48% | +3.1pp (z=+1.00) | +2.3t (z=+0.42) | +0.016x (z=+1.04) | -6.2pp (z=-1.44) | +0.26 | unresolved |
| 2 | `science-building-first` | #343 · off · +0.08% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 3 | `trade-district-before-the-library` | #171 · **on** · +0.23% | +0.0pp (z=+0.00) | +0.2t (z=+1.36) | -0.006x (z=-1.50) | +0.0pp (z=+0.00) | -0.07 | unresolved |
| 4 | `production-first-crews-repair-and-synergize` | #714 · off · -0.19% | -3.1pp (z=-1.00) | -7.5t (z=-1.27) | -0.017x (z=-0.94) | +3.1pp (z=+0.57) | -0.66 | unresolved |
| 5 | `industrial-zone-claims-the-producer-queue` | #532 · **on** · -0.04% | +0.0pp (z=+0.00) | -0.7t (z=-0.47) | -0.006x (z=-0.98) | +0.0pp (z=+0.00) | -0.72 | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `early-route-feeds-production` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 3.1pp | 0.0pp | +3.1pp [+0.0, +9.4] (z=+1.00) | 81.0% |
| Turn margin Δ | -93.8t | -96.1t | +2.3t [-7.0, +13.5] (z=+0.42) | 62.9% |
| Score ratio Δ | 0.164x | 0.148x | +0.016x [-0.015, +0.045] (z=+1.04) | 83.5% |
| Alive t100 Δ | 87.5pp | 93.8pp | -6.2pp [-15.6, +0.0] (z=-1.44) | 6.8% |
| Alive t80 Δ | 90.6pp | 93.8pp | -3.1pp [-9.4, +0.0] (z=-1.00) | 18.1% |
| Cities lost t100 Δ | 0.97 | 1.00 | -0.03 [-0.31, +0.25] (z=-0.21) | 58.0% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 83.6 | 86.1 | -2.5 [-13.7, +8.5] (z=-0.44) | 34.9% |
| K/D Δ | 1.25x | 1.20x | +0.05x [-0.19, +0.30] (z=+0.39) | 63.0% |

### `science-building-first` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 3.1pp | 3.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -93.8t | -93.8t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.164x | 0.164x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 87.5pp | 87.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 90.6pp | 90.6pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.97 | 0.97 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 83.6 | 83.6 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.25x | 1.25x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `trade-district-before-the-library` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 3.1pp | 3.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -93.8t | -94.0t | +0.2t [+0.0, +0.5] (z=+1.36) | 93.9% |
| Score ratio Δ | 0.164x | 0.169x | -0.006x [-0.014, +0.000] (z=-1.50) | 3.9% |
| Alive t100 Δ | 87.5pp | 87.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 90.6pp | 90.6pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.97 | 0.94 | +0.03 [+0.00, +0.09] (z=+1.00) | 17.8% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 83.6 | 85.5 | -1.8 [-6.0, +0.4] (z=-0.95) | 21.5% |
| K/D Δ | 1.25x | 1.30x | -0.06x [-0.15, +0.00] (z=-1.29) | 3.8% |

### `production-first-crews-repair-and-synergize` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 0.0pp | 3.1pp | -3.1pp [-9.4, +0.0] (z=-1.00) | 17.8% |
| Turn margin Δ | -101.3t | -93.8t | -7.5t [-19.1, +3.0] (z=-1.27) | 8.5% |
| Score ratio Δ | 0.147x | 0.164x | -0.017x [-0.052, +0.016] (z=-0.94) | 17.7% |
| Alive t100 Δ | 90.6pp | 87.5pp | +3.1pp [-6.2, +12.6] (z=+0.57) | 72.9% |
| Alive t80 Δ | 93.8pp | 90.6pp | +3.1pp [-6.2, +12.5] (z=+0.57) | 72.3% |
| Cities lost t100 Δ | 1.09 | 0.97 | +0.12 [-0.28, +0.56] (z=+0.55) | 28.6% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 77.9 | 83.6 | -5.8 [-17.9, +6.2] (z=-0.90) | 18.6% |
| K/D Δ | 1.11x | 1.25x | -0.14x [-0.39, +0.06] (z=-1.19) | 10.1% |

### `industrial-zone-claims-the-producer-queue` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 3.1pp | 3.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -93.8t | -93.2t | -0.7t [-3.4, +2.1] (z=-0.47) | 33.0% |
| Score ratio Δ | 0.164x | 0.169x | -0.006x [-0.017, +0.005] (z=-0.98) | 16.2% |
| Alive t100 Δ | 87.5pp | 87.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 90.6pp | 90.6pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.97 | 1.03 | -0.06 [-0.19, +0.00] (z=-1.00) | 81.4% |
| Cities taken Δ | 0.00 | 0.00 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 83.6 | 80.4 | +3.3 [-1.5, +9.6] (z=+1.13) | 88.6% |
| K/D Δ | 1.25x | 1.34x | -0.09x [-0.27, +0.02] (z=-1.12) | 9.4% |
