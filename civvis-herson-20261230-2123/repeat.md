# Deity Graded Gene Screen — `rhai-5-live-science`

- **Date (UTC):** 2026-12-31 00:37 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity games as rhai-5-live-whole with the Diplomatic victory off, our seat aiming for Science on Emperor's bonuses (win rate, turn margin, score ratio).
- **Calibration note:** Our seat plays cheat level 2 of 6 because without bonuses it wins almost nothing in this shape, so no rule could be told from another by wins (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 642 genes, the rules a live science seat plays
- **Binary:** commit `f7147e4a84dc` · genes sha `714cc7647330` · binary sha `b4f325f7cef9`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1972700000..1972700299`, `1972800000..1972800299`)
- **Pooled baseline (2 independent blocks):** win 47.7% (286/600), alive t80 99.5%, alive t100 99.3%, cities lost t100 0.28, score ratio 0.721x, turn margin -3.5t, captures 0.39, t100 prod 523.4
  - **Block 0 baseline** (seeds `1972700000..1972700299`, n=300): win 50.0% (150/300), alive t80 99.7%, alive t100 99.3%, cities lost t100 0.32, score ratio 0.723x, turn margin +0.8t, t100 prod 527.2
  - **Block 1 baseline** (seeds `1972800000..1972800299`, n=300): win 45.3% (136/300), alive t80 99.3%, alive t100 99.3%, cities lost t100 0.24, score ratio 0.720x, turn margin -7.9t, t100 prod 519.7
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `early-route-feeds-production` (B0=+0.07, B1=-0.45)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Finish Δ | Game Elo Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 1 | `early-route-feeds-production` | #21 · **on** · +0.68% | -0.8pp (z=-0.46) | -1.8t (z=-0.57) | +0.012x (z=+1.35) | -0.3pp (z=-1.42) | +0.5pp (z=+0.47) | -1 (z=-0.21) | -0.28 | B0:+0.07 / B1:-0.45 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `early-route-feeds-production` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=591/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1972700000..1972700299` | 297/300 | +0.07 | -0.07 | +0.3pp (z=+0.13) | +0.5t (z=+0.11) | +0.013x (z=+1.05) | -0.3pp (z=-1.00) | flat |
| 1 | `1972800000..1972800299` | 294/300 | -0.45 | +0.45 | -2.0pp (z=-0.75) | -4.0t (z=-0.88) | +0.010x (z=+0.84) | -0.3pp (z=-1.00) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 47.7pp | 48.5pp | -0.8pp [-4.5, +2.8] (z=-0.46) | 33.4% |
| Turn margin Δ | -3.5t | -1.7t | -1.8t [-8.0, +4.2] (z=-0.57) | 29.0% |
| Score ratio Δ | 0.721x | 0.710x | +0.012x [-0.006, +0.029] (z=+1.35) | 90.5% |
| Alive t100 Δ | 99.3pp | 99.7pp | -0.3pp [-0.8, +0.0] (z=-1.42) | 6.4% |
| Alive t80 Δ | 99.5pp | 99.8pp | -0.3pp [-0.8, +0.0] (z=-1.42) | 6.7% |
| Cities lost t100 Δ | 0.28 | 0.28 | +0.00 [-0.05, +0.05] (z=+0.00) | 52.1% |
| Cities taken Δ | 0.39 | 0.41 | -0.02 [-0.13, +0.09] (z=-0.39) | 36.2% |
| t100 Prod Δ | 523.4 | 500.1 | +23.4 [+12.3, +34.5] (z=+4.09) | 100.0% |
| K/D Δ | 4.29x | 4.27x | +0.02x [-0.19, +0.22] (z=+0.16) | 54.6% |
| Finish Δ | 76.2pp | 75.8pp | +0.5pp [-1.4, +2.4] (z=+0.47) | 66.4% |
| Game Elo Δ | 227 | 228 | -1 [-11, +9] (z=-0.21) | 39.9% |
