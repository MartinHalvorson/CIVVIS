# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-29 12:52 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `6ff4c86def9f`
- **Sample:** 1000 paired maps per arm across 2 independent blocks (500/block; seeds `1868500000..1868500499`, `1868600000..1868600499`)
- **Pooled baseline (2 independent blocks):** win 48.8% (488/1000), alive t80 99.8%, alive t100 99.7%, cities lost t100 0.25, score ratio 0.740x, turn margin -0.6t, captures 0.42, t100 prod 523.9
  - **Block 0 baseline** (seeds `1868500000..1868500499`, n=500): win 50.0% (250/500), alive t80 99.8%, alive t100 99.8%, cities lost t100 0.26, score ratio 0.752x, turn margin +1.8t, t100 prod 530.7
  - **Block 1 baseline** (seeds `1868600000..1868600499`, n=500): win 47.6% (238/500), alive t80 99.8%, alive t100 99.6%, cities lost t100 0.25, score ratio 0.729x, turn margin -2.9t, t100 prod 517.1
- **Shared-baseline butterfly-bias check:** clean (Block 0: 0 better / 1 worse vs baseline, Block 1: 0 better / 1 worse vs baseline; 0 cross-block sign flips)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `industrial-zone-claims-the-producer-queue` | #532 · **on** · -0.04% | +1.4pp (z=+1.44) | +2.1t (z=+1.26) | +0.005x (z=+1.42) | +0.0pp (z=+0.00) | +1.38 | B0:+0.88 / B1:+1.06 | consistent-weak (2/2) | **INVERSION (leaning)** |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `industrial-zone-claims-the-producer-queue` (leans-helps · INVERSION (leaning))

Per-block confirmation (`consistent-weak`, sign_consistent=True, changed_pairs=685/1000):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1868500000..1868500499` | 357/500 | +0.88 | -0.88 | +1.0pp (z=+0.73) | +1.9t (z=+0.80) | +0.006x (z=+1.13) | +0.0pp (z=+0.00) | leans-helps |
| 1 | `1868600000..1868600499` | 328/500 | +1.06 | -1.06 | +1.8pp (z=+1.31) | +2.4t (z=+0.99) | +0.004x (z=+0.87) | +0.0pp (z=+0.00) | leans-helps |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 48.8pp | 47.4pp | +1.4pp [-0.4, +3.3] (z=+1.44) | 93.0% |
| Turn margin Δ | -0.6t | -2.7t | +2.1t [-1.3, +5.5] (z=+1.26) | 90.0% |
| Score ratio Δ | 0.740x | 0.735x | +0.005x [-0.002, +0.013] (z=+1.42) | 92.3% |
| Alive t100 Δ | 99.7pp | 99.7pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Alive t80 Δ | 99.8pp | 99.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.25 | 0.27 | -0.01 [-0.03, +0.00] (z=-1.59) | 94.0% |
| Cities taken Δ | 0.42 | 0.41 | +0.01 [-0.07, +0.08] (z=+0.16) | 55.4% |
| t100 Prod Δ | 523.9 | 519.1 | +4.8 [+1.0, +8.8] (z=+2.35) | 99.4% |
| K/D Δ | 4.73x | 4.64x | +0.09x [-0.03, +0.21] (z=+1.36) | 91.4% |
