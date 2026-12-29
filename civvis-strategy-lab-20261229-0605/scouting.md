## Tests against five simulated Deity rivals

The first tests ask which decisions deserve further study. The `rhai-5-live-science` profile targets Science with Diplomatic victory disabled. The seat gets the profile's level 2 bonus. This produces enough wins to compare choices. The live seat plays without that advantage. The mixed profile uses `rhai-5-live-whole` with all victories on and no seat bonus. Both profiles use the 280 rival victory pace.

Each row changes one rule or one version on the live Science list of 647 or the shared list of 635. Changes below are relative to that list, so removing a rule reverses the comparison in an ON-minus-OFF report. A gain is a baseline loss that becomes a win. A loss is a win that goes away. Standard errors use the sample standard deviation of those paired differences divided by the square root of the map count. Changed counts pairs that differ in at least one recorded game field after excluding time, genome and index. A recorded difference can occur without a win changing. The last three columns show mean differences by turn 100. The rows share baselines. Searching several choices can give large apparent effects by chance.

For each table, take `N` and `SEED` from the heading. For mixed maps set `PROFILE=rhai-5-live-whole` and `BASE=live`. For Science maps set `PROFILE=rhai-5-live-science` and `BASE=live-science`. Set `TAGS` to its comma-separated rule names and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile "$PROFILE" --baseline-genome "$BASE" \
    --games "$N" --start-seed "$SEED" --genes "$TAGS" --work-dir "$DIR"
