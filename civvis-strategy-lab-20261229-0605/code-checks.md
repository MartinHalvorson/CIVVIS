### Checks on changes to existing decisions

Both binaries get the same genome for the same seat. Keep the original game index, leader, start, settings and five rivals. Alternate which binary plays first over groups of 16 maps. Run one game at a time. Each entry measures the change from the code in the base column. A matched game can have the same winner, yet a different duration or economy. The count of changed games excludes CPU and elapsed time. A zero difference in a small sample can mean the rule did not affect a single game.

The mixed profile opens every victory and has no seat bonus. The Science profile turns Diplomacy off and uses level 2 seat bonuses. The third profile takes the same Science setup without that assistance. These tests look for regressions. The few wins that change require particular caution.

| Change | Base | Profile | Start seed | Changed / pairs | Wins | Gained / lost | Win change (pp ± SE) | Production at 100 | CPU per turn (log %) | Elapsed per turn (log %) |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Mixed | 1865000000 | 7 / 128 | 58 → 60 | 2 / 0 | +1.56 ± 1.10 | -0.07 ± 0.10 | -1.33 ± 0.69 | -1.04 ± 0.74 |
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Mixed | 1866700000 | 10 / 256 | 112 → 111 | 0 / 1 | -0.39 ± 0.39 | +0.03 ± 0.06 | +0.43 ± 0.27 | +0.90 ± 0.48 |
| [District slots](https://civvis.ai/github/pull/12323) | `68c45f50c8` | Science | 1864300000 | 4 / 64 | 32 → 32 | 1 / 1 | +0.00 ± 2.23 | +2.12 ± 2.00 | +2.98 ± 0.71 | +3.29 ± 0.85 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Mixed | 1864200000 | 0 / 128 | 60 → 60 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -1.69 ± 0.57 | -1.30 ± 0.58 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Science | 1864400000 | 3 / 64 | 31 → 31 | 0 / 0 | +0.00 ± 0.00 | +1.72 ± 1.86 | -0.71 ± 0.78 | -0.43 ± 0.91 |
| [Machinery](https://civvis.ai/github/pull/12352) | `4302d6bf3e` | Unassisted Science | 1868400000 | 0 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -1.22 ± 0.52 | -2.28 ± 1.16 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Mixed | 1864500000 | 10 / 128 | 56 → 56 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | -0.58 ± 0.39 | -0.55 ± 0.73 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Science | 1864600000 | 26 / 128 | 62 → 63 | 1 / 0 | +0.78 ± 0.78 | -2.31 ± 3.28 | -0.39 ± 0.41 | -0.39 ± 0.70 |
| [Repair path](https://civvis.ai/github/pull/12365) | `1adc5df0a8` | Unassisted Science | 1864700000 | 9 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.49 ± 0.65 | -0.24 ± 1.13 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Mixed | 1866000000 | 1 / 128 | 60 → 60 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.34 ± 0.41 | +1.89 ± 0.73 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Science | 1866100000 | 1 / 128 | 74 → 74 | 0 / 0 | +0.00 ± 0.00 | +1.00 ± 1.00 | +0.54 ± 0.36 | +0.78 ± 0.67 |
| [Garrison](https://civvis.ai/github/pull/12380) | `c823e493a1` | Unassisted Science | 1866200000 | 0 / 64 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +0.69 ± 0.72 | +1.07 ± 1.13 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Maya | 1867300000 | 48 / 48 | 24 → 24 | 5 / 5 | +0.00 ± 6.66 | -4.76 ± 6.39 | -1.82 ± 1.60 | -1.82 ± 1.77 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Maya | 1867900000 | 46 / 48 | 24 → 23 | 9 / 10 | -2.08 ± 9.17 | -10.68 ± 7.12 | -1.37 ± 1.38 | -2.23 ± 1.75 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Nubia | 1867200000 | 48 / 48 | 16 → 21 | 9 / 4 | +10.42 ± 7.44 | -4.66 ± 5.69 | -2.24 ± 1.71 | -1.91 ± 2.04 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Nubia | 1867800000 | 48 / 48 | 24 → 22 | 6 / 8 | -4.17 ± 7.85 | +7.31 ± 5.18 | -0.88 ± 1.62 | -2.91 ± 1.98 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Mixed, Rome | 1868200000 | 0 / 16 | 10 → 10 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.99 ± 1.12 | +3.41 ± 2.33 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Science, Maya | 1867500000 | 0 / 48 | 31 → 31 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.17 ± 0.55 | +2.61 ± 1.27 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Science, Nubia | 1867400000 | 0 / 48 | 23 → 23 | 0 / 0 | +0.00 ± 0.00 | +0.00 ± 0.00 | +1.61 ± 0.62 | +2.23 ± 0.96 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Maya | 1867100000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | -3.32 ± 10.66 | +2.75 ± 1.18 | +4.21 ± 1.52 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Maya | 1867700000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +4.13 ± 9.62 | +0.55 ± 1.85 | +1.23 ± 2.00 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Nubia | 1867000000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +9.71 ± 6.55 | -1.13 ± 1.51 | -1.28 ± 1.94 |
| [Opening Archer](https://civvis.ai/github/pull/12404) | `c2581a8335` | Unassisted Science, Nubia | 1867600000 | 48 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +5.24 ± 7.25 | +3.98 ± 1.44 | +3.34 ± 2.07 |
| Six corrections | `c2581a8335` | Mixed | 1870800000 | 7 / 64 | 27 → 26 | 0 / 1 | -1.56 ± 1.56 | -0.62 ± 0.62 | +0.38 ± 0.60 | -0.34 ± 1.14 |
| Six corrections | `c2581a8335` | Science | 1871000000 | 12 / 48 | 24 → 23 | 0 / 1 | -2.08 ± 2.08 | +0.00 ± 0.00 | -1.62 ± 0.82 | -0.69 ± 1.10 |
| Six corrections | `c2581a8335` | Unassisted Science | 1870900000 | 6 / 48 | 0 → 0 | 0 / 0 | +0.00 ± 0.00 | +0.47 ± 0.52 | -1.07 ± 0.66 | -0.70 ± 1.17 |
