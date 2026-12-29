### How close the simulations come to the recorded economy

At turn 60 the seven recorded Science seats had a median of four cities, 19 citizens and 39.4 Production. On the assisted Science profile the corresponding medians are seven, 39.5 and 177.0. This gap grows. The level 2 bonus can change which bottlenecks matter.

| Turn 100, seats still playing with a city | Observed / started | Cities | Citizens | Production | Science | Culture | Routes | Production per citizen |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Recorded Deity, all targets | 37 / 40 | 7 | 39 | 105.7 | 43.3 | 36.8 | 2 | 2.9 |
| Simulated mixed | 516 / 600 | 6 | 37 | 91.1 | 41.6 | 31.4 | 3 | 2.5 |
| Recorded Deity, Science | 6 / 7 | 7.5 | 47.5 | 122.5 | 68.3 | 45.5 | 3.5 | 3.3 |
| Simulated Science without the seat bonus | 55 / 64 | 5 | 38 | 95.1 | 47.5 | 26.4 | 3 | 2.6 |
| Simulated Science with the seat bonus | 596 / 600 | 9 | 82 | 529.9 | 189.9 | 118.7 | 7 | 6.3 |

Each column is a median across games. Calculate Production per citizen within each game first. The recorded entries use the 40 available histories in the 42-game cohort. The mixed and assisted rows use the baseline arms of the two Industrial Zone checks below. The unassisted row uses the 32-map baseline batches starting at 1862920000 and 1862925000, with the same list of 647 rules, at revisions `5edb512d6e` and `765837a484` respectively. Select the Science profile and omit `--seat-cheat-level 2` from the generated game arguments. These are different cohorts. This comparison describes the scale of the economies and cannot measure the effect of a single rule.
