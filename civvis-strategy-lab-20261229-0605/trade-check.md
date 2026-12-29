# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 16:24 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1870400000..1870400299`, `1870500000..1870500299`)
- **Pooled baseline (2 independent blocks):** win 41.7% (250/600), alive t80 90.7%, alive t100 85.7%, cities lost t100 1.02, score ratio 0.213x, turn margin -29.8t, captures 0.01, t100 prod 83.1
  - **Block 0 baseline** (seeds `1870400000..1870400299`, n=300): win 44.3% (133/300), alive t80 92.0%, alive t100 86.3%, cities lost t100 1.01, score ratio 0.217x, turn margin -23.2t, t100 prod 84.8
  - **Block 1 baseline** (seeds `1870500000..1870500299`, n=300): win 39.0% (117/300), alive t80 89.3%, alive t100 85.0%, cities lost t100 1.03, score ratio 0.209x, turn margin -36.4t, t100 prod 81.4
- **Field v live games:** wars opened on us by t100 2.19 (live 1.97), at war by t45 0.50 (live 0.42), rivals met by t100 4.16 (live 3.72, **off**), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.86 (live 0.67), turn of a rival's Science win 163.41 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `trader-fills-the-idle-route` (B0=-0.61, B1=+0.06)
  - Primary-metric cross-block sign flip on `gold-buys-the-idle-trader`: win_pp (-2.07/+0.88)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `gold-buys-the-idle-trader` | #20 · **on** · +0.78% | -1.0pp (z=-0.67) | +1.0pp (z=+1.34) | -0.03 (z=-1.03) | +0.002x (z=+0.84) | +0.64 | B0:+0.31 / B1:+0.56 | consistent-weak (2/2) | unresolved |
| 2 | `trader-fills-the-idle-route` | #11 · **on** · +1.24% | +0.0pp (z=+0.00) | -0.8pp (z=-1.04) | +0.02 (z=+0.55) | +0.000x (z=+0.00) | -0.40 | B0:-0.61 / B1:+0.06 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `gold-buys-the-idle-trader` (flat · unresolved)

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=346/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1870400000..1870400299` | 177/300 | +0.31 | -0.31 | -4.0pp (z=-2.07) | +1.3pp (z=+1.27) | -0.05 (z=-1.31) | +0.003x (z=+0.75) | flat |
| 1 | `1870500000..1870500299` | 169/300 | +0.56 | -0.56 | +2.0pp (z=+0.88) | +0.7pp (z=+0.63) | -0.01 (z=-0.29) | +0.002x (z=+0.45) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 41.7pp | 42.7pp | -1.0pp [-3.8, +1.8] (z=-0.67) | 26.2% |
| Alive t100 Δ | 85.7pp | 84.7pp | +1.0pp [-0.3, +2.5] (z=+1.34) | 91.2% |
| Cities lost t100 Δ | 1.02 | 1.05 | -0.03 [-0.09, +0.03] (z=-1.03) | 84.4% |
| Score ratio Δ | 0.213x | 0.211x | +0.002x [-0.003, +0.007] (z=+0.84) | 80.0% |
| Alive t80 Δ | 90.7pp | 90.7pp | +0.0pp [-1.0, +1.2] (z=+0.00) | 48.6% |
| Turn margin Δ | -29.8t | -28.7t | -1.1t [-7.1, +4.8] (z=-0.37) | 35.3% |
| Cities taken Δ | 0.01 | 0.01 | -0.01 [-0.02, +0.00] (z=-1.16) | 12.0% |
| t100 Prod Δ | 83.1 | 81.8 | +1.3 [-0.3, +2.9] (z=+1.53) | 93.8% |
| K/D Δ | 1.94x | 1.94x | +0.00x [-0.12, +0.12] (z=+0.01) | 52.0% |

### `trader-fills-the-idle-route` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=508/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1870400000..1870400299` | 249/300 | -0.61 | +0.61 | -1.7pp (z=-0.64) | -1.0pp (z=-0.83) | +0.04 (z=+0.82) | -0.001x (z=-0.16) | flat |
| 1 | `1870500000..1870500299` | 259/300 | +0.06 | -0.06 | +1.7pp (z=+0.63) | -0.7pp (z=-0.63) | -0.00 (z=-0.07) | +0.001x (z=+0.17) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 41.7pp | 41.7pp | +0.0pp [-3.7, +3.5] (z=+0.00) | 49.8% |
| Alive t100 Δ | 85.7pp | 86.5pp | -0.8pp [-2.5, +0.7] (z=-1.04) | 15.5% |
| Cities lost t100 Δ | 1.02 | 1.00 | +0.02 [-0.05, +0.09] (z=+0.55) | 29.8% |
| Score ratio Δ | 0.213x | 0.213x | +0.000x [-0.006, +0.007] (z=+0.00) | 49.5% |
| Alive t80 Δ | 90.7pp | 91.3pp | -0.7pp [-1.8, +0.5] (z=-1.07) | 14.2% |
| Turn margin Δ | -29.8t | -29.0t | -0.8t [-7.7, +6.4] (z=-0.22) | 43.7% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.01, +0.01] (z=+0.00) | 50.4% |
| t100 Prod Δ | 83.1 | 81.8 | +1.3 [-0.8, +3.5] (z=+1.15) | 86.9% |
| K/D Δ | 1.94x | 1.96x | -0.02x [-0.19, +0.14] (z=-0.27) | 40.8% |
