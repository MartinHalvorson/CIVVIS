### Should the first Trader cost Gold or a build?

Herson buys a first Trader in the opening guide. One CIVVIS rule spends Gold on a Trader when a route is empty. Another reserves time in a city queue. The rules can overlap. Remove each from the same live mixed list at `e70964e73e`. Leave the other in place. A city can still buy or train a Trader. The queue rule also affects Settler replacement and trade during war.

Keep the 144-map pilot from seed 1868900000 separate from the two fresh blocks of 300 at 1870400000 and 1870500000. For each map, find the first ten-turn snapshot from turn 10 to 100 with a route. Use 110 if none has one. This captures delays and failures to start. A route that ends between snapshots may never appear.

| Trial | Rule removed | Wins by block | Switched to win / loss | Win change, points | Delay, turns | Route seen by 40, points | Defeat by 100, points |
|---|---|---|---:|---:|---:|---:|---:|
| Pilot | Gold | 65 → 59 | 5 / 11 | −4.17 ± 2.77 | +6.25 ± 1.25 | −11.81 ± 2.70 | +0.00 ± 0.00 |
| Pilot | Queue | 65 → 73 | 21 / 13 | +5.56 ± 4.04 | +15.42 ± 1.78 | −23.61 ± 3.94 | +0.00 ± 0.00 |
| Repeat | Gold | 133 → 145, 117 → 111 | 43 / 37 | +1.00 ± 1.49 | +7.18 ± 0.64 | −15.83 ± 1.49 | +0.00 ± 0.00 |
| Repeat | Queue | 133 → 138, 117 → 112 | 62 / 62 | +0.00 ± 1.86 | +13.95 ± 0.84 | −26.83 ± 1.81 | +0.00 ± 0.00 |

| Trial | Rule removed | Turn | Active routes | Production | Population | Science | Culture |
|---|---|---:|---:|---:|---:|---:|---:|
| Pilot | Gold | 60 | −0.08 ± 0.03 | +1.24 ± 0.59 | +0.23 ± 0.20 | +0.23 ± 0.31 | +0.48 ± 0.23 |
| Pilot | Gold | 100 | −0.05 ± 0.07 | +0.62 ± 1.98 | +0.38 ± 0.68 | +0.46 ± 0.99 | +0.09 ± 0.74 |
| Pilot | Queue | 60 | −0.50 ± 0.07 | −1.45 ± 0.53 | −0.37 ± 0.17 | −0.11 ± 0.31 | +0.28 ± 0.26 |
| Pilot | Queue | 100 | −0.40 ± 0.09 | +0.45 ± 1.99 | −0.03 ± 0.65 | +0.85 ± 1.19 | +0.77 ± 0.85 |
| Repeat | Gold | 60 | −0.13 ± 0.02 | −0.15 ± 0.21 | −0.16 ± 0.09 | −0.12 ± 0.11 | −0.21 ± 0.11 |
| Repeat | Gold | 100 | −0.13 ± 0.04 | −1.27 ± 0.83 | −0.40 ± 0.28 | −0.85 ± 0.44 | −0.61 ± 0.38 |
| Repeat | Queue | 60 | −0.46 ± 0.03 | −1.14 ± 0.30 | −0.16 ± 0.10 | +0.18 ± 0.16 | +0.11 ± 0.15 |
| Repeat | Queue | 100 | −0.35 ± 0.05 | −1.29 ± 1.13 | −0.57 ± 0.35 | +0.19 ± 0.60 | −0.87 ± 0.45 |

Both tables give changes after removal. The two alternatives use a common control on each map.
