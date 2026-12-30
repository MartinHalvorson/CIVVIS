# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-30 22:33 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 630 genes, the rules every live seat plays
- **Binary:** commit `f7147e4a84dc` · genes sha `714cc7647330` · binary sha `b4f325f7cef9`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1972100000..1972100149`, `1972200000..1972200149`)
- **Pooled baseline (2 independent blocks):** win 44.7% (134/300), alive t80 90.7%, alive t100 84.3%, cities lost t100 1.08, score ratio 0.201x, turn margin -24.8t, captures 0.01, t100 prod 78.3
  - **Block 0 baseline** (seeds `1972100000..1972100149`, n=150): win 48.0% (72/150), alive t80 86.7%, alive t100 80.0%, cities lost t100 1.13, score ratio 0.200x, turn margin -21.2t, t100 prod 74.9
  - **Block 1 baseline** (seeds `1972200000..1972200149`, n=150): win 41.3% (62/150), alive t80 94.7%, alive t100 88.7%, cities lost t100 1.03, score ratio 0.203x, turn margin -28.3t, t100 prod 81.7
- **Field v live games:** wars opened on us by t100 2.16 (live 1.97), at war by t45 0.53 (live 0.42), rivals met by t100 4.08 (live 3.72), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.84 (live 0.67), turn of a rival's Science win 165.12 (live 165.70)
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Strong cross-block sign flip on `early-route-feeds-production` (B0=+0.74, B1=-0.75)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `trade-growth-to-district` | #273 · **on** · +0.11% | +1.0pp (z=+1.13) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.09) | +0.7pp (z=+0.89) | +3 (z=+1.05) | +0.61 | B0:+0.64 / B1:+0.38 | consistent-weak (2/2) | unresolved |
| 2 | `early-route-feeds-production` | #21 · **on** · +0.68% | -1.0pp (z=-0.36) | +0.0pp (z=+0.00) | -0.06 (z=-1.05) | -0.004x (z=-0.78) | -0.2pp (z=-0.09) | -3 (z=-0.26) | -0.02 | B0:+0.74 / B1:-0.75 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `trade-growth-to-district` (flat · unresolved)

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=38/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1972100000..1972100149` | 13/150 | +0.64 | -0.64 | +0.7pp (z=+1.00) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.28) | flat |
| 1 | `1972200000..1972200149` | 25/150 | +0.38 | -0.38 | +1.3pp (z=+0.82) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.000x (z=-0.05) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 44.7pp | 43.7pp | +1.0pp [-0.7, +3.0] (z=+1.13) | 87.8% |
| Alive t100 Δ | 84.3pp | 84.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 1.08 | 1.08 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| Score ratio Δ | 0.201x | 0.201x | +0.000x [-0.003, +0.003] (z=+0.09) | 51.9% |
| Alive t80 Δ | 90.7pp | 90.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -24.8t | -26.4t | +1.7t [-1.4, +4.9] (z=+1.03) | 84.0% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.01] (z=+1.00) | 81.5% |
| t100 Prod Δ | 78.3 | 78.2 | +0.1 [-0.2, +0.6] (z=+0.62) | 72.2% |
| K/D Δ | 1.69x | 1.65x | +0.04x [-0.01, +0.09] (z=+1.42) | 93.7% |
| Finish Δ | 51.6pp | 50.9pp | +0.7pp [-0.9, +2.4] (z=+0.89) | 83.7% |
| Game Elo Δ | 181 | 177 | +3 [-3, +10] (z=+1.05) | 84.6% |

### `early-route-feeds-production` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=238/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1972100000..1972100149` | 113/150 | +0.74 | -0.74 | +2.7pp (z=+0.73) | +0.0pp (z=+0.00) | -0.15 (z=-1.81) | +0.003x (z=+0.41) | flat |
| 1 | `1972200000..1972200149` | 125/150 | -0.75 | +0.75 | -4.7pp (z=-1.09) | +0.0pp (z=+0.00) | +0.03 (z=+0.47) | -0.010x (z=-1.43) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 44.7pp | 45.7pp | -1.0pp [-6.3, +4.3] (z=-0.36) | 36.6% |
| Alive t100 Δ | 84.3pp | 84.3pp | +0.0pp [-2.3, +2.3] (z=+0.00) | 49.3% |
| Cities lost t100 Δ | 1.08 | 1.14 | -0.06 [-0.17, +0.05] (z=-1.05) | 85.4% |
| Score ratio Δ | 0.201x | 0.205x | -0.004x [-0.014, +0.005] (z=-0.78) | 21.9% |
| Alive t80 Δ | 90.7pp | 91.3pp | -0.7pp [-2.3, +1.0] (z=-0.82) | 21.2% |
| Turn margin Δ | -24.8t | -22.1t | -2.6t [-13.7, +8.1] (z=-0.47) | 30.7% |
| Cities taken Δ | 0.01 | 0.02 | -0.01 [-0.02, +0.01] (z=-1.00) | 15.8% |
| t100 Prod Δ | 78.3 | 75.9 | +2.4 [-1.0, +6.0] (z=+1.41) | 92.0% |
| K/D Δ | 1.69x | 1.76x | -0.07x [-0.23, +0.10] (z=-0.83) | 21.7% |
| Finish Δ | 51.6pp | 51.8pp | -0.2pp [-4.9, +4.3] (z=-0.09) | 45.4% |
| Game Elo Δ | 181 | 183 | -3 [-21, +16] (z=-0.26) | 39.4% |
