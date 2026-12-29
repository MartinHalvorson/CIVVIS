# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 07:13 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 96 paired maps per arm (seeds `1862915000..1862915095`)
- **Baseline:** win 56.2% (54/96), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.31, score ratio 0.776x, turn margin +15.8t, captures 0.34, t100 prod 540.5
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Block 0: 5/6 (83%) active arms shifted worse-than-baseline (mean arm−base comp_z=-0.66, p=0.219; possible lucky shared baseline)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.143` · **Inversions:** 1 (`science-seat-monuments`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `science-seat-monuments` | #542 · off · -0.04% | +12.5pp (z=+2.52) | +24.8t (z=+2.68) | -0.013x (z=-0.53) | +1.0pp (z=+1.00) | +1.42 | **INVERSION (strong)** |
| 2 | `science-seat-campus-before-the-settler` | #837 · off · -0.43% | +3.1pp (z=+1.00) | +5.9t (z=+1.04) | -0.008x (z=-0.56) | +0.0pp (z=+0.00) | +0.49 | unresolved |
| 3 | `science-specializes-earlier` | #88 · **on** · +0.35% | +2.1pp (z=+0.63) | +5.0t (z=+0.87) | -0.010x (z=-1.14) | +0.0pp (z=+0.00) | +0.12 | unresolved |
| 4 | `science-seat-appoints-pingala-first` | #382 · off · +0.05% | -2.1pp (z=-0.42) | -5.1t (z=-0.58) | +0.023x (z=+1.08) | +0.0pp (z=+0.00) | +0.03 | unresolved |
| 5 | `science-road-builds-its-eurekas` | #458 · **on** · +0.01% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 6 | `science-seat-writes-first` | #623 · off · -0.11% | -4.2pp (z=-1.07) | -8.7t (z=-1.16) | +0.007x (z=+0.40) | -1.0pp (z=-1.00) | -0.71 | unresolved |
| 7 | `science-road-earns-its-eurekas` | #650 · off · -0.13% | +0.0pp (z=+0.00) | -0.1t (z=-0.88) | -0.007x (z=-1.59) | +0.0pp (z=+0.00) | -1.24 | AGREE (leaning) |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-seat-monuments` (helps · INVERSION (strong))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.2pp | 43.8pp | +12.5pp [+2.1, +22.9] (z=+2.52) | 99.1% |
| Turn margin Δ | 15.8t | -9.0t | +24.8t [+7.6, +42.9] (z=+2.68) | 99.8% |
| Score ratio Δ | 0.776x | 0.789x | -0.013x [-0.059, +0.036] (z=-0.53) | 29.4% |
| Alive t100 Δ | 100.0pp | 99.0pp | +1.0pp [+0.0, +3.1] (z=+1.00) | 81.2% |
| Alive t80 Δ | 100.0pp | 99.0pp | +1.0pp [+0.0, +4.2] (z=+1.00) | 82.4% |
| Cities lost t100 Δ | 0.31 | 0.26 | +0.05 [-0.09, +0.23] (z=+0.63) | 27.7% |
| Cities taken Δ | 0.34 | 0.39 | -0.04 [-0.26, +0.19] (z=-0.35) | 35.6% |
| t100 Prod Δ | 540.5 | 516.4 | +24.1 [-5.1, +55.7] (z=+1.56) | 94.2% |
| K/D Δ | 4.84x | 4.85x | -0.01x [-1.07, +0.85] (z=-0.03) | 49.0% |

### `science-seat-campus-before-the-settler` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.2pp | 53.1pp | +3.1pp [-3.1, +9.4] (z=+1.00) | 82.7% |
| Turn margin Δ | 15.8t | 9.8t | +5.9t [-4.6, +17.2] (z=+1.04) | 86.0% |
| Score ratio Δ | 0.776x | 0.784x | -0.008x [-0.033, +0.020] (z=-0.56) | 28.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.31 | 0.28 | +0.03 [-0.06, +0.12] (z=+0.65) | 26.6% |
| Cities taken Δ | 0.34 | 0.28 | +0.06 [-0.05, +0.18] (z=+1.06) | 86.4% |
| t100 Prod Δ | 540.5 | 534.9 | +5.6 [-12.8, +24.1] (z=+0.62) | 74.0% |
| K/D Δ | 4.84x | 4.64x | +0.20x [-0.13, +0.54] (z=+1.17) | 87.7% |

