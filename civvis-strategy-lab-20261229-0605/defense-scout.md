# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 10:46 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 144 paired maps per arm (seeds `1865400000..1865400143`)
- **Baseline:** win 42.4% (61/144), alive t80 91.0%, alive t100 84.7%, cities lost t100 0.94, score ratio 0.229x, turn margin -29.2t, captures 0.02, t100 prod 90.4
- **Field v live games:** wars opened on us by t100 2.15 (live 1.97), at war by t45 0.45 (live 0.42), rivals met by t100 4.18 (live 3.72, **off**), turns at peace as friends to t90 0.05 (live 0.05), alive at t100 0.85 (live 0.67), turn of a rival's Science win 163.21 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- **Shared-baseline butterfly-bias check:** clean (Block 0: 2 better / 2 worse vs baseline; 0 cross-block sign flips)
- **Prince vs Deity rank correlation (Spearman ρ):** `+0.296` · **Inversions:** 0 (none)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|
| 1 | `science-drive-answers-the-launch` | #64 · **on** · +0.40% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.43) | +0.43 | unresolved |
| 2 | `tower-assault` | #548 · off · -0.05% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | +0.00 | unresolved |
| 3 | `siege-train-upgrades-first` | #143 · off · +0.27% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | +0.00 | unresolved |
| 4 | `safe-capital-yields-the-falling-city` | #791 · off · -0.29% | +0.0pp (z=+0.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.00) | +0.00 | unresolved |
| 5 | `expansion-best-idle-city-2` | #531 · **on** · -0.04% | +0.7pp (z=+1.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.002x (z=-1.50) | -0.25 | unresolved |
| 6 | `science-denial-trains-spies` | #704 · off · -0.18% | -0.7pp (z=-0.45) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.001x (z=-0.52) | -0.48 | unresolved |
| 7 | `campus-unlock-every-lane` | #427 · **on** · +0.02% | -2.1pp (z=-0.83) | -0.7pp (z=-1.00) | +0.01 (z=+0.28) | -0.003x (z=-0.61) | -0.68 | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-drive-answers-the-launch` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 42.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.228x | +0.000x [-0.001, +0.001] (z=+0.43) | 63.2% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -29.2t | +0.0t [+0.0, +0.1] (z=+1.39) | 93.8% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.4 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.78x | 1.79x | -0.01x [-0.03, +0.00] (z=-1.03) | 15.5% |

### `tower-assault` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 42.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.229x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -29.2t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.4 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.78x | 1.78x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `siege-train-upgrades-first` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 42.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.229x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -29.2t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.4 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.78x | 1.78x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `safe-capital-yields-the-falling-city` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 42.4pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.229x | +0.000x [+0.000, +0.000] (z=+0.00) | 50.0% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -29.2t | +0.0t [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.4 | +0.0 [+0.0, +0.0] (z=+0.00) | 50.0% |
| K/D Δ | 1.78x | 1.78x | +0.00x [+0.00, +0.00] (z=+0.00) | 50.0% |

### `expansion-best-idle-city-2` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 41.7pp | +0.7pp [+0.0, +2.1] (z=+1.00) | 81.8% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.229x | 0.231x | -0.002x [-0.005, -0.000] (z=-1.50) | 0.8% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -30.1t | +0.9t [-0.4, +3.3] (z=+0.85) | 66.2% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.5 | -0.1 [-0.4, +0.4] (z=-0.30) | 37.4% |
| K/D Δ | 1.78x | 1.82x | -0.04x [-0.08, -0.00] (z=-1.75) | 2.2% |

### `science-denial-trains-spies` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 41.7pp | 42.4pp | -0.7pp [-3.5, +2.1] (z=-0.45) | 33.6% |
| Alive t100 Δ | 84.7pp | 84.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.94 | 0.94 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.228x | 0.229x | -0.001x [-0.005, +0.003] (z=-0.52) | 29.4% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -30.8t | -29.2t | -1.7t [-7.0, +3.7] (z=-0.59) | 25.4% |
| Cities taken Δ | 0.01 | 0.02 | -0.01 [-0.04, +0.00] (z=-1.00) | 17.6% |
| t100 Prod Δ | 90.4 | 90.4 | -0.0 [-0.1, +0.0] (z=-1.00) | 18.4% |
| K/D Δ | 1.85x | 1.78x | +0.07x [-0.04, +0.21] (z=+1.17) | 87.6% |

### `campus-unlock-every-lane` (flat · unresolved)

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 42.4pp | 44.4pp | -2.1pp [-6.9, +2.8] (z=-0.83) | 22.6% |
| Alive t100 Δ | 84.7pp | 85.4pp | -0.7pp [-2.1, +0.0] (z=-1.00) | 19.4% |
| Cities lost t100 Δ | 0.94 | 0.92 | +0.01 [-0.07, +0.11] (z=+0.28) | 41.3% |
| Score ratio Δ | 0.229x | 0.231x | -0.003x [-0.011, +0.005] (z=-0.61) | 25.5% |
| Alive t80 Δ | 91.0pp | 91.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -29.2t | -24.8t | -4.3t [-13.5, +4.3] (z=-0.92) | 18.2% |
| Cities taken Δ | 0.02 | 0.02 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 90.4 | 90.3 | +0.1 [-3.0, +3.1] (z=+0.08) | 53.3% |
| K/D Δ | 1.78x | 1.76x | +0.02x [-0.15, +0.21] (z=+0.22) | 57.3% |
