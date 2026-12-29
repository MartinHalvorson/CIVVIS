# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 11:35 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 144 paired maps per arm (seeds `1868300000..1868300143`)
- **Baseline:** win 46.5% (67/144), alive t80 94.4%, alive t100 88.9%, cities lost t100 0.88, score ratio 0.219x, turn margin -14.9t, captures 0.01, t100 prod 82.8
- **Field v live games:** wars opened on us by t100 2.09 (live 1.97), at war by t45 0.44 (live 0.42), rivals met by t100 4.10 (live 3.72), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.89 (live 0.67, **off**), turn of a rival's Science win 162.62 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- **Shared-baseline butterfly-bias check:** clean (Block 0: 4 better / 2 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.393` · **Inversions:** 1 (`frontier-walls-read-the-massing`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `frontier-walls-read-the-massing` | #768 · off · -0.26% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.001x (z=+0.88) | +0.88 | **INVERSION (leaning)** |
| 2 | `early-archers` | #546 · **on** · -0.05% | +1.4pp (z=+0.45) | +0.0pp (z=+0.00) | -0.08 (z=-1.10) | -0.001x (z=-0.08) | +0.37 | unresolved |
| 3 | `defenders-keep-the-city-in-reach` | #804 · off · -0.31% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | +0.00 | unresolved |
| 4 | `outgunned-seat-opens-armed` | #272 · off · +0.14% | +3.5pp (z=+0.73) | -2.8pp (z=-1.07) | -0.05 (z=-0.50) | -0.003x (z=-0.32) | -0.04 | unresolved |
| 5 | `parity-upgrades-before-it-buys-2` | #649 · **on** · -0.12% | +1.4pp (z=+0.63) | +0.0pp (z=+0.00) | +0.01 (z=+0.53) | -0.002x (z=-0.76) | -0.22 | unresolved |
| 6 | `capital-archers-before-the-surprise-2` | #674 · off · -0.15% | -3.5pp (z=-1.09) | +0.0pp (z=+0.00) | -0.06 (z=-0.71) | -0.004x (z=-0.67) | -0.26 | unresolved |
| 7 | `one-upgrade-lifts-every-city` | #472 · **on** · +0.00% | -2.8pp (z=-0.68) | -0.7pp (z=-0.33) | +0.05 (z=+0.60) | +0.004x (z=+0.47) | -0.29 | no-prince-ref |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `frontier-walls-read-the-massing` (leans-helps · INVERSION (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 46.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 88.9pp | 88.9pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.88 | 0.88 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.220x | 0.219x | +0.001x [-0.000, +0.002] (z=+0.88) | 66.0% |
| Alive t80 Δ | 94.4pp | 94.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -15.0t | -14.9t | -0.1t [-0.2, +0.0] (z=-1.00) | 18.4% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 82.8 | 82.8 | +0.0 [+0.0, +0.0] (z=+1.00) | 82.4% |
| K/D Δ | 2.12x | 2.11x | +0.00x [-0.00, +0.01] (z=+0.66) | 70.3% |

### `early-archers` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 45.1pp | +1.4pp [-4.9, +7.6] (z=+0.45) | 67.1% |
| Alive t100 Δ | 88.9pp | 88.9pp | +0.0pp [-3.5, +4.2] (z=+0.00) | 49.6% |
| Cities lost t100 Δ | 0.88 | 0.95 | -0.08 [-0.21, +0.06] (z=-1.10) | 85.7% |
| Score ratio Δ | 0.219x | 0.220x | -0.001x [-0.012, +0.011] (z=-0.08) | 48.1% |
| Alive t80 Δ | 94.4pp | 93.1pp | +1.4pp [-1.4, +4.2] (z=+1.00) | 84.5% |
| Turn margin Δ | -14.9t | -19.1t | +4.2t [-8.6, +16.9] (z=+0.65) | 73.6% |
| Cities taken Δ | 0.01 | 0.02 | -0.01 [-0.04, +0.01] (z=-1.00) | 16.1% |
| t100 Prod Δ | 82.8 | 83.7 | -0.9 [-5.8, +3.7] (z=-0.38) | 34.4% |
| K/D Δ | 2.11x | 1.97x | +0.15x [-0.01, +0.33] (z=+1.71) | 96.7% |

