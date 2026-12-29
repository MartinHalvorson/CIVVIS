# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 12:37 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 800 paired maps per arm across 2 independent blocks (400/block; seeds `1866300000..1866300399`, `1866400000..1866400399`)
- **Pooled baseline (2 independent blocks):** win 44.8% (358/800), alive t80 91.5%, alive t100 85.8%, cities lost t100 0.98, score ratio 0.219x, turn margin -23.2t, captures 0.01, t100 prod 82.6
  - **Block 0 baseline** (seeds `1866300000..1866300399`, n=400): win 44.8% (179/400), alive t80 92.8%, alive t100 86.5%, cities lost t100 0.89, score ratio 0.221x, turn margin -22.7t, t100 prod 85.3
  - **Block 1 baseline** (seeds `1866400000..1866400399`, n=400): win 44.8% (179/400), alive t80 90.2%, alive t100 85.0%, cities lost t100 1.06, score ratio 0.217x, turn margin -23.6t, t100 prod 79.9
- **Field v live games:** wars opened on us by t100 2.16 (live 1.97), at war by t45 0.47 (live 0.42), rivals met by t100 4.13 (live 3.72, **off**), turns at peace as friends to t90 0.06 (live 0.05), alive at t100 0.86 (live 0.67), turn of a rival's Science win 162.81 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Strong cross-block sign flip on `science-denial-trains-spies` (B0=+0.25, B1=-1.47)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `science-denial-trains-spies` | #704 · off · -0.18% | -0.1pp (z=-0.19) | +0.0pp (z=+0.00) | -0.00 (z=-1.00) | -0.002x (z=-2.00) | -0.40 | B0:+0.25 / B1:-1.47 | **sign-flip** (1+/1-) | AGREE (strong) |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `science-denial-trains-spies` (hurts · AGREE (strong))

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=336/800):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1866300000..1866300399` | 173/400 | +0.25 | +0.25 | +0.5pp (z=+0.58) | +0.0pp (z=+0.00) | -0.00 (z=-1.00) | -0.001x (z=-0.83) | flat |
| 1 | `1866400000..1866400399` | 163/400 | -1.47 | -1.47 | -0.8pp (z=-0.77) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.002x (z=-2.17) | hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 44.6pp | 44.8pp | -0.1pp [-1.4, +1.1] (z=-0.19) | 41.8% |
| Alive t100 Δ | 85.8pp | 85.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.98 | 0.98 | -0.00 [-0.00, +0.00] (z=-1.00) | 81.5% |
| Score ratio Δ | 0.217x | 0.219x | -0.002x [-0.003, -0.000] (z=-2.00) | 2.2% |
| Alive t80 Δ | 91.5pp | 91.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -23.6t | -23.2t | -0.5t [-2.6, +1.8] (z=-0.40) | 34.6% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [+0.00, +0.00] (z=+0.00) | 50.0% |
| t100 Prod Δ | 82.6 | 82.6 | +0.0 [-0.1, +0.1] (z=+0.42) | 64.2% |
| K/D Δ | 1.88x | 1.86x | +0.01x [-0.03, +0.06] (z=+0.54) | 71.0% |
