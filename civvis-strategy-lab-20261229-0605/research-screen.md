### Which rules close the early research gap?

The largest increase in completed technologies at turn 60 came from letting Campuses and Libraries go ahead of other claims. In the 72-map assisted Science pilot from 1862905000 at `5edb512d6e`, 39 seats knew more technologies, 14 knew fewer and every seat still had a city. The time saved came at the cost of growth and defence. Wins went from 38 to 35, with four gains and seven losses.

| Turn | Pairs | Technologies | Cities | Population | Science | Production | Military |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 40 | 72 | +0.42 ± 0.12 | −0.22 ± 0.08 | −0.18 ± 0.22 | +6.95 ± 0.97 | −2.15 ± 1.16 | −11.03 ± 4.88 |
| 60 | 72 | +1.21 ± 0.26 | −0.36 ± 0.14 | −2.00 ± 0.49 | +6.70 ± 2.17 | −19.61 ± 4.20 | −41.29 ± 13.30 |
| 100 | 72 | −0.12 ± 0.37 | −0.43 ± 0.19 | −7.51 ± 1.60 | −9.23 ± 6.99 | −55.65 ± 19.91 | −12.46 ± 27.81 |

This comparison emerged from looking across all 103 contrasts. Take the paired difference in the seat’s completed technologies at turn 60. Every game with both counts enters. There were 0 pairs without both. For each contrast, compare the absolute sum to all ways of assigning plus or minus signs to those magnitudes. The two-sided probability assumes exchangeable signs under no effect. Apply Holm’s correction across this one outcome, retaining repeated controls and inert tests. The following comparisons have an adjusted probability below 0.05.

| Trial | Change | Techs at 60 | Both still hold cities | Net seats with a city | Adjusted p |
|---|---|---:|---:|---:|---:|
| armed-whole | Remove outgunned-seat-opens-armed | +0.25 ± 0.05 | +0.27 ± 0.05 | -6 | 2.168e-05 |
| early-scout | Add science-campus-and-library-pass-the-claims | +1.21 ± 0.26 | +1.21 ± 0.26 | +0 | 0.001436 |
| armed-unassisted | Remove outgunned-seat-opens-armed | +0.41 ± 0.10 | +0.47 ± 0.10 | -2 | 0.004185 |
| feud-science | Add science-feudalism-for-builders | -0.14 ± 0.04 | -0.14 ± 0.04 | +0 | 0.04467 |

The fourth column restricts the mean difference to maps on which both seats held a city. A rule can change whether a seat qualifies. The fifth column includes all pairs. None of the repeated rule tests gained a full technology on average, gained in both blocks and kept as many seats alive with a city. The search is exploratory. Neither a small probability here nor a better technology count proves a victory benefit. See `technology-60.csv` for all contrasts.