### `defenders-keep-the-city-in-reach` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 46.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 88.9pp | 88.9pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.88 | 0.88 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.219x | 0.219x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t80 Δ | 94.4pp | 94.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -14.9t | -14.9t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 82.8 | 82.8 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 2.11x | 2.11x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `outgunned-seat-opens-armed` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 43.1pp | +3.5pp [-5.6, +12.5] (z=+0.73) | 76.1% |
| Alive t100 Δ | 88.9pp | 91.7pp | -2.8pp [-8.3, +2.1] (z=-1.07) | 15.0% |
| Cities lost t100 Δ | 0.88 | 0.92 | -0.05 [-0.23, +0.15] (z=-0.50) | 68.0% |
| Score ratio Δ | 0.219x | 0.222x | -0.003x [-0.021, +0.016] (z=-0.32) | 38.0% |
| Alive t80 Δ | 94.4pp | 93.8pp | +0.7pp [-3.5, +4.9] (z=+0.33) | 63.2% |
| Turn margin Δ | -14.9t | -23.0t | +8.2t [-11.3, +26.9] (z=+0.82) | 79.1% |
| Cities taken Δ | 0.01 | 0.00 | +0.01 [+0.00, +0.02] (z=+1.00) | 81.2% |
| t100 Prod Δ | 82.8 | 85.4 | -2.6 [-9.2, +3.9] (z=-0.75) | 21.7% |
| K/D Δ | 2.11x | 2.30x | -0.19x [-0.56, +0.14] (z=-1.08) | 13.2% |

### `parity-upgrades-before-it-buys-2` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 45.1pp | +1.4pp [-2.8, +5.6] (z=+0.63) | 73.1% |
| Alive t100 Δ | 88.9pp | 88.9pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.88 | 0.86 | +0.01 [-0.03, +0.07] (z=+0.53) | 31.7% |
| Score ratio Δ | 0.219x | 0.222x | -0.002x [-0.009, +0.004] (z=-0.76) | 21.9% |
| Alive t80 Δ | 94.4pp | 94.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -14.9t | -17.5t | +2.6t [-5.7, +11.0] (z=+0.60) | 72.5% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 82.8 | 82.9 | -0.1 [-1.7, +1.5] (z=-0.13) | 43.0% |
| K/D Δ | 2.11x | 2.10x | +0.01x [-0.13, +0.21] (z=+0.14) | 53.1% |

### `capital-archers-before-the-surprise-2` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 46.5pp | -3.5pp [-9.7, +2.8] (z=-1.09) | 13.7% |
| Alive t100 Δ | 88.9pp | 88.9pp | +0.0pp [-3.5, +3.5] (z=+0.00) | 51.7% |
| Cities lost t100 Δ | 0.81 | 0.88 | -0.06 [-0.23, +0.12] (z=-0.71) | 76.1% |
| Score ratio Δ | 0.215x | 0.219x | -0.004x [-0.017, +0.008] (z=-0.67) | 25.8% |
| Alive t80 Δ | 92.4pp | 94.4pp | -2.1pp [-5.6, +1.4] (z=-1.14) | 12.6% |
| Turn margin Δ | -23.7t | -14.9t | -8.8t [-21.6, +3.8] (z=-1.32) | 8.1% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 85.0 | 82.8 | +2.2 [-3.0, +7.5] (z=+0.80) | 80.0% |
| K/D Δ | 2.02x | 2.11x | -0.09x [-0.29, +0.07] (z=-0.97) | 17.9% |

### `one-upgrade-lifts-every-city` (flat · no-prince-ref)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 46.5pp | 49.3pp | -2.8pp [-10.4, +4.9] (z=-0.68) | 25.0% |
| Alive t100 Δ | 88.9pp | 89.6pp | -0.7pp [-4.9, +3.5] (z=-0.33) | 38.6% |
| Cities lost t100 Δ | 0.88 | 0.83 | +0.05 [-0.10, +0.21] (z=+0.60) | 28.4% |
| Score ratio Δ | 0.219x | 0.216x | +0.004x [-0.011, +0.018] (z=+0.47) | 67.2% |
| Alive t80 Δ | 94.4pp | 92.4pp | +2.1pp [-0.7, +4.9] (z=+1.35) | 90.7% |
| Turn margin Δ | -14.9t | -9.7t | -5.2t [-21.4, +11.0] (z=-0.63) | 27.1% |
| Cities taken Δ | 0.01 | 0.03 | -0.02 [-0.06, +0.01] (z=-1.35) | 8.7% |
| t100 Prod Δ | 82.8 | 82.9 | -0.1 [-5.0, +5.0] (z=-0.04) | 50.4% |
| K/D Δ | 2.11x | 2.04x | +0.07x [-0.24, +0.37] (z=+0.46) | 69.5% |
