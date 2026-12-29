# Deity Graded Gene Screen — `rhai-5-live-whole`

- **Date (UTC):** 2026-12-29 07:01 UTC
- **Mode:** `paired`
- **Profile:** Whole Deity 6P Continents games vs five RHAI v5.222 live-combat chairs whose space race ends when a live one does (win rate, survival, score ratio).
- **Calibration note:** The rivals' space race fitted 2026-12-27 to 39 live six-player games against RHAI v5.222 (docs/DEITY_GENE_SCREEN.md).
- **Baseline:** 635 genes, the rules every live seat plays
- **Binary:** commit `5edb512d6e7d` · genes sha `e73116b87bb2` · binary sha `97d54eb9833f`
- **Sample:** 600 paired maps per arm across 2 independent blocks (300/block; seeds `1863200000..1863200299`, `1863300000..1863300299`)
- **Pooled baseline (2 independent blocks):** win 44.0% (264/600), alive t80 90.8%, alive t100 86.0%, cities lost t100 0.99, score ratio 0.214x, turn margin -25.6t, captures 0.01, t100 prod 82.9
  - **Block 0 baseline** (seeds `1863200000..1863200299`, n=300): win 44.3% (133/300), alive t80 92.7%, alive t100 88.3%, cities lost t100 0.93, score ratio 0.207x, turn margin -23.5t, t100 prod 80.9
  - **Block 1 baseline** (seeds `1863300000..1863300299`, n=300): win 43.7% (131/300), alive t80 89.0%, alive t100 83.7%, cities lost t100 1.05, score ratio 0.220x, turn margin -27.7t, t100 prod 85.0
- **Field v live games:** wars opened on us by t100 2.13 (live 1.97), at war by t45 0.46 (live 0.42), rivals met by t100 4.16 (live 3.72, **off**), turns at peace as friends to t90 0.07 (live 0.05), alive at t100 0.86 (live 0.67), turn of a rival's Science win 162.83 (live 165.70)
- ⚠ **This field no longer treats the seat as live rivals do.** Refit it before arming or dropping a rule on these numbers (docs/CHEAT_SCALE.md).
- ⚠ **Shared-baseline butterfly-bias warning:**
  - Cross-block sign flip on `industrial-zone-claims-the-producer-queue` (B0=-0.67, B1=+0.41)

| Deity Rank | Gene | Prince Rank / Default / Diff | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Comp z | Block Comp z | Blocks | Prince vs Deity |
|---:|---|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `industrial-zone-claims-the-producer-queue` | #532 · **on** · -0.04% | -1.0pp (z=-0.88) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.000x (z=+0.13) | -0.25 | B0:-0.67 / B1:+0.41 | **sign-flip** (1+/1-) | unresolved |

## Detailed Graded Deltas (ON minus OFF, 95% Bootstrap CI)

### `industrial-zone-claims-the-producer-queue` (flat · unresolved)

Per-block confirmation (`sign-flip`, sign_consistent=False, changed_pairs=308/600):

| Block | Seeds | Changed | Comp z | arm−base z | Win Δ | Alive t100 Δ | Cities lost t100 Δ | Score ratio Δ | Signal |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | `1863200000..1863200299` | 156/300 | -0.67 | +0.67 | -2.3pp (z=-1.35) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | -0.002x (z=-0.67) | flat |
| 1 | `1863300000..1863300299` | 152/300 | +0.41 | -0.41 | +0.3pp (z=+0.23) | +0.0pp (z=+0.00) | +0.00 (z=+0.00) | +0.002x (z=+1.01) | flat |

| Metric | ON mean | OFF mean | Δ (ON − OFF) [95% CI] (z) | P(beneficial) |
|---|---:|---:|---:|---:|
| Win Δ | 44.0pp | 45.0pp | -1.0pp [-3.3, +1.3] (z=-0.88) | 19.2% |
| Alive t100 Δ | 86.0pp | 86.0pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Cities lost t100 Δ | 0.99 | 0.99 | +0.00 [-0.01, +0.01] (z=+0.00) | 50.1% |
| Score ratio Δ | 0.214x | 0.213x | +0.000x [-0.003, +0.004] (z=+0.13) | 55.5% |
| Alive t80 Δ | 90.8pp | 90.8pp | +0.0pp [+0.0, +0.0] (z=+0.00) | 50.0% |
| Turn margin Δ | -25.6t | -23.4t | -2.1t [-6.3, +1.9] (z=-1.01) | 15.4% |
| Cities taken Δ | 0.01 | 0.01 | +0.00 [-0.01, +0.01] (z=+0.00) | 51.9% |
| t100 Prod Δ | 82.9 | 82.1 | +0.8 [+0.1, +1.7] (z=+2.11) | 98.8% |
| K/D Δ | 1.87x | 1.82x | +0.04x [-0.04, +0.14] (z=+0.93) | 82.3% |
