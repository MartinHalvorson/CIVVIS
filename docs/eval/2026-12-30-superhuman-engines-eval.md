# Screening, tuning, and deploying the five tactical and victory-clock engines

2026-12-30. Five opt-in engines landed in the preceding round:

- `siege-assault-turn-solver` (`src/ai/advanced/siege_assault_solver.rs`)
- `timing-push-upgrade-wave` (`src/ai/advanced/timing_push_wave.rs`)
- `magnus-chop-and-cluster-diamonds` (`src/ai/advanced/magnus_chop_clusters.rs`)
- `victory-clock-critical-path` (`src/ai/advanced/victory_clock_critical_path.rs`)
- `simultaneous-turn-initiative` (`src/ai/advanced/simultaneous_initiative.rs`)

The exploratory screens used three settings. They included 250-turn
six-player Deity Science games against five
live-combat RHAI chairs (`rhai-5-live-science`, 64 paired maps, seeds
`92100000..92100063`), two-player Deity Pangaea Domination duels against a
handicapped RHAI rival (`deity-duel-domination`, 64 paired maps, seeds
`92200000..92200063`), and ten-seat simultaneous-turn CPL free-for-alls
(`--table-mix cpl:100`, 48 games / 480 measured seats, seeds
`92300000..92300047`).

## 1. Pre-tuning paired diagnostic on `rhai-5-live-science` (64 maps)

Baseline (`deployment_genome` + `deploy/live-force-on.txt`, 630 genes):
**54.7% wins (35/64)**, alive t100 **98.4%**, cities lost t100 **0.38**, score
ratio **0.707x**, turn margin **+8.8t**, foreign cities captured **0.58**, t100
Production **518.2**.

| Gene | Win Δ | Turn margin Δ | Score ratio Δ | Cities taken Δ | t100 Prod Δ | Comp z |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `siege-assault-turn-solver` | +0.0 pp (z +0.00) | +0.2t (z +0.04) | +0.002x (z +0.16) | **+0.25 (z +2.08)** | -5.7 (z -1.28) | +0.07 |
| `timing-push-upgrade-wave` | -6.2 pp (z -1.16) | -9.4t (z -1.00) | +0.033x (z +1.33) | -0.03 (z -0.19) | +2.9 (z +0.22) | -0.28 |
| `victory-clock-critical-path` | -3.1 pp (z -1.43) | -5.5t (z -1.57) | +0.006x (z +0.92) | +0.03 (z +0.50) | +4.7 (z +0.77) | -0.69 |
| `magnus-chop-and-cluster-diamonds` | -4.7 pp (z -1.35) | -7.7t (z -1.36) | -0.023x (z -1.52) | -0.08 (z -0.58) | -5.9 (z -0.94) | -1.41 |

Per-seed diffing exposed three concrete, fixable frictions:

1. **Peacetime front leakage in `timing-push-upgrade-wave`.** Across the 24 maps
   where both baseline and arm won, `timing-push-upgrade-wave` finished **1.75
   turns earlier**, and flipped 4 losses into wins — yet fired on 60 of 64
   peaceful committed `Science` games because `has_timing_push_front` treated any
   peaceful neighbour within `CAMPAIGN_REACH` as a timing-push front even when
   the seat was assigned to a non-Domination victory lane at peace with no
   standing campaign. Fixed in `src/ai/advanced/timing_push_wave.rs` so
   assigned `Science`, `Culture`, `Religion`, and `Diplomacy` seats activate
   timing-push pre-builds, Gold holds, and `Mercenaries` steering only when at
   war with a major, running a standing city campaign, or in `Conquest` posture.
2. **Six-player `Rationalism` / `Natural Philosophy` eviction in
   `magnus-chop-and-cluster-diamonds`.** Across the 19 maps where both won, the
   engine finished **1.11 turns earlier**, yet `competitive_economy.rs` enabled
   `full_window` whenever the gene was on, letting `Serfdom` / `Public Works`
   displace protected non-production economic cards (`Rationalism`, `Natural
   Philosophy`, `Five-Year Plan`) outside free policy-change windows. Fixed in
   `src/ai/advanced/competitive_economy.rs` and
   `src/ai/advanced/magnus_chop_clusters.rs` so six-player tables keep the
   narrow production-slot borrow and respect `host_policy_change_window`.
3. **Late wonder queue-locks in `victory-clock-critical-path`.** Positive
   critical-path bonuses on 20-turn late wonders (`Ruhr Valley`, `Oxford
   University`, `Amundsen-Scott Research Station`) pushed core cities over
   `STRATEGIC_WONDER_MIN_VALUE` during the turn 135–165 launch race. Removed in
   `src/ai/advanced/victory_clock_critical_path.rs`, retaining the fast building
   and project critical-path adjustments (`Factory`, `Power Plant`, `Royal
   Society`, `Library`, `University`, `Research Lab`, `Industrial Zone
   Logistics`, and `Campus Research Grants` discounting).

## 2. Ten-seat simultaneous CPL free-for-all (`cpl:100`, 48 games / 480 seats)

Independent per-seat randomized draw (`p = 0.50` across all 5 genes, 10 majors
and 15 city-states per game, simultaneous turns, `BaseRuleset::CplPractice`):

