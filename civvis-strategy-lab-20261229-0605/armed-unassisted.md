# Deity Graded Gene Screen — `rhai-5-science-unassisted`

- **Date (UTC):** 2026-12-29 16:18 UTC
- **Mode:** `paired`
- **Profile:** RHAI 5 Science, no seat handicap bonus
- **Calibration note:** Sensitivity check on the same settings as the calibrated Science screen with the seat bonus removed.
- **Baseline:** 647 genes, the rules a live science seat plays
- **Binary:** commit `e70964e73eaf` · genes sha `142de0d56b1f` · binary sha `25e33ee3817d`
- **Sample:** 300 paired maps per arm across 2 independent blocks (150/block; seeds `1871100000..1871100149`, `1871200000..1871200149`)
- **Pooled baseline (2 independent blocks):** win 0.3% (1/300), alive t80 94.0%, alive t100 88.7%, cities lost t100 0.95, score ratio 0.211x, turn margin -99.7t, captures 0.01, t100 prod 102.1
  - **Block 0 baseline** (seeds `1871100000..1871100149`, n=150): win 0.7% (1/150), alive t80 96.0%, alive t100 92.7%, cities lost t100 0.81, score ratio 0.215x, turn margin -96.8t, t100 prod 107.0
  - **Block 1 baseline** (seeds `1871200000..1871200149`, n=150): win 0.0% (0/150), alive t80 92.0%, alive t100 84.7%, cities lost t100 1.08, score ratio 0.207x, turn margin -102.6t, t100 prod 97.2
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Strong cross-block sign flip on `outgunned-seat-opens-armed` (B0=+0.44, B1=-0.73)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `outgunned-seat-opens-armed` | #272 · off · +0.14% | -0.7pp (z=-1.00) | -1.8t (z=-0.97) | +0.006x (z=+0.85) | +0.3pp (z=+0.20) | -0.23 | B0:+0.44 / B1:-0.73 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `outgunned-seat-opens-armed` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=297/300):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Turn margin Δ | Score ratio Δ | Alive t100 Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1871100000..1871100149` | 150/150 | +0.44 | -0.44 | +0.0pp (z=+0.00) | -1.7t (z=-0.75) | +0.017x (z=+1.80) | +1.3pp (z=+0.71) | flat |
| 1 | `1871200000..1871200149` | 147/150 | -0.73 | +0.73 | -1.3pp (z=-1.42) | -1.8t (z=-0.64) | -0.006x (z=-0.61) | -0.7pp (z=-0.24) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 0.3pp | 1.0pp | -0.7pp [-2.0, +0.3] (z=-1.00) | 15.4% |
| Turn margin Δ | -99.7t | -97.9t | -1.8t [-5.3, +1.7] (z=-0.97) | 16.2% |
| Score ratio Δ | 0.211x | 0.205x | +0.006x [-0.008, +0.019] (z=+0.85) | 80.3% |
| Alive t100 Δ | 88.7pp | 88.3pp | +0.3pp [-3.0, +3.7] (z=+0.20) | 58.0% |
| Alive t80 Δ | 94.0pp | 92.7pp | +1.3pp [-1.3, +4.0] (z=+1.00) | 84.6% |
| Cities lost t100 Δ | 0.95 | 0.95 | -0.01 [-0.13, +0.12] (z=-0.10) | 52.9% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.02, +0.02] (z=+0.00) | 52.7% |
| t100 Prod Δ | 102.1 | 101.1 | +1.0 [-5.3, +6.9] (z=+0.32) | 64.8% |
| K/D Δ | 1.63x | 1.59x | +0.04x [-0.15, +0.21] (z=+0.47) | 67.2% |
