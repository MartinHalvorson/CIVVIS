# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 14:04 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 144 paired maps per arm (seeds `1868900000..1868900143`)
- **Baseline:** win 45.1% (65/144), alive t80 93.8%, alive t100 86.8%, cities lost t100 1.12, score ratio 0.205x, turn margin -21.6t, captures 0.01, t100 prod 75.0
- **Field v live games:** wars opened on us by t100 2.21 (live 1.97), at war by t45 0.46 (live 0.42), rivals met by t100 4.22 (live 3.72, **off**), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.87 (live 0.67), turn of a rival's Science win 167.96 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- **Shared-baseline butterfly-bias check:** clean (Block 0: 3 better / 4 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.571` · **Inversions:** 1 (`trade-district-follows-the-campus`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `trade-route-network` | #234 · off · +0.17% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | -0.01 (z=-1.00) | +0.000x (z=+0.57) | +0.78 | AGREE (leaning) |
| 2 | `commercial-hub-in-the-strategic-queue` | #523 · off · -0.03% | -1.4pp (z=-0.82) | +0.0pp (z=+0.00) | -0.03 (z=-0.89) | +0.003x (z=+0.79) | +0.22 | unresolved |
| 3 | `gold-buys-the-backlog-builder` | #172 · **on** · +0.23% | +1.4pp (z=+1.00) | -0.7pp (z=-1.00) | -0.01 (z=-0.17) | +0.002x (z=+0.62) | +0.20 | unresolved |
| 4 | `gold-buys-the-idle-trader` | #20 · **on** · +0.78% | +4.2pp (z=+1.51) | -2.8pp (z=-1.64) | +0.01 (z=+0.12) | +0.006x (z=+0.98) | +0.18 | unresolved |
| 5 | `early-route-feeds-production` | #45 · **on** · +0.48% | +1.4pp (z=+0.43) | -1.4pp (z=-1.00) | +0.10 (z=+1.60) | +0.009x (z=+1.33) | -0.21 | unresolved |
| 6 | `trader-fills-the-idle-route` | #11 · **on** · +1.24% | -5.6pp (z=-1.38) | +2.8pp (z=+1.64) | +0.08 (z=+1.21) | -0.001x (z=-0.20) | -0.29 | unresolved |
| 7 | `trade-district-follows-the-campus` | #215 · **on** · +0.18% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.03 (z=+1.64) | -0.001x (z=-0.72) | -1.18 | **INVERSION (leaning)** |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `trade-route-network` (leans-helps · AGREE (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 45.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 86.8pp | 86.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.12 | 1.12 | -0.01 [-0.02, +0.00] (z=-1.00) | 81.6% |
| Score ratio Δ | 0.205x | 0.205x | +0.000x [-0.000, +0.001] (z=+0.57) | 73.2% |
| Alive t80 Δ | 93.8pp | 93.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -21.6t | -21.5t | -0.1t [-0.3, +0.0] (z=-1.20) | 6.9% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 75.0 | 74.9 | +0.1 [+0.0, +0.2] (z=+1.00) | 80.9% |
| K/D Δ | 1.91x | 1.91x | +0.01x [-0.00, +0.02] (z=+0.83) | 77.8% |

### `commercial-hub-in-the-strategic-queue` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 46.5pp | -1.4pp [-4.9, +2.1] (z=-0.82) | 21.0% |
| Alive t100 Δ | 86.8pp | 86.8pp | +0.0pp [-2.1, +2.1] (z=+0.00) | 50.9% |
| Cities lost t100 Δ | 1.12 | 1.15 | -0.03 [-0.09, +0.03] (z=-0.89) | 81.1% |
| Score ratio Δ | 0.205x | 0.201x | +0.003x [-0.004, +0.011] (z=+0.79) | 79.1% |
| Alive t80 Δ | 93.8pp | 93.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -21.6t | -19.4t | -2.2t [-8.8, +3.8] (z=-0.69) | 23.5% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 75.0 | 74.2 | +0.8 [-0.1, +2.0] (z=+1.58) | 95.5% |
| K/D Δ | 1.91x | 1.84x | +0.08x [-0.06, +0.25] (z=+0.94) | 82.8% |

### `gold-buys-the-backlog-builder` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 43.8pp | +1.4pp [-1.4, +4.2] (z=+1.00) | 84.8% |
| Alive t100 Δ | 86.8pp | 87.5pp | -0.7pp [-2.1, +0.0] (z=-1.00) | 18.9% |
| Cities lost t100 Δ | 1.12 | 1.12 | -0.01 [-0.08, +0.08] (z=-0.17) | 60.7% |
| Score ratio Δ | 0.205x | 0.203x | +0.002x [-0.004, +0.008] (z=+0.62) | 71.8% |
| Alive t80 Δ | 93.8pp | 93.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -21.6t | -24.1t | +2.5t [-2.7, +8.3] (z=+0.90) | 81.8% |
| Cities taken Δ | 0.01 | 0.00 | +0.01 [+0.00, +0.02] (z=+1.00) | 81.8% |
| t100 Prod Δ | 75.0 | 75.1 | -0.1 [-1.6, +1.6] (z=-0.10) | 46.8% |
| K/D Δ | 1.91x | 1.95x | -0.04x [-0.21, +0.11] (z=-0.42) | 34.5% |

