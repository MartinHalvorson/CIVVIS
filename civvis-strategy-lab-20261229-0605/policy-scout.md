# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 09:58 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 120 paired maps per arm (seeds `1864000000..1864000119`)
- **Baseline:** win 54.2% (65/120), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.16, score ratio 0.787x, turn margin +11.0t, captures 0.52, t100 prod 572.2
- **Shared-baseline butterfly-bias check:** clean (Block 0: 3 better / 3 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.286` · **Inversions:** 1 (`medina-yields-to-the-amenities`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `medina-yields-to-the-amenities` | #838 · off · -0.45% | +0.8pp (z=+0.58) | +1.7t (z=+0.64) | +0.011x (z=+2.94) | +0.0pp (z=+0.00) | +1.39 | **INVERSION (strong)** |
| 2 | `builders-improve-the-worked-for-production` | #92 · **on** · +0.34% | +1.7pp (z=+0.63) | +2.7t (z=+0.56) | +0.005x (z=+0.87) | +0.0pp (z=+0.00) | +0.69 | unresolved |
| 3 | `expansion-hall-district` | #598 · **on** · -0.08% | +0.0pp (z=+0.00) | -0.2t (z=-0.65) | +0.004x (z=+0.84) | +0.0pp (z=+0.00) | +0.09 | unresolved |
| 4 | `retainers-prices-the-coming-garrisons` | #417 · **on** · +0.03% | +0.0pp (z=+0.00) | +0.1t (z=+0.04) | +0.000x (z=+0.08) | +0.0pp (z=+0.00) | +0.04 | unresolved |
| 5 | `science-ladder-takes-the-merchant-republic` | #823 · off · -0.37% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 6 | `colonization-earns-its-slot-2` | #573 · off · -0.06% | +0.0pp (z=+0.00) | +0.4t (z=+0.11) | -0.005x (z=-0.48) | +0.0pp (z=+0.00) | -0.12 | unresolved |
| 7 | `retainers-leads-an-amenity-crisis` | #311 · **on** · +0.11% | +0.8pp (z=+0.38) | +1.0t (z=+0.28) | -0.013x (z=-1.59) | +0.0pp (z=+0.00) | -0.31 | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `medina-yields-to-the-amenities` (helps · INVERSION (strong))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 55.0pp | 54.2pp | +0.8pp [-1.7, +3.3] (z=+0.58) | 71.3% |
| Turn margin Δ | 12.7t | 11.0t | +1.7t [-3.0, +7.4] (z=+0.64) | 74.5% |
| Score ratio Δ | 0.798x | 0.787x | +0.011x [+0.004, +0.019] (z=+2.94) | 100.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.16 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.58 | 0.52 | +0.07 [+0.00, +0.15] (z=+1.72) | 96.6% |
| t100 Prod Δ | 572.3 | 572.2 | +0.1 [-1.1, +1.4] (z=+0.14) | 53.0% |
| K/D Δ | 4.64x | 4.69x | -0.05x [-0.19, +0.08] (z=-0.71) | 23.7% |

### `builders-improve-the-worked-for-production` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 52.5pp | +1.7pp [-3.3, +6.7] (z=+0.63) | 72.4% |
| Turn margin Δ | 11.0t | 8.4t | +2.7t [-6.5, +11.6] (z=+0.56) | 69.5% |
| Score ratio Δ | 0.787x | 0.782x | +0.005x [-0.006, +0.016] (z=+0.87) | 80.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.16 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.52 | 0.56 | -0.04 [-0.16, +0.07] (z=-0.70) | 25.1% |
| t100 Prod Δ | 572.2 | 571.0 | +1.2 [-0.4, +3.2] (z=+1.37) | 92.5% |
| K/D Δ | 4.69x | 4.65x | +0.04x [-0.15, +0.25] (z=+0.41) | 64.8% |

### `expansion-hall-district` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 54.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 11.0t | 11.2t | -0.2t [-0.7, +0.3] (z=-0.65) | 25.9% |
| Score ratio Δ | 0.787x | 0.783x | +0.004x [-0.003, +0.013] (z=+0.84) | 77.6% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.13 | +0.03 [+0.00, +0.07] (z=+1.00) | 18.2% |
| Cities taken Δ | 0.52 | 0.51 | +0.01 [+0.00, +0.03] (z=+1.00) | 82.2% |
| t100 Prod Δ | 572.2 | 571.5 | +0.7 [-5.1, +7.4] (z=+0.22) | 59.1% |
| K/D Δ | 4.69x | 4.77x | -0.08x [-0.17, -0.00] (z=-1.74) | 2.3% |

### `retainers-prices-the-coming-garrisons` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 54.2pp | +0.0pp [-2.5, +2.5] (z=+0.00) | 49.6% |
| Turn margin Δ | 11.0t | 10.9t | +0.1t [-4.7, +4.8] (z=+0.04) | 56.0% |
| Score ratio Δ | 0.787x | 0.787x | +0.000x [-0.011, +0.010] (z=+0.08) | 53.2% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.16 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.52 | 0.58 | -0.07 [-0.17, +0.01] (z=-1.52) | 5.0% |
| t100 Prod Δ | 572.2 | 572.9 | -0.7 [-5.0, +3.2] (z=-0.35) | 36.5% |
| K/D Δ | 4.69x | 4.76x | -0.07x [-0.25, +0.07] (z=-0.87) | 18.4% |

### `science-ladder-takes-the-merchant-republic` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 54.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 11.0t | 11.0t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.787x | 0.787x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.16 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.52 | 0.52 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 572.2 | 572.2 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.69x | 4.69x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `colonization-earns-its-slot-2` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 54.2pp | +0.0pp [-4.2, +4.2] (z=+0.00) | 50.2% |
| Turn margin Δ | 11.0t | 10.6t | +0.4t [-6.6, +7.3] (z=+0.11) | 54.7% |
| Score ratio Δ | 0.787x | 0.792x | -0.005x [-0.023, +0.013] (z=-0.48) | 31.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.17 | -0.02 [-0.07, +0.03] (z=-0.71) | 76.3% |
| Cities taken Δ | 0.52 | 0.42 | +0.09 [-0.03, +0.23] (z=+1.33) | 92.2% |
| t100 Prod Δ | 572.2 | 570.9 | +1.3 [-10.4, +13.8] (z=+0.21) | 59.6% |
| K/D Δ | 4.69x | 4.88x | -0.19x [-0.46, +0.04] (z=-1.49) | 5.2% |

### `retainers-leads-an-amenity-crisis` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 53.3pp | +0.8pp [-3.3, +5.0] (z=+0.38) | 63.4% |
| Turn margin Δ | 11.0t | 10.0t | +1.0t [-6.1, +8.4] (z=+0.28) | 59.2% |
| Score ratio Δ | 0.787x | 0.800x | -0.013x [-0.030, +0.001] (z=-1.59) | 4.2% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.16 | 0.12 | +0.04 [+0.00, +0.11] (z=+1.52) | 2.2% |
| Cities taken Δ | 0.52 | 0.39 | +0.12 [-0.01, +0.29] (z=+1.58) | 96.8% |
| t100 Prod Δ | 572.2 | 574.8 | -2.6 [-9.7, +4.5] (z=-0.69) | 24.1% |
| K/D Δ | 4.69x | 4.59x | +0.10x [-0.08, +0.29] (z=+1.05) | 85.4% |
