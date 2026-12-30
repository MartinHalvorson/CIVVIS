# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-30 16:23 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 630 genes, the rules every live seat plays
- **Binary:** commit `52ec1c3e0e23` · genes sha `714cc7647330` · binary sha `66db156757e9`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1960100000..1960100149`, `1960200000..1960200149`)
- **Pooled baseline (2 independent blocks):** win 45.3% (136/300), alive t80 92.7%, alive t100 86.3%, cities lost t100 0.97, score ratio 0.214x, turn margin -22.6t, captures 0.01, t100 prod 85.7
  - **Block 0 baseline** (seeds `1960100000..1960100149`, n=150): win 46.0% (69/150), alive t80 95.3%, alive t100 88.7%, cities lost t100 0.97, score ratio 0.217x, turn margin -18.5t, t100 prod 85.5
  - **Block 1 baseline** (seeds `1960200000..1960200149`, n=150): win 44.7% (67/150), alive t80 90.0%, alive t100 84.0%, cities lost t100 0.97, score ratio 0.211x, turn margin -26.6t, t100 prod 85.9
- **Field v live games:** wars opened on us by t100 2.25 (live 1.97), at war by t45 0.50 (live 0.42), rivals met by t100 4.15 (live 3.72, **off**), turns at peace as friends to t90 0.08 (live 0.05), alive at t100 0.86 (live 0.67), turn of a rival's Science win 164.47 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `settle-sooner` (B0=+0.11, B1=-0.42)
  - Strong cross-block sign flip on `settler-founds-close-to-home` (B0=+0.72, B1=-0.31)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `settler-founds-close-to-home` | #9 · **on** · +1.39% | -2.7pp (z=-0.92) | +1.3pp (z=+0.82) | -0.04 (z=-0.61) | +0.002x (z=+0.30) | -1.6pp (z=-0.64) | -8 (z=-0.83) | +0.20 | B0:+0.72 / B1:-0.31 | **sign-flip** (1+/1-) | unresolved |
| 2 | `settle-sooner` | #30 · off · +0.50% | -0.3pp (z=-0.10) | +0.0pp (z=+0.00) | +0.09 (z=+1.13) | +0.002x (z=+0.31) | -0.3pp (z=-0.10) | -1 (z=-0.10) | -0.23 | B0:+0.11 / B1:-0.42 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `settler-founds-close-to-home` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=283/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960100000..1960100149` | 145/150 | +0.72 | -0.72 | -5.3pp (z=-1.27) | +4.7pp (z=+2.37) | -0.07 (z=-0.84) | +0.007x (z=+0.93) | helps |
| 1 | `1960200000..1960200149` | 138/150 | -0.31 | +0.31 | +0.0pp (z=+0.00) | -2.0pp (z=-0.77) | -0.01 (z=-0.13) | -0.004x (z=-0.58) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.3pp | 48.0pp | -2.7pp [-8.3, +3.0] (z=-0.92) | 16.4% |
| Alive t100 Δ | 86.3pp | 85.0pp | +1.3pp [-2.0, +4.3] (z=+0.82) | 79.3% |
| Cities lost t100 Δ | 0.97 | 1.01 | -0.04 [-0.16, +0.09] (z=-0.61) | 73.9% |
| Score ratio Δ | 0.214x | 0.213x | +0.002x [-0.008, +0.012] (z=+0.30) | 62.0% |
| Alive t80 Δ | 92.7pp | 91.3pp | +1.3pp [-1.3, +4.0] (z=+0.94) | 82.1% |
| Turn margin Δ | -22.6t | -18.0t | -4.5t [-16.0, +6.7] (z=-0.76) | 21.0% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.01, +0.01] (z=+0.00) | 49.4% |
| t100 Prod Δ | 85.7 | 80.8 | +4.9 [+1.1, +8.7] (z=+2.54) | 99.6% |
| K/D Δ | 1.88x | 1.98x | -0.11x [-0.34, +0.12] (z=-0.94) | 18.2% |
| Finish Δ | 53.6pp | 55.2pp | -1.6pp [-6.4, +3.3] (z=-0.64) | 24.8% |
| Game Elo Δ | 186 | 194 | -8 [-28, +12] (z=-0.83) | 21.3% |

### `settle-sooner` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=299/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960100000..1960100149` | 150/150 | +0.11 | +0.11 | +3.3pp (z=+0.71) | +0.7pp (z=+0.24) | +0.02 (z=+0.20) | -0.003x (z=-0.31) | flat |
| 1 | `1960200000..1960200149` | 149/150 | -0.42 | -0.42 | -4.0pp (z=-0.87) | -0.7pp (z=-0.19) | +0.15 (z=+1.34) | +0.007x (z=+0.72) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 45.0pp | 45.3pp | -0.3pp [-6.3, +6.0] (z=-0.10) | 46.0% |
| Alive t100 Δ | 86.3pp | 86.3pp | +0.0pp [-4.3, +4.3] (z=+0.00) | 50.1% |
| Cities lost t100 Δ | 1.06 | 0.97 | +0.09 [-0.06, +0.23] (z=+1.13) | 13.6% |
| Score ratio Δ | 0.217x | 0.214x | +0.002x [-0.011, +0.015] (z=+0.31) | 63.3% |
| Alive t80 Δ | 91.7pp | 92.7pp | -1.0pp [-4.3, +2.7] (z=-0.58) | 27.2% |
| Turn margin Δ | -23.5t | -22.6t | -0.9t [-14.6, +12.9] (z=-0.13) | 44.4% |
| Cities taken Δ | 0.00 | 0.01 | -0.01 [-0.02, +0.00] (z=-1.42) | 7.3% |
| t100 Prod Δ | 84.0 | 85.7 | -1.7 [-6.9, +3.6] (z=-0.64) | 24.1% |
| K/D Δ | 1.91x | 1.88x | +0.03x [-0.17, +0.23] (z=+0.33) | 62.9% |
| Finish Δ | 53.4pp | 53.6pp | -0.3pp [-5.5, +5.2] (z=-0.10) | 47.7% |
| Game Elo Δ | 184 | 186 | -1 [-25, +22] (z=-0.10) | 46.0% |
