## Tests against five simulated Deity rivals

The first tests ask which decisions deserve further study. They run at `5edb512d6e` on the `rhai-5-live-science` profile, with a Science target and Diplomatic victory disabled. The seat gets the profile's level 2 bonus. This produces enough wins to compare choices. The live seat plays without that advantage. All simulations use the 280 rival victory pace.

Each row changes one rule on the live Science list of 647. Changes below are relative to that list, so removing a rule reverses the comparison in an ON-minus-OFF report. A gain is a baseline loss that becomes a win. A loss is a win that goes away. Standard errors use the sample standard deviation of those paired differences divided by the square root of the map count. The last three columns show mean differences by turn 100. The rows share baselines. Searching several choices can give large apparent effects by chance.

For each table, take `N` and `SEED` from the heading. Set `TAGS` to its comma-separated rule names and `DIR` to an empty directory.

```sh
python3 tools/deity_gene_screen.py run --hosted --mode paired \
    --profile rhai-5-live-science --baseline-genome live-science \
    --games "$N" --start-seed "$SEED" --genes "$TAGS" --work-dir "$DIR"
```

### 72 maps from seed 1862905000

The same baseline won 38 of 72 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to the live Science list | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|
| Add `builder-charge-window` | 38 | 1 / 1 | +0.0 ± 2.0 | +2.7 | +1.4 | -0.04 |
| Remove `trade-growth-to-district` | 36 | 0 / 2 | -2.8 ± 2.0 | +10.2 | -1.2 | +0.00 |
| Remove `magnus-follows-settlers` | 37 | 0 / 1 | -1.4 ± 1.4 | +1.7 | +0.3 | +0.00 |
| Add `prod-tiles-call-the-builders` | 40 | 5 / 3 | +2.8 ± 3.9 | -2.1 | +3.2 | +0.14 |
| Add `gold-buys-the-opening-builder` | 35 | 4 / 7 | -4.2 ± 4.6 | +2.3 | -6.2 | +0.03 |
| Add `science-campus-and-library-pass-the-claims` | 35 | 4 / 7 | -4.2 ± 4.6 | -55.7 | -9.2 | +0.10 |
| Remove `trade-district-before-the-library` | 38 | 1 / 1 | +0.0 ± 2.0 | +0.8 | +0.2 | +0.01 |

### 96 maps from seed 1862915000

The same baseline won 54 of 96 maps. Each comparison uses the same seats and five rivals on the same maps.

| Change to the live Science list | Wins | Gained / lost | Win change (pp ± SE) | Production | Science | Cities lost |
|---|---:|---:|---:|---:|---:|---:|
| Remove `science-seat-monuments` | 42 | 6 / 18 | -12.5 ± 5.0 | -24.1 | -19.3 | -0.05 |
| Remove `science-seat-campus-before-the-settler` | 51 | 3 / 6 | -3.1 ± 3.1 | -5.6 | -7.8 | -0.03 |
| Add `science-road-earns-its-eurekas` | 54 | 0 / 0 | +0.0 ± 0.0 | -0.3 | +1.0 | +0.00 |
| Remove `science-road-builds-its-eurekas` | 54 | 0 / 0 | +0.0 ± 0.0 | +0.0 | +0.0 | +0.00 |
| Remove `science-specializes-earlier` | 52 | 4 / 6 | -2.1 ± 3.3 | +0.8 | +0.4 | +0.00 |
| Add `science-seat-appoints-pingala-first` | 52 | 10 / 12 | -2.1 ± 4.9 | +16.3 | +4.9 | -0.07 |
| Add `science-seat-writes-first` | 50 | 5 / 9 | -4.2 ± 3.9 | -2.8 | -6.7 | -0.06 |

The Monument test illustrates the cost of dropping early Culture. Removing the existing Science preference lost 18 wins and gained six. Rival Science wins rose from 31 to 41. Rushing both the Campus and Library past other claims also gave up production, even on the assisted seat. Neither test suggests that every city should start the same building. Only one of 72 recorded games changed when Magnus stopped following Settlers. That test says little about Magnus elsewhere.
