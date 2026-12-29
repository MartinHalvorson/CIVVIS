# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 09:06 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 144 paired maps per arm (seeds `1865300000..1865300143`)
- **Baseline:** win 43.1% (62/144), alive t80 100.0%, alive t100 99.3%, cities lost t100 0.33, score ratio 0.720x, turn margin -10.7t, captures 0.37, t100 prod 514.3
- **Shared-baseline butterfly-bias check:** clean (Block 0: 1 better / 2 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `-0.197` · **Inversions:** 1 (`expansion-best-idle-city-2`)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `expansion-best-idle-city-2` | #531 · **on** · -0.04% | +1.4pp (z=+1.42) | +2.1t (z=+1.35) | -0.000x (z=-0.18) | +0.0pp (z=+0.00) | +0.86 | **INVERSION (leaning)** |
| 2 | `science-denial-trains-spies` | #704 · off · -0.18% | +2.8pp (z=+0.89) | +6.0t (z=+1.16) | -0.002x (z=-0.24) | +0.0pp (z=+0.00) | +0.60 | unresolved |
| 3 | `first-pad-calls-the-builders` | #437 · off · +0.02% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 4 | `chop-feeds-the-space-race` | #287 · off · +0.12% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 5 | `trade-production-to-launch` | #694 · off · -0.16% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 6 | `revealed-launch-tech-takes-the-slot` | #175 · **on** · +0.23% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | +0.000x (z=+0.00) | +0.0pp (z=+0.00) | +0.00 | unresolved |
| 7 | `eureka-chasing-builder-2` | #559 · off · -0.06% | +0.0pp (z=+0.00) | +0.0t (z=+0.00) | -0.000x (z=-0.81) | +0.0pp (z=+0.00) | -0.40 | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `expansion-best-idle-city-2` (leans-helps · INVERSION (leaning))

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 41.7pp | +1.4pp [+0.0, +3.5] (z=+1.42) | 93.3% |
| Turn margin Δ | -10.7t | -12.9t | +2.1t [-0.2, +5.6] (z=+1.35) | 87.7% |
| Score ratio Δ | 0.720x | 0.720x | -0.000x [-0.003, +0.002] (z=-0.18) | 44.0% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.38 | -0.01 [-0.02, +0.00] (z=-1.00) | 18.6% |
| t100 Prod Δ | 514.3 | 515.2 | -1.0 [-2.9, +0.6] (z=-1.09) | 12.6% |
| K/D Δ | 4.30x | 4.29x | +0.01x [-0.00, +0.03] (z=+1.22) | 90.5% |

### `science-denial-trains-spies` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.8pp | 43.1pp | +2.8pp [-2.8, +9.0] (z=+0.89) | 82.6% |
| Turn margin Δ | -4.7t | -10.7t | +6.0t [-4.1, +16.0] (z=+1.16) | 86.8% |
| Score ratio Δ | 0.717x | 0.720x | -0.002x [-0.020, +0.016] (z=-0.24) | 43.8% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.32 | 0.33 | -0.01 [-0.03, +0.00] (z=-1.42) | 92.8% |
| Cities taken Δ | 0.45 | 0.37 | +0.08 [-0.06, +0.23] (z=+1.10) | 86.4% |
| t100 Prod Δ | 518.3 | 514.3 | +4.0 [-6.2, +14.9] (z=+0.73) | 77.0% |
| K/D Δ | 4.05x | 4.30x | -0.25x [-0.65, +0.05] (z=-1.38) | 7.0% |

### `first-pad-calls-the-builders` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 43.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -10.7t | -10.7t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.720x | 0.720x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.37 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 514.3 | 514.3 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.30x | 4.30x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `chop-feeds-the-space-race` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 43.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -10.7t | -10.7t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.720x | 0.720x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.37 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 514.3 | 514.3 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.30x | 4.30x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `trade-production-to-launch` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 43.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -10.7t | -10.7t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.720x | 0.720x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.37 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 514.3 | 514.3 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.30x | 4.30x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `revealed-launch-tech-takes-the-slot` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 43.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -10.7t | -10.7t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.720x | 0.720x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.37 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 514.3 | 514.3 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.30x | 4.30x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `eureka-chasing-builder-2` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.1pp | 43.1pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -10.7t | -10.7t | +0.0t [-0.0, +0.0] (z=+0.00) | 49.4% |
| Score ratio Δ | 0.719x | 0.720x | -0.000x [-0.001, +0.000] (z=-0.81) | 30.1% |
| Alive t100 Δ | 99.3pp | 99.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.33 | 0.33 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.37 | 0.37 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 514.3 | 514.3 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 4.29x | 4.30x | -0.01x [-0.02, +0.00] (z=-1.24) | 6.3% |
