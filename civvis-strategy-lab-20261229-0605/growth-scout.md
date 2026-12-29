# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 10:34 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 144 paired maps per arm (seeds `1865500000..1865500143`)
- **Baseline:** win 50.7% (73/144), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.29, score ratio 0.761x, turn margin +1.6t, captures 0.48, t100 prod 541.8
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Block 0: 5/6 (83%) active arms shifted better-than-baseline (mean arm−base comp_z=+0.40, p=0.219; possible unlucky shared baseline)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.036` · **Inversions:** 0 (none)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `retainers-garrison-the-short-cities` | #480 · off · -0.00% | +0.7pp (z=+0.45) | +1.0t (z=+0.37) | +0.004x (z=+0.82) | +0.0pp (z=+0.00) | +0.55 | no-prince-ref |
| 2 | `connect-the-luxury-2` (vs `connect-the-luxury`) | #95 · off · +0.34% | +0.7pp (z=+0.24) | +2.7t (z=+0.52) | +0.002x (z=+0.26) | +0.0pp (z=+0.00) | +0.34 | unresolved |
| 3 | `production-first-crews-repair-and-synergize` | #714 · off · -0.19% | +1.4pp (z=+0.34) | +4.3t (z=+0.61) | -0.017x (z=-0.92) | +0.0pp (z=+0.00) | +0.01 | unresolved |
| 4 | `food-focus-grows-the-small-city` | #679 · **on** · -0.15% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 5 | `granary-claims-the-bound-queue` | #66 · off · +0.39% | -2.8pp (z=-0.85) | -5.8t (z=-0.97) | -0.000x (z=-0.01) | +0.0pp (z=+0.00) | -0.61 | unresolved |
| 6 | `aqueduct-claims-the-capped-queue` | #397 · off · +0.04% | -0.7pp (z=-0.33) | -1.2t (z=-0.35) | -0.011x (z=-1.54) | +0.0pp (z=+0.00) | -0.74 | unresolved |
| 7 | `amenity-stages-match-the-shortage` | #610 · **on** · -0.10% | -1.4pp (z=-1.00) | -2.6t (z=-1.10) | -0.006x (z=-1.68) | +0.0pp (z=+0.00) | -1.26 | AGREE (leaning) |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `retainers-garrison-the-short-cities` (flat · no-prince-ref)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.7pp | 50.0pp | +0.7pp [-2.1, +4.2] (z=+0.45) | 68.3% |
| Turn margin Δ | 1.6t | 0.5t | +1.0t [-4.3, +6.5] (z=+0.37) | 62.9% |
| Score ratio Δ | 0.761x | 0.757x | +0.004x [-0.006, +0.014] (z=+0.82) | 79.3% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.29 | 0.28 | +0.01 [+0.00, +0.02] (z=+1.00) | 17.8% |
| Cities taken Δ | 0.48 | 0.46 | +0.02 [-0.04, +0.10] (z=+0.58) | 69.0% |
| t100 Prod Δ | 541.8 | 544.5 | -2.7 [-8.5, +2.8] (z=-0.91) | 18.4% |
| K/D Δ | 4.31x | 4.30x | +0.01x [-0.13, +0.15] (z=+0.09) | 53.7% |

### `connect-the-luxury-2` (flat · unresolved) — replaces default-on sibling(s): connect-the-luxury

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 51.4pp | 50.7pp | +0.7pp [-4.9, +6.2] (z=+0.24) | 59.9% |
| Turn margin Δ | 4.3t | 1.6t | +2.7t [-7.6, +13.4] (z=+0.52) | 70.3% |
| Score ratio Δ | 0.763x | 0.761x | +0.002x [-0.016, +0.021] (z=+0.26) | 60.1% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.28 | 0.29 | -0.01 [-0.06, +0.06] (z=-0.23) | 61.2% |
| Cities taken Δ | 0.56 | 0.48 | +0.08 [-0.08, +0.28] (z=+0.86) | 80.5% |
| t100 Prod Δ | 542.9 | 541.8 | +1.0 [-13.3, +15.3] (z=+0.14) | 55.9% |
| K/D Δ | 4.18x | 4.31x | -0.13x [-0.39, +0.14] (z=-0.97) | 16.3% |

### `production-first-crews-repair-and-synergize` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 52.1pp | 50.7pp | +1.4pp [-6.2, +9.0] (z=+0.34) | 63.7% |
| Turn margin Δ | 5.9t | 1.6t | +4.3t [-9.4, +18.2] (z=+0.61) | 71.8% |
| Score ratio Δ | 0.744x | 0.761x | -0.017x [-0.051, +0.018] (z=-0.92) | 18.1% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.31 | 0.29 | +0.01 [-0.10, +0.12] (z=+0.26) | 39.6% |
| Cities taken Δ | 0.40 | 0.48 | -0.08 [-0.31, +0.14] (z=-0.72) | 22.7% |
| t100 Prod Δ | 535.0 | 541.8 | -6.8 [-27.7, +16.4] (z=-0.60) | 28.7% |
| K/D Δ | 4.20x | 4.31x | -0.11x [-0.57, +0.32] (z=-0.48) | 32.3% |

### `food-focus-grows-the-small-city` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.7pp | 50.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | 1.6t | 1.6t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.761x | 0.761x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.29 | 0.29 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.48 | 0.48 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 541.8 | 541.8 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.31x | 4.31x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `granary-claims-the-bound-queue` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.7pp | 53.5pp | -2.8pp [-9.0, +3.5] (z=-0.85) | 20.4% |
| Turn margin Δ | 1.6t | 7.4t | -5.8t [-17.9, +5.8] (z=-0.97) | 15.4% |
| Score ratio Δ | 0.761x | 0.761x | -0.000x [-0.023, +0.023] (z=-0.01) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.29 | 0.28 | +0.01 [-0.04, +0.06] (z=+0.26) | 39.2% |
| Cities taken Δ | 0.48 | 0.45 | +0.03 [-0.16, +0.22] (z=+0.29) | 60.0% |
| t100 Prod Δ | 541.8 | 533.0 | +8.9 [-6.1, +24.6] (z=+1.13) | 86.4% |
| K/D Δ | 4.31x | 4.07x | +0.24x [-0.08, +0.60] (z=+1.40) | 92.7% |

### `aqueduct-claims-the-capped-queue` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.7pp | 51.4pp | -0.7pp [-4.9, +3.5] (z=-0.33) | 37.0% |
| Turn margin Δ | 1.6t | 2.8t | -1.2t [-7.8, +5.4] (z=-0.35) | 36.2% |
| Score ratio Δ | 0.761x | 0.772x | -0.011x [-0.024, +0.002] (z=-1.54) | 5.5% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.29 | 0.29 | +0.00 [-0.02, +0.02] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.48 | 0.49 | -0.01 [-0.13, +0.09] (z=-0.25) | 37.5% |
| t100 Prod Δ | 541.8 | 535.4 | +6.4 [-2.0, +15.8] (z=+1.39) | 92.8% |
| K/D Δ | 4.31x | 4.36x | -0.05x [-0.19, +0.09] (z=-0.64) | 24.1% |

### `amenity-stages-match-the-shortage` (leans-hurts · AGREE (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 50.7pp | 52.1pp | -1.4pp [-4.2, +1.4] (z=-1.00) | 16.8% |
| Turn margin Δ | 1.6t | 4.2t | -2.6t [-7.9, +1.7] (z=-1.10) | 12.3% |
| Score ratio Δ | 0.761x | 0.767x | -0.006x [-0.013, +0.000] (z=-1.68) | 3.6% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.29 | 0.30 | -0.01 [-0.04, +0.02] (z=-0.45) | 63.3% |
| Cities taken Δ | 0.48 | 0.51 | -0.03 [-0.12, +0.06] (z=-0.82) | 19.2% |
| t100 Prod Δ | 541.8 | 540.9 | +0.9 [-0.4, +2.4] (z=+1.21) | 89.9% |
| K/D Δ | 4.31x | 4.28x | +0.03x [-0.09, +0.18] (z=+0.45) | 65.4% |
