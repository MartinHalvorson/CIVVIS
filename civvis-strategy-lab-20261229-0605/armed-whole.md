# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 15:09 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 800 paired maps per arm across 2 independent blocks (400/block; seeds `1870000000..1870000399`, `1870100000..1870100399`)
- **Pooled baseline (2 independent blocks):** win 44.1% (353/800), alive t80 92.6%, alive t100 87.2%, cities lost t100 0.96, score ratio 0.222x, turn margin -22.9t, captures 0.02, t100 prod 85.1
  - **Block 0 baseline** (seeds `1870000000..1870000399`, n=400): win 47.2% (189/400), alive t80 91.0%, alive t100 87.0%, cities lost t100 0.97, score ratio 0.227x, turn margin -17.3t, t100 prod 85.4
  - **Block 1 baseline** (seeds `1870100000..1870100399`, n=400): win 41.0% (164/400), alive t80 94.2%, alive t100 87.5%, cities lost t100 0.94, score ratio 0.218x, turn margin -28.4t, t100 prod 84.7
- **Field v live games:** wars opened on us by t100 2.17 (live 1.97), at war by t45 0.47 (live 0.42), rivals met by t100 4.16 (live 3.72, **off**), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.87 (live 0.67, **off**), turn of a rival's Science win 162.99 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Primary-metric cross-block sign flip on `outgunned-seat-opens-armed`: win_pp (+0.28/-2.14)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `outgunned-seat-opens-armed` | #272 · off · +0.14% | -2.2pp (z=-1.23) | +0.4pp (z=+0.36) | -0.01 (z=-0.19) | -0.009x (z=-2.35) | -0.76 | B0:-0.15 / B1:-0.95 | confirmed-hurts (2/2) | **INVERSION (strong)** |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `outgunned-seat-opens-armed` (hurts · INVERSION (strong))

Per-block confirmation (`confirmed-hurts`, sign_consistent=True, changed_pairs=793/800):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1870000000..1870000399` | 397/400 | -0.15 | +0.15 | +0.8pp (z=+0.28) | +0.2pp (z=+0.16) | +0.01 (z=+0.18) | -0.005x (z=-0.86) | flat |
| 1 | `1870100000..1870100399` | 396/400 | -0.95 | +0.95 | -5.2pp (z=-2.14) | +0.5pp (z=+0.36) | -0.03 (z=-0.44) | -0.013x (z=-2.45) | hurts |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 44.1pp | 46.4pp | -2.2pp [-5.9, +1.4] (z=-1.23) | 10.9% |
| Alive t100 Δ | 87.2pp | 86.9pp | +0.4pp [-1.8, +2.5] (z=+0.36) | 65.8% |
| Cities lost t100 Δ | 0.96 | 0.96 | -0.01 [-0.09, +0.07] (z=-0.19) | 58.5% |
| Score ratio Δ | 0.222x | 0.231x | -0.009x [-0.017, -0.002] (z=-2.35) | 0.8% |
| Alive t80 Δ | 92.6pp | 92.0pp | +0.6pp [-0.9, +2.3] (z=+0.76) | 78.2% |
| Turn margin Δ | -22.9t | -19.0t | -3.9t [-11.3, +3.7] (z=-1.04) | 15.3% |
| Cities taken Δ | 0.02 | 0.00 | +0.01 [-0.00, +0.04] (z=+1.31) | 96.0% |
| t100 Prod Δ | 85.1 | 86.8 | -1.7 [-4.7, +1.3] (z=-1.12) | 12.3% |
| K/D Δ | 1.99x | 1.89x | +0.10x [-0.05, +0.26] (z=+1.23) | 89.3% |