### `science-specializes-earlier` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.2pp | 54.2pp | +2.1pp [-4.2, +8.4] (z=+0.63) | 74.7% |
| Turn margin Δ | 15.8t | 10.8t | +5.0t [-5.8, +16.7] (z=+0.87) | 81.6% |
| Score ratio Δ | 0.776x | 0.786x | -0.010x [-0.025, +0.007] (z=-1.14) | 13.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.31 | 0.31 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.34 | 0.39 | -0.04 [-0.22, +0.12] (z=-0.48) | 33.0% |
| t100 Prod Δ | 540.5 | 541.3 | -0.8 [-4.1, +3.0] (z=-0.44) | 31.3% |
| K/D Δ | 4.84x | 4.56x | +0.27x [-0.01, +0.60] (z=+1.74) | 96.9% |

### `science-seat-appoints-pingala-first` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 54.2pp | 56.2pp | -2.1pp [-11.5, +7.3] (z=-0.42) | 33.4% |
| Turn margin Δ | 10.7t | 15.8t | -5.1t [-21.5, +11.8] (z=-0.58) | 28.5% |
| Score ratio Δ | 0.799x | 0.776x | +0.023x [-0.017, +0.066] (z=+1.08) | 85.9% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.24 | 0.31 | -0.07 [-0.23, +0.05] (z=-0.98) | 85.9% |
| Cities taken Δ | 0.35 | 0.34 | +0.01 [-0.21, +0.24] (z=+0.09) | 54.9% |
| t100 Prod Δ | 556.9 | 540.5 | +16.3 [-6.9, +40.3] (z=+1.37) | 91.6% |
| K/D Δ | 5.36x | 4.84x | +0.52x [-0.46, +1.69] (z=+0.94) | 82.7% |

### `science-road-builds-its-eurekas` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.2pp | 56.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 15.8t | 15.8t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.776x | 0.776x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.31 | 0.31 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.34 | 0.34 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 540.5 | 540.5 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.84x | 4.84x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `science-seat-writes-first` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.1pp | 56.2pp | -4.2pp [-11.5, +3.1] (z=-1.07) | 15.3% |
| Turn margin Δ | 7.1t | 15.8t | -8.7t [-23.2, +5.4] (z=-1.16) | 13.0% |
| Score ratio Δ | 0.783x | 0.776x | +0.007x [-0.025, +0.038] (z=+0.40) | 65.6% |
| Alive t100 Δ | 99.0pp | 100.0pp | -1.0pp [-3.1, +0.0] (z=-1.00) | 18.8% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.25 | 0.31 | -0.06 [-0.21, +0.06] (z=-0.93) | 83.2% |
| Cities taken Δ | 0.28 | 0.34 | -0.06 [-0.28, +0.15] (z=-0.57) | 26.5% |
| t100 Prod Δ | 537.7 | 540.5 | -2.8 [-22.2, +17.5] (z=-0.27) | 39.9% |
| K/D Δ | 4.50x | 4.84x | -0.34x [-0.89, +0.25] (z=-1.12) | 12.7% |

### `science-road-earns-its-eurekas` (leans-hurts · AGREE (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 56.2pp | 56.2pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 15.7t | 15.8t | -0.1t [-0.3, +0.1] (z=-0.88) | 19.0% |
| Score ratio Δ | 0.769x | 0.776x | -0.007x [-0.017, -0.001] (z=-1.59) | 0.9% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.31 | 0.31 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.36 | 0.34 | +0.02 [-0.03, +0.09] (z=+0.63) | 68.0% |
| t100 Prod Δ | 540.2 | 540.5 | -0.3 [-1.6, +0.7] (z=-0.59) | 27.4% |
| K/D Δ | 4.83x | 4.84x | -0.01x [-0.17, +0.16] (z=-0.06) | 51.2% |