```

### 72 Science maps from seed 1862905000 on `5edb512d6e`

The baseline won 38 of 72 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `builder-charge-window` | 37 | 38 | 1 / 1 | +0.0 ± 2.0 | +2.7 | +1.4 | -0.04 |
| Remove `trade-growth-to-district` | 32 | 36 | 0 / 2 | -2.8 ± 2.0 | +10.2 | -1.2 | +0.00 |
| Remove `magnus-follows-settlers` | 1 | 37 | 0 / 1 | -1.4 ± 1.4 | +1.7 | +0.3 | +0.00 |
| Add `prod-tiles-call-the-builders` | 56 | 40 | 5 / 3 | +2.8 ± 3.9 | -2.1 | +3.2 | +0.14 |
| Add `gold-buys-the-opening-builder` | 56 | 35 | 4 / 7 | -4.2 ± 4.6 | +2.3 | -6.2 | +0.03 |
| Add `science-campus-and-library-pass-the-claims` | 70 | 35 | 4 / 7 | -4.2 ± 4.6 | -55.7 | -9.2 | +0.10 |
| Remove `trade-district-before-the-library` | 7 | 38 | 1 / 1 | +0.0 ± 2.0 | +0.8 | +0.2 | +0.01 |

### 96 Science maps from seed 1862915000 on `5edb512d6e`

The baseline won 54 of 96 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `science-seat-monuments` | 90 | 42 | 6 / 18 | -12.5 ± 5.0 | -24.1 | -19.3 | -0.05 |
| Remove `science-seat-campus-before-the-settler` | 40 | 51 | 3 / 6 | -3.1 ± 3.1 | -5.6 | -7.8 | -0.03 |
| Add `science-road-earns-its-eurekas` | 7 | 54 | 0 / 0 | +0.0 ± 0.0 | -0.3 | +1.0 | +0.00 |
| Remove `science-road-builds-its-eurekas` | 0 | 54 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `science-specializes-earlier` | 96 | 52 | 4 / 6 | -2.1 ± 3.3 | +0.8 | +0.4 | +0.00 |
| Add `science-seat-appoints-pingala-first` | 95 | 52 | 10 / 12 | -2.1 ± 4.9 | +16.3 | +4.9 | -0.07 |
| Add `science-seat-writes-first` | 60 | 50 | 5 / 9 | -4.2 ± 3.9 | -2.8 | -6.7 | -0.06 |

### 120 Science maps from seed 1864000000 on `5edb512d6e`

The baseline won 65 of 120 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `colonization-earns-its-slot-2` | 48 | 65 | 3 / 3 | +0.0 ± 2.0 | -1.3 | +0.0 | +0.02 |
| Remove `retainers-prices-the-coming-garrisons` | 18 | 65 | 1 / 1 | +0.0 ± 1.2 | +0.7 | +0.1 | +0.00 |
| Remove `retainers-leads-an-amenity-crisis` | 41 | 64 | 3 / 4 | -0.8 ± 2.2 | +2.6 | +2.7 | -0.04 |
| Remove `expansion-hall-district` | 8 | 65 | 0 / 0 | +0.0 ± 0.0 | -0.7 | -0.2 | -0.03 |
| Remove `builders-improve-the-worked-for-production` | 110 | 63 | 4 / 6 | -1.7 ± 2.6 | -1.2 | -0.1 | +0.00 |
| Add `science-ladder-takes-the-merchant-republic` | 0 | 65 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `medina-yields-to-the-amenities` | 32 | 66 | 2 / 1 | +0.8 ± 1.4 | +0.1 | +0.3 | +0.00 |

### 144 Science maps from seed 1865300000 on `5edb512d6e`

The baseline won 62 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `science-denial-trains-spies` | 140 | 66 | 12 / 8 | +2.8 ± 3.1 | +4.0 | +1.7 | -0.01 |
| Add `first-pad-calls-the-builders` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `chop-feeds-the-space-race` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `trade-production-to-launch` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `revealed-launch-tech-takes-the-slot` | 0 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `expansion-best-idle-city-2` | 7 | 60 | 0 / 2 | -1.4 ± 1.0 | +1.0 | +0.3 | +0.00 |
| Add `eureka-chasing-builder-2` | 3 | 62 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |

### 144 Science maps from seed 1865500000 on `5edb512d6e`

The baseline won 73 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Add `production-first-crews-repair-and-synergize` | 144 | 75 | 18 / 16 | +1.4 ± 4.1 | -7.7 | +2.8 | +0.01 |
| Replace `connect-the-luxury` with `connect-the-luxury-2` | 59 | 74 | 9 / 8 | +0.7 ± 2.9 | +0.9 | -5.4 | -0.01 |
| Remove `food-focus-grows-the-small-city` | 0 | 73 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `aqueduct-claims-the-capped-queue` | 51 | 74 | 5 / 4 | +0.7 ± 2.1 | -6.5 | -1.3 | +0.00 |
| Remove `granary-claims-the-bound-queue` | 102 | 77 | 13 / 9 | +2.8 ± 3.3 | -9.1 | -3.3 | -0.01 |
| Remove `amenity-stages-match-the-shortage` | 27 | 75 | 3 / 1 | +1.4 ± 1.4 | -0.9 | -0.2 | +0.01 |
| Remove `retainers-garrison-the-short-cities` | 34 | 72 | 2 / 3 | -0.7 ± 1.6 | +2.7 | -1.3 | -0.01 |

The baseline lost to Religion on turn 99 at seed `1865500082`. All 144 outcomes count. The three turn 100 columns have 143 matched observations.

### 144 mixed maps from seed 1865400000 on `5edb512d6e`

The baseline won 61 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `expansion-best-idle-city-2` | 7 | 60 | 0 / 1 | -0.7 ± 0.7 | +0.1 | +0.0 | +0.00 |
| Remove `science-drive-answers-the-launch` | 5 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `science-denial-trains-spies` | 70 | 60 | 2 / 3 | -0.7 ± 1.6 | -0.0 | +0.0 | +0.00 |
| Add `tower-assault` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `siege-train-upgrades-first` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Add `safe-capital-yields-the-falling-city` | 0 | 61 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `campus-unlock-every-lane` | 56 | 64 | 8 / 5 | +2.1 ± 2.5 | -0.1 | -1.2 | -0.01 |

### 144 mixed maps from seed 1868300000 on `e70964e73e`

The baseline won 67 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `outgunned-seat-opens-armed` | 144 | 62 | 21 / 26 | -3.5 ± 4.8 | +2.4 | +2.6 | +0.08 |
| Remove `early-archers` | 72 | 65 | 9 / 11 | -1.4 ± 3.1 | +0.9 | -0.8 | +0.08 |
| Add `capital-archers-before-the-surprise-2` | 98 | 62 | 8 / 13 | -3.5 ± 3.2 | +2.2 | +1.6 | -0.06 |
| Remove `one-upgrade-lifts-every-city` | 138 | 71 | 19 / 15 | +2.8 ± 4.1 | +0.1 | -0.3 | -0.05 |
| Add `frontier-walls-read-the-massing` | 4 | 67 | 0 / 0 | +0.0 ± 0.0 | +0.0 | -0.0 | +0.00 |
| Remove `parity-upgrades-before-it-buys-2` | 59 | 65 | 4 / 6 | -1.4 ± 2.2 | +0.1 | +0.1 | -0.01 |
| Add `defenders-keep-the-city-in-reach` | 0 | 67 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |

The three turn 100 columns include only pairs with both observations. Their sample sizes range from 143 to 144.

### 144 mixed maps from seed 1868900000 on `e70964e73e`

The baseline won 65 of 144 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to live rules | Changed | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|---:|
| Remove `early-route-feeds-production` | 106 | 63 | 10 / 12 | -1.4 ± 3.3 | -1.9 | -0.3 | -0.10 |
| Remove `gold-buys-the-backlog-builder` | 36 | 63 | 1 / 3 | -1.4 ± 1.4 | +0.1 | +0.6 | +0.01 |
| Remove `gold-buys-the-idle-trader` | 77 | 59 | 5 / 11 | -4.2 ± 2.8 | +0.6 | +0.5 | -0.01 |
| Remove `trader-fills-the-idle-route` | 126 | 73 | 21 / 13 | +5.6 ± 4.0 | +0.4 | +0.8 | -0.08 |
| Remove `trade-route-network` | 8 | 65 | 0 / 0 | +0.0 ± 0.0 | -0.1 | +0.0 | +0.01 |
| Remove `commercial-hub-in-the-strategic-queue` | 59 | 67 | 4 / 2 | +1.4 ± 1.7 | -0.8 | -0.3 | +0.03 |
| Remove `trade-district-follows-the-campus` | 17 | 65 | 0 / 0 | +0.0 ± 0.0 | +0.3 | +0.3 | -0.03 |

The Monument test illustrates the cost of dropping early Culture. Removing the existing Science preference lost 18 wins and gained six. Rival Science wins rose from 31 to 41. Rushing both the Campus and Library past other claims also gave up production, even on the assisted seat. Neither test suggests that every city should start the same building. Only one of 72 recorded games changed when Magnus stopped following Settlers. That test says little about Magnus elsewhere.
