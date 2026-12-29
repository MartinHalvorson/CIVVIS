# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 07:13 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 72 paired maps per arm (seeds `1862905000..1862905071`)
- **Baseline:** win 52.8% (38/72), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.24, score ratio 0.805x, turn margin +7.8t, captures 0.42, t100 prod 564.5
- **Shared-baseline butterfly-bias check:** clean (Block 0: 2 better / 5 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.429` · **Inversions:** 1 (`trade-growth-to-district`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `trade-growth-to-district` | #665 · **on** · -0.14% | +2.8pp (z=+1.42) | +5.3t (z=+1.43) | +0.003x (z=+0.29) | +0.0pp (z=+0.00) | +1.05 | **INVERSION (leaning)** |
| 2 | `magnus-follows-settlers` | #100 · **on** · +0.33% | +1.4pp (z=+1.00) | +2.6t (z=+1.00) | +0.003x (z=+1.00) | +0.0pp (z=+0.00) | +1.00 | AGREE (leaning) |
| 3 | `trade-district-before-the-library` | #171 · **on** · +0.23% | +0.0pp (z=+0.00) | +0.1t (z=+0.05) | +0.003x (z=+0.68) | +0.0pp (z=+0.00) | +0.24 | unresolved |
| 4 | `builder-charge-window` | #357 · off · +0.07% | +0.0pp (z=+0.00) | +1.6t (z=+0.56) | -0.004x (z=-0.33) | +0.0pp (z=+0.00) | +0.08 | unresolved |
| 5 | `prod-tiles-call-the-builders` | #208 · off · +0.19% | +2.8pp (z=+0.70) | +4.3t (z=+0.60) | -0.025x (z=-1.19) | +0.0pp (z=+0.00) | +0.04 | unresolved |
| 6 | `gold-buys-the-opening-builder` | #406 · off · +0.04% | -4.2pp (z=-0.90) | -7.5t (z=-0.90) | -0.004x (z=-0.16) | +0.0pp (z=+0.00) | -0.65 | unresolved |
| 7 | `science-campus-and-library-pass-the-claims` | #785 · off · -0.28% | -4.2pp (z=-0.90) | -7.6t (z=-0.91) | -0.092x (z=-3.31) | +0.0pp (z=+0.00) | -1.71 | AGREE (strong) |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `trade-growth-to-district` (leans-helps · INVERSION (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.8pp | 50.0pp | +2.8pp [+0.0, +6.9] (z=+1.42) | 93.3% |
| Turn margin Δ | 7.8t | 2.5t | +5.3t [-0.4, +13.3] (z=+1.43) | 93.9% |
| Score ratio Δ | 0.805x | 0.802x | +0.003x [-0.017, +0.023] (z=+0.29) | 62.4% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.24 | 0.24 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.42 | 0.46 | -0.04 [-0.31, +0.22] (z=-0.31) | 36.1% |
| t100 Prod Δ | 564.5 | 574.6 | -10.2 [-17.5, -3.9] (z=-2.82) | 0.1% |
| K/D Δ | 4.84x | 4.98x | -0.14x [-0.43, +0.14] (z=-0.98) | 15.5% |

### `magnus-follows-settlers` (leans-helps · AGREE (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.8pp | 51.4pp | +1.4pp [+0.0, +4.2] (z=+1.00) | 82.0% |
| Turn margin Δ | 7.8t | 5.2t | +2.6t [+0.0, +7.8] (z=+1.00) | 80.7% |
| Score ratio Δ | 0.805x | 0.801x | +0.003x [+0.000, +0.010] (z=+1.00) | 81.5% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.24 | 0.24 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.42 | 0.42 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 564.5 | 566.2 | -1.7 [-5.2, +0.0] (z=-1.00) | 18.4% |
| K/D Δ | 4.84x | 4.84x | +0.01x [+0.00, +0.02] (z=+1.00) | 81.2% |

### `trade-district-before-the-library` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.8pp | 52.8pp | +0.0pp [-4.2, +4.2] (z=+0.00) | 48.9% |
| Turn margin Δ | 7.8t | 7.6t | +0.1t [-5.6, +6.5] (z=+0.05) | 51.1% |
| Score ratio Δ | 0.805x | 0.801x | +0.003x [-0.004, +0.014] (z=+0.68) | 71.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.24 | 0.25 | -0.01 [-0.04, +0.00] (z=-1.00) | 80.5% |
| Cities taken Δ | 0.42 | 0.43 | -0.01 [-0.04, +0.00] (z=-1.00) | 17.8% |
| t100 Prod Δ | 564.5 | 565.2 | -0.8 [-13.3, +12.0] (z=-0.12) | 45.8% |
| K/D Δ | 4.84x | 5.11x | -0.27x [-0.66, -0.01] (z=-1.57) | 1.8% |

### `builder-charge-window` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.8pp | 52.8pp | +0.0pp [-4.2, +4.2] (z=+0.00) | 49.6% |
| Turn margin Δ | 9.4t | 7.8t | +1.6t [-4.6, +7.0] (z=+0.56) | 73.3% |
| Score ratio Δ | 0.801x | 0.805x | -0.004x [-0.028, +0.020] (z=-0.33) | 38.7% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.19 | 0.24 | -0.04 [-0.12, +0.00] (z=-1.00) | 81.9% |
| Cities taken Δ | 0.40 | 0.42 | -0.01 [-0.26, +0.22] (z=-0.11) | 46.8% |
| t100 Prod Δ | 567.2 | 564.5 | +2.7 [-10.5, +15.9] (z=+0.41) | 65.2% |
| K/D Δ | 5.10x | 4.84x | +0.26x [-0.73, +1.40] (z=+0.46) | 64.8% |

### `prod-tiles-call-the-builders` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 55.6pp | 52.8pp | +2.8pp [-4.2, +11.1] (z=+0.70) | 76.0% |
| Turn margin Δ | 12.1t | 7.8t | +4.3t [-9.6, +19.3] (z=+0.60) | 73.8% |
| Score ratio Δ | 0.780x | 0.805x | -0.025x [-0.066, +0.013] (z=-1.19) | 10.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.38 | 0.24 | +0.14 [+0.01, +0.31] (z=+1.93) | 1.1% |
| Cities taken Δ | 0.32 | 0.42 | -0.10 [-0.40, +0.15] (z=-0.69) | 25.9% |
| t100 Prod Δ | 562.3 | 564.5 | -2.1 [-33.6, +31.4] (z=-0.13) | 46.4% |
| K/D Δ | 4.62x | 4.84x | -0.22x [-1.13, +0.61] (z=-0.51) | 30.1% |

### `gold-buys-the-opening-builder` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 48.6pp | 52.8pp | -4.2pp [-13.9, +5.6] (z=-0.90) | 17.1% |
| Turn margin Δ | 0.3t | 7.8t | -7.5t [-23.3, +8.8] (z=-0.90) | 19.2% |
| Score ratio Δ | 0.801x | 0.805x | -0.004x [-0.050, +0.042] (z=-0.16) | 43.7% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.26 | 0.24 | +0.03 [-0.11, +0.15] (z=+0.41) | 34.2% |
| Cities taken Δ | 0.46 | 0.42 | +0.04 [-0.31, +0.40] (z=+0.23) | 59.3% |
| t100 Prod Δ | 566.7 | 564.5 | +2.3 [-33.6, +37.7] (z=+0.12) | 53.6% |
| K/D Δ | 4.22x | 4.84x | -0.62x [-1.36, +0.05] (z=-1.73) | 3.7% |

### `science-campus-and-library-pass-the-claims` (hurts · AGREE (strong))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 48.6pp | 52.8pp | -4.2pp [-13.9, +4.2] (z=-0.90) | 18.2% |
| Turn margin Δ | 0.1t | 7.8t | -7.6t [-23.5, +8.4] (z=-0.91) | 18.8% |
| Score ratio Δ | 0.713x | 0.805x | -0.092x [-0.144, -0.037] (z=-3.31) | 0.1% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.24 | +0.10 [-0.07, +0.28] (z=+1.09) | 13.3% |
| Cities taken Δ | 0.44 | 0.42 | +0.03 [-0.33, +0.38] (z=+0.16) | 56.6% |
| t100 Prod Δ | 508.8 | 564.5 | -55.7 [-92.6, -15.8] (z=-2.80) | 0.2% |
| K/D Δ | 5.20x | 4.84x | +0.36x [-0.57, +1.29] (z=+0.74) | 77.3% |
