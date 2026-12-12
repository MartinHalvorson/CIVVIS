# CIVVIS · Hosted timing checks · 12 December 2026

This sheet updates the 15:07 UTC archive. At 15:13 UTC, [Housing #7085](https://civvis.ai/github/pull/7085) and [Last Builder job #7099](https://civvis.ai/github/pull/7099) had passed paired cost. Both were still awaiting the cargo-test workflow. The merge helper timed out on both with auto-merge off. All eight other entries in the table had merged. The last production spectator reading was `cdc8080ed5`, which predates these changes.

All ten cost jobs passed on the reviewed branches. Nine measured gameplay. The comparison tool produced no timings. The five-game benchmark found no clear CPU regression on any of the nine builds. The three-game site benchmark had wider variation. Open the job links below for the raw runs.

| Pull request and job | Head | Main median | Resolution | Main pooled | Site median | Resolution |
|---|---|---:|---:|---:|---:|---:|
| [#7071](https://civvis.ai/github/actions/runs/48973903377/job/150630788223) City rosters | `a89ce0f28c` | -0.42% | ±0.71% | -0.12% | +0.75% | ±1.07% |
| [#7077](https://civvis.ai/github/actions/runs/48981658840/job/150655782147) Finish ordinary orders | `ce0c964964` | +0.62% | ±1.08% | +0.15% | -1.21% | ±10.25% |
| [#7079](https://civvis.ai/github/actions/runs/48985716430/job/150668622688) Neutral healing | `975f3ada46` | +0.88% | ±3.66% | +0.70% | +1.83% | ±4.34% |
| [#7083](https://civvis.ai/github/actions/runs/48985963850/job/150669390122) Actual live settings | `fdbffc4fda` | +0.30% | ±1.39% | +0.24% | -3.61% | ±3.23% |
| [#7085](https://civvis.ai/github/actions/runs/48987681981/job/150676394671) Housing | `b8d6b137f1` | +0.60% | ±1.05% | +0.01% | +0.12% | ±0.35% |
| [#7090](https://civvis.ai/github/actions/runs/48982379425/job/150658009148) Unit preservation | `39658f2ab2` | -0.37% | ±1.14% | -0.25% | -0.44% | ±2.47% |
| [#7099](https://civvis.ai/github/actions/runs/48988785518/job/150678289996) Last Builder job | `446ef7d74c` | -0.35% | ±1.40% | -0.85% | +1.43% | ±4.34% |
| [#7108](https://civvis.ai/github/actions/runs/48986503024/job/150671109986) Battle solver | `c9505489ac` | -1.24% | ±2.74% | -0.27% | +0.18% | ±4.34% |
| [#7117](https://civvis.ai/github/actions/runs/48985334696/job/150667390385) Culture cards | `c0ddbc1b6c` | -0.53% | ±1.84% | -0.04% | -1.24% | ±4.06% |
| [#7121](https://civvis.ai/github/actions/runs/48986870220/job/150672265188) Comparison CLI | `26300eda23` | – | – | – | – | – |

Each timing compares the pull request with its own base. Negative values mean less CPU per completed turn. The main workload used seeds 900001–900005 with six seats on a 74 × 46 Continents map for 120 turns. The site workload used seeds 7–9 with state output every frame for 100 turns. The resolution is the benchmark's reported sensitivity on that run. The main test also treats medians within one percentage point of zero as noise. Avoid adding results across rows.

The solver had the largest main median change. The reported resolution was ±2.74%, so the hosted run cannot establish a speedup. The targeted measurements in the [study](civvis-gene-study-20261212/FINDINGS.md) exercised it in every seat. The same distinction matters for unit preservation. Its targeted CPU reduction of 6.50% came from 71 enabled seats out of 72.

The positive site medians for Neutral healing and Last Builder job fall within the reported variability. Monitor both on larger samples. These checks measure runtime only. The [paired self-play report](civvis-gene-study-20261212/index.html) covers gameplay and wins.
