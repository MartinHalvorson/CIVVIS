# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 08:11 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e1489a49eb54` · genes sha `8191f41380df` · binary sha `0d924d5b454e`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1863800000..1863800299`, `1863900000..1863900299`)
- **Pooled baseline (2 independent blocks):** win 44.0% (264/600), alive t80 92.3%, alive t100 87.8%, cities lost t100 0.98, score ratio 0.209x, turn margin -23.1t, captures 0.01, t100 prod 81.7
  - **Block 0 baseline** (seeds `1863800000..1863800299`, n=300): win 43.3% (130/300), alive t80 92.7%, alive t100 87.3%, cities lost t100 1.02, score ratio 0.209x, turn margin -24.8t, t100 prod 79.2
  - **Block 1 baseline** (seeds `1863900000..1863900299`, n=300): win 44.7% (134/300), alive t80 92.0%, alive t100 88.3%, cities lost t100 0.95, score ratio 0.210x, turn margin -21.3t, t100 prod 84.2
- **Field v live games:** wars opened on us by t100 2.24 (live 1.97), at war by t45 0.48 (live 0.42), rivals met by t100 4.18 (live 3.72, **off**), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.88 (live 0.67, **off**), turn of a rival's Science win 163.33 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `science-feudalism-for-builders` (B0=+0.04, B1=-0.34)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-feudalism-for-builders` | — | -0.3pp (z=-0.58) | +0.0pp (z=+0.00) | -0.00 (z=-0.33) | -0.000x (z=-0.07) | -0.10 | B0:+0.04 / B1:-0.34 | **sign-flip** (1+/1-) | no-prince-ref |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-feudalism-for-builders` (flat · no-prince-ref)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=64/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1863800000..1863800299` | 27/300 | +0.04 | +0.04 | +0.3pp (z=+0.45) | +0.0pp (z=+0.00) | -0.01 (z=-0.58) | -0.001x (z=-0.92) | flat |
| 1 | `1863900000..1863900299` | 37/300 | -0.34 | -0.34 | -1.0pp (z=-1.13) | +0.0pp (z=+0.00) | +0.00 (z=+0.33) | +0.001x (z=+0.44) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 43.7pp | 44.0pp | -0.3pp [-1.3, +0.8] (z=-0.58) | 29.8% |
| Alive t100 Δ | 87.8pp | 87.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.98 | 0.98 | -0.00 [-0.03, +0.02] (z=-0.33) | 62.6% |
| Score ratio Δ | 0.209x | 0.209x | -0.000x [-0.002, +0.002] (z=-0.07) | 47.5% |
| Alive t80 Δ | 92.3pp | 92.3pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -23.4t | -23.1t | -0.4t [-2.4, +1.8] (z=-0.34) | 35.8% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 81.6 | 81.7 | -0.0 [-0.8, +0.7] (z=-0.12) | 46.0% |
| K/D Δ | 1.76x | 1.77x | -0.01x [-0.02, +0.01] (z=-0.66) | 25.6% |