### `gold-buys-the-idle-trader` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 41.0pp | +4.2pp [-1.4, +9.7] (z=+1.51) | 93.5% |
| Alive t100 Δ | 86.8pp | 89.6pp | -2.8pp [-6.2, +0.0] (z=-1.64) | 3.6% |
| Cities lost t100 Δ | 1.12 | 1.11 | +0.01 [-0.10, +0.13] (z=+0.12) | 45.7% |
| Score ratio Δ | 0.205x | 0.198x | +0.006x [-0.006, +0.018] (z=+0.98) | 83.0% |
| Alive t80 Δ | 93.8pp | 94.4pp | -0.7pp [-2.1, +0.0] (z=-1.00) | 18.4% |
| Turn margin Δ | -21.6t | -29.0t | +7.4t [-3.3, +18.0] (z=+1.33) | 90.5% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.02, +0.02] (z=+0.00) | 50.6% |
| t100 Prod Δ | 75.0 | 75.6 | -0.6 [-4.5, +3.3] (z=-0.31) | 38.0% |
| K/D Δ | 1.91x | 1.81x | +0.11x [-0.19, +0.43] (z=+0.67) | 74.7% |

### `early-route-feeds-production` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 43.8pp | +1.4pp [-4.9, +7.6] (z=+0.43) | 65.8% |
| Alive t100 Δ | 86.8pp | 88.2pp | -1.4pp [-4.2, +1.4] (z=-1.00) | 16.6% |
| Cities lost t100 Δ | 1.12 | 1.01 | +0.10 [-0.02, +0.24] (z=+1.60) | 4.9% |
| Score ratio Δ | 0.205x | 0.195x | +0.009x [-0.004, +0.023] (z=+1.33) | 91.2% |
| Alive t80 Δ | 93.8pp | 93.1pp | +0.7pp [+0.0, +2.1] (z=+1.00) | 81.5% |
| Turn margin Δ | -21.6t | -23.7t | +2.2t [-10.4, +14.9] (z=+0.34) | 63.6% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.02, +0.02] (z=+0.00) | 50.4% |
| t100 Prod Δ | 75.0 | 73.2 | +1.9 [-2.0, +5.9] (z=+0.91) | 82.5% |
| K/D Δ | 1.91x | 1.61x | +0.30x [+0.01, +0.65] (z=+1.84) | 97.9% |

### `trader-fills-the-idle-route` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 50.7pp | -5.6pp [-13.9, +2.1] (z=-1.38) | 8.6% |
| Alive t100 Δ | 86.8pp | 84.0pp | +2.8pp [+0.0, +6.2] (z=+1.64) | 96.0% |
| Cities lost t100 Δ | 1.12 | 1.03 | +0.08 [-0.04, +0.22] (z=+1.21) | 10.0% |
| Score ratio Δ | 0.205x | 0.206x | -0.001x [-0.015, +0.012] (z=-0.20) | 42.1% |
| Alive t80 Δ | 93.8pp | 93.1pp | +0.7pp [-1.4, +3.5] (z=+0.58) | 72.2% |
| Turn margin Δ | -21.6t | -13.1t | -8.5t [-23.9, +8.0] (z=-1.07) | 15.0% |
| Cities taken Δ | 0.01 | 0.01 | -0.01 [-0.02, +0.00] (z=-1.00) | 18.6% |
| t100 Prod Δ | 75.0 | 75.5 | -0.4 [-4.6, +3.3] (z=-0.22) | 40.2% |
| K/D Δ | 1.91x | 1.84x | +0.07x [-0.30, +0.43] (z=+0.37) | 64.0% |

### `trade-district-follows-the-campus` (leans-hurts · INVERSION (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.1pp | 45.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 86.8pp | 86.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.12 | 1.09 | +0.03 [+0.00, +0.06] (z=+1.64) | 2.4% |
| Score ratio Δ | 0.205x | 0.206x | -0.001x [-0.003, +0.002] (z=-0.72) | 23.1% |
| Alive t80 Δ | 93.8pp | 93.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -21.6t | -21.2t | -0.4t [-1.0, +0.0] (z=-1.45) | 3.5% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 75.0 | 75.3 | -0.3 [-1.2, +0.5] (z=-0.62) | 28.2% |
| K/D Δ | 1.91x | 1.91x | +0.00x [-0.03, +0.04] (z=+0.20) | 55.0% |