| Gene | ON / OFF seats | Win ON vs OFF | Win Δ (z) | Score share Δ (z) | Notable ledger deltas |
| --- | ---: | ---: | ---: | ---: | --- |
| `simultaneous-turn-initiative` | 252 / 228 | 11.1% vs 8.8% | **+2.3 pp (+0.84)** | **+0.13 pp (+0.92)** | Civilians lost **-0.31 (z -1.67)**, `>=+10` deaths **-0.42 (z -1.58)** |
| `timing-push-upgrade-wave` | 231 / 249 | 10.4% vs 9.6% | **+0.8 pp (+0.28)** | **+0.18 pp (+1.45)** | Cities taken **+0.12**, cities lost **-0.12 (z -1.37)**, CPU/turn **-5.6%** |
| `siege-assault-turn-solver` | 266 / 214 | 10.2% vs 9.8% | **+0.3 pp (+0.11)** | **+0.05 pp (+0.37)** | Cities taken **+0.11**, cities lost **-0.07**, civilians lost **-0.33 (z -1.58)** |
| `magnus-chop-and-cluster-diamonds` | 248 / 232 | 10.1% vs 9.9% | **+0.2 pp (+0.06)** | **+0.02 pp (+0.12)** | Cities@60 **+0.13 (z +1.99\*)**, techs boosted **+1.29% (z +2.47\*)**, `kills >=+10` **+0.85 (z +2.68\*\*)** |
| `victory-clock-critical-path` | 228 / 252 | 7.9% vs 11.9% | -4.0 pp (-1.59) | +0.12 pp (+0.82) | Pre-tuning wonder-lock drag; withheld from force-on lists |

## 3. Two-player Deity Domination duel & post-tuning compound bundle (64 maps each)

On `deity-duel-domination` (seeds `92200000..92200063`, baseline 0.00 captures,
1.10x K/D, 0.83 cities lost at t100, 0.148x score ratio):

| Arm | Cities taken Δ | K/D Δ | Cities lost t100 Δ | Score ratio Δ | t100 Prod Δ | Comp z |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `timing-push-upgrade-wave` | +0.08 (z +1.00) | +0.08x (z +1.30) | -0.12 (z -1.21) | +0.001x (z +0.15) | +4.2 (z +1.43) | **+0.82** |
| `siege-assault-turn-solver` | +0.02 (z +1.00) | -0.02x (z -0.82) | -0.02 (z -0.57) | +0.003x (z +1.72) | -0.6 (z -0.76) | **+0.63** |
| **Post-tuning compound bundle** (`siege-assault-turn-solver` + `timing-push-upgrade-wave`) | **+0.09 (z +1.18, P 93.7%)** | **+0.13x (z +1.41, P 93.9%)** | **-0.09 (z -0.85)** | **+0.004x (z +0.82)** | **+2.5 (z +0.74)** | **+1.14** |

Re-testing the **post-tuning compound bundle** (`siege-assault-turn-solver` +
`timing-push-upgrade-wave`) on `rhai-5-live-science` (64 paired maps, seeds
`92100000..92100063`):

- **Composite verdict:** **`helps` (`Comp z = +0.82`)**, recovering from `-0.28`
  pre-tuning.
- **Score ratio:** **0.707x -> 0.777x (`+0.071x`, 95% CI `[+0.026, +0.114]`,
  `z = +3.05`, `P(beneficial) = 99.8%`)**.
- **Foreign cities captured:** **0.58 -> 0.86 (`+0.28`, `P(beneficial) = 92.0%`)**,
  with cities lost at t100 **-0.02** (`0.38 -> 0.36`) and win rate statistically
  neutral on the peaceful Science lane (`53.1%` vs `54.7%`, `z = -0.38`).

## 4. What these games support

Keep the five rules opt-in. The tactical pair took more cities, but won
34 of 64 Science games against 35 for the baseline. The second Science run
reused the original maps. The 480 CPL seats shared 48 games, and the largest
positive win statistic for any of these rules was z = 0.84. Neither the
individual rules nor the pair have the required win confirmation.

The Hot Seat and large-table defaults therefore return to the lists before
#13108. The four sequential rules remain available on the live screen.
Before enabling a rule by default, use the [paired confirmation procedure](../DEITY_GENE_SCREEN.md)
on fresh maps for both `rhai-5-live-whole` and `rhai-5-live-science`.
Each affected shape needs two blocks of at least 150 maps and a
`confirmed-helps` result. Check simultaneous initiative on a simultaneous
table as well, since a sequential turn cannot exercise that rule.

### Original deployment in #13108 (superseded)

- **`deploy/large-table-force-on.txt` (8+ player tables & Series 5):** enabled
  four ten-seat rules — `simultaneous-turn-initiative`,
  `timing-push-upgrade-wave`, `siege-assault-turn-solver`, and
  `magnus-chop-and-cluster-diamonds`.
- **`deploy/hotseat-force-on.txt` (Hot Seat & Single Player):** enabled the
  tactical pair `siege-assault-turn-solver` and
  `timing-push-upgrade-wave`.
- **`deploy/live-screen-rules.txt` (six-player live Civ 6 ladder A/B menu):**
  registered `siege-assault-turn-solver`, `timing-push-upgrade-wave`,
  `magnus-chop-and-cluster-diamonds`, and the tuned
  `victory-clock-critical-path` with their exact decision categories so live
  Deity games measure each rule orthogonally before six-player `live-force-on`
  promotion.
