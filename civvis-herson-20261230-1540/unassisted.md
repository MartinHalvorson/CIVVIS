# Deity Graded Gene Screen — `deity-no-diplo`

- **Date (UTC):** 2026-12-30 16:30 UTC
- **Mode:** `paired`
- **Profile:** Deity 6P Continents with the Diplomatic victory alone off vs calibrated Firaxis rivals: the roadmap's 40% target, our seat without bonuses in the Religious or the Science lane.
- **Calibration note:** The rivals of deity-no-diplo-religion with the Religious victory open, held to the 32 live games of 2026-12-06 to 12-28 in this shape (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 642 genes, the rules a live science seat plays
- **Binary:** commit `52ec1c3e0e23` · genes sha `714cc7647330` · binary sha `66db156757e9`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1960700000..1960700149`, `1960800000..1960800149`)
- **Pooled baseline (2 independent blocks):** win 11.3% (34/300), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.12, score ratio 0.505x, turn margin -51.4t, captures 0.01, t100 prod 161.1
  - **Block 0 baseline** (seeds `1960700000..1960700149`, n=150): win 6.7% (10/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.18, score ratio 0.495x, turn margin -58.0t, t100 prod 154.5
  - **Block 1 baseline** (seeds `1960800000..1960800149`, n=150): win 16.0% (24/150), alive t80 100.0%, alive t100 100.0%, cities lost t100 0.07, score ratio 0.514x, turn margin -44.9t, t100 prod 167.7
- **Field v live games:** alive at t100 1.00 (live 0.94), our cities at t100 7.61 (live 6.83), our population at t100 49.84 (live 42.40), our Science a turn at t100 76.04 (live 62.30), our Production a turn at t100 161.13 (live 91.70, **off**), our techs at t100 27.53 (live 25.10), turn of a rival's Science win 185.32 (live 188.00)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `settle-sooner` (B0=+0.41, B1=-0.86)
  - Primary-metric cross-block sign flip on `settler-founds-close-to-home`: turn_margin (-0.71/+2.32), score_ratio (-0.40/+2.02)
  - Baseline drift between Block 0 and Block 1 on `win_pp` (6.7pp vs 16.0pp, Welch z=-2.57)
  - Baseline drift between Block 0 and Block 1 on `turn_margin` (-58.0t vs -44.9t, Welch z=-2.68)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | t100 Prod Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `settler-founds-close-to-home` | #9 · **on** · +1.39% | +3.3pp (z=+1.67) | +3.7t (z=+1.38) | +0.008x (z=+1.13) | +9.3 (z=+3.37) | +2.9pp (z=+1.46) | +12 (z=+1.72) | +1.89 | B0:+0.03 / B1:+2.46 | confirmed-helps (2/2) | AGREE (strong) |
| 2 | `settle-sooner` | #30 · off · +0.50% | -2.3pp (z=-1.04) | -2.3t (z=-0.77) | -0.001x (z=-0.11) | +1.3 (z=+0.32) | -1.0pp (z=-0.45) | -7 (z=-0.86) | -0.40 | B0:+0.41 / B1:-0.86 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `settler-founds-close-to-home` (helps · AGREE (strong))

Per-block confirmation (`confirmed-helps`, sign_consistent=True, changed_pairs=298/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | t100 Prod Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960700000..1960700149` | 148/150 | +0.03 | -0.03 | +0.0pp (z=+0.00) | -2.3t (z=-0.71) | -0.004x (z=-0.40) | +4.3 (z=+1.24) | flat |
| 1 | `1960800000..1960800149` | 150/150 | +2.46 | -2.46 | +6.7pp (z=+2.16) | +9.7t (z=+2.32) | +0.021x (z=+2.02) | +14.3 (z=+3.34) | helps |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 11.3pp | 8.0pp | +3.3pp [-0.7, +7.3] (z=+1.67) | 94.9% |
| Turn margin Δ | -51.4t | -55.1t | +3.7t [-1.5, +9.1] (z=+1.38) | 91.7% |
| Score ratio Δ | 0.505x | 0.496x | +0.008x [-0.006, +0.024] (z=+1.13) | 87.6% |
| t100 Prod Δ | 161.1 | 151.8 | +9.3 [+3.9, +14.6] (z=+3.37) | 100.0% |
| Alive t80 Δ | 100.0pp | 99.7pp | +0.3pp [+0.0, +1.0] (z=+1.00) | 81.5% |
| Alive t100 Δ | 100.0pp | 99.3pp | +0.7pp [+0.0, +1.7] (z=+1.42) | 93.3% |
| Cities lost t100 Δ | 0.12 | 0.14 | -0.02 [-0.08, +0.04] (z=-0.63) | 72.6% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.01, +0.01] (z=+0.00) | 49.0% |
| K/D Δ | 4.05x | 3.97x | +0.08x [-0.34, +0.48] (z=+0.40) | 66.2% |
| Finish Δ | 24.1pp | 21.3pp | +2.9pp [-0.9, +6.9] (z=+1.46) | 93.7% |
| Game Elo Δ | 64 | 52 | +12 [-2, +26] (z=+1.72) | 95.3% |

### `settle-sooner` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=300/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | t100 Prod Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1960700000..1960700149` | 150/150 | +0.41 | +0.41 | +0.0pp (z=+0.00) | +0.5t (z=+0.13) | +0.011x (z=+0.79) | +3.8 (z=+0.72) | flat |
| 1 | `1960800000..1960800149` | 150/150 | -0.86 | -0.86 | -4.7pp (z=-1.26) | -5.0t (z=-1.04) | -0.013x (z=-0.98) | -1.1 (z=-0.17) | leans-hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 9.0pp | 11.3pp | -2.3pp [-7.0, +2.0] (z=-1.04) | 15.2% |
| Turn margin Δ | -53.7t | -51.4t | -2.3t [-8.1, +3.6] (z=-0.77) | 22.3% |
| Score ratio Δ | 0.504x | 0.505x | -0.001x [-0.019, +0.017] (z=-0.11) | 45.1% |
| t100 Prod Δ | 162.5 | 161.1 | +1.3 [-6.7, +9.5] (z=+0.32) | 63.3% |
| Alive t80 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t100 Δ | 100.0pp | 100.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.12 | 0.12 | -0.00 [-0.06, +0.05] (z=-0.11) | 53.9% |
| Cities taken Δ | 0.03 | 0.01 | +0.03 [-0.01, +0.09] (z=+0.97) | 82.7% |
| K/D Δ | 3.98x | 4.05x | -0.07x [-0.53, +0.40] (z=-0.30) | 38.5% |
| Finish Δ | 23.1pp | 24.1pp | -1.0pp [-5.3, +3.3] (z=-0.45) | 32.8% |
| Game Elo Δ | 57 | 64 | -7 [-22, +9] (z=-0.86) | 19.2% |
