# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 08:38 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1863400000..1863400299`, `1863500000..1863500299`)
- **Pooled baseline (2 independent blocks):** win 49.3% (296/600), alive t80 99.8%, alive t100 99.5%, cities lost t100 0.24, score ratio 0.741x, turn margin +0.4t, captures 0.40, t100 prod 528.0
  - **Block 0 baseline** (seeds `1863400000..1863400299`, n=300): win 46.3% (139/300), alive t80 100.0%, alive t100 99.3%, cities lost t100 0.19, score ratio 0.750x, turn margin -5.3t, t100 prod 533.2
  - **Block 1 baseline** (seeds `1863500000..1863500299`, n=300): win 52.3% (157/300), alive t80 99.7%, alive t100 99.7%, cities lost t100 0.30, score ratio 0.731x, turn margin +6.1t, t100 prod 522.9
- **Shared-baseline butterfly-bias check:** clean (Block 0: 0 better / 1 worse vs baseline, Block 1: 0 better / 1 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `industrial-zone-claims-the-producer-queue` | #532 · **on** · -0.04% | +0.5pp (z=+0.39) | +1.1t (z=+0.48) | -0.000x (z=-0.06) | +0.0pp (z=+0.00) | +0.27 | B0:+0.18 / B1:+0.22 | consistent-weak (2/2) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `industrial-zone-claims-the-producer-queue` (flat · unresolved)

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=422/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1863400000..1863400299` | 223/300 | +0.18 | -0.18 | -0.3pp (z=-0.17) | +0.2t (z=+0.06) | +0.004x (z=+0.65) | +0.0pp (z=+0.00) | flat |
| 1 | `1863500000..1863500299` | 199/300 | +0.22 | -0.22 | +1.3pp (z=+0.78) | +1.9t (z=+0.65) | -0.005x (z=-0.78) | +0.0pp (z=+0.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 49.3pp | 48.8pp | +0.5pp [-2.0, +2.8] (z=+0.39) | 66.2% |
| Turn margin Δ | 0.4t | -0.7t | +1.1t [-3.1, +5.5] (z=+0.48) | 69.5% |
| Score ratio Δ | 0.741x | 0.741x | -0.000x [-0.009, +0.009] (z=-0.06) | 48.4% |
| Alive t100 Δ | 99.5pp | 99.5pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 99.8pp | 99.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.24 | 0.23 | +0.01 [-0.00, +0.03] (z=+1.51) | 6.2% |
| Cities taken Δ | 0.40 | 0.35 | +0.04 [-0.04, +0.13] (z=+0.96) | 83.7% |
| t100 Prod Δ | 528.0 | 527.3 | +0.7 [-5.2, +6.7] (z=+0.23) | 59.0% |
| K/D Δ | 4.59x | 4.70x | -0.11x [-0.28, +0.05] (z=-1.33) | 8.2% |
