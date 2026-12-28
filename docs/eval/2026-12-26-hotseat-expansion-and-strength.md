# Can we settle faster and still field an army on Quick?

In the eleven completed Series 2 games, CIVVIS averaged 8.30 cities and
538 military strength per seat on turn 120. The other three players averaged
8.7 cities and 641 strength. Those were Online games with both sides on
Prince. They explain the question. The comparison below uses fresh Quick
maps with Emperor opponents, so the absolute numbers cannot be compared
across the two sets.

## The Series 3 experiment

[The three existing treatments](../../deploy/experiments/quick-expansion.txt)
are an explicit experiment. The ladder and ordinary Hot Seat defaults stay
unchanged. The same choices apply to all three CIVVIS seats on every map.
None of these rules needs an opponent's identity.

- `no-city-limit` lets the cities train Settlers in parallel when the army
  can cover them. It checks whether a site will repay its cost and keeps the
  threatened front free to defend itself.
- `near-rival-deterrence` activates the existing early warning rule.
  A stronger neighbour at peace can trigger land unit training in spare
  queues. Protected Settlers keep their places. The rule stops at parity
  or the end of the opening window.
- `settler-pump-leans-on-production` asks Civ VI to favour Production while
  training a Settler in a city with at least four surplus Food and at most
  five Production. It respects the governor's existing preferences. This
  part requires a native game. The simulator measures the first two changes.

For a fresh scripted trial, set `CIVVIS_WITH` for that process to the
contents of `deploy/live-force-on.txt` followed by a newline and the trial
file. The native launcher appends its Hot Seat and individual strategy lists.
Verify the three names in each worker's opening genome record. A resumed
game must use the original game's list.

## Full games with the Quick clock

The first block used 24 matched pairs of six-player games. Each observation
is the average of the three CIVVIS seats on one map, including eliminated
seats. SE is the standard error across the 24 paired map differences.
The right column shows the three simulated opponents in the trial arm.

| Metric | Usual setup | Trial | Paired change ± SE | Opponents |
|---|---:|---:|---:|---:|
| Cities on turn 100 | 5.61 | 6.47 | +0.86 ± 0.18 | 8.08 |
| Military strength on turn 100 | 256 | 348 | +91 ± 16 | 761 |
| Cities on turn 125 | 6.82 | 7.53 | +0.71 ± 0.20 | 8.74 |
| Military strength on turn 125 | 391 | 468 | +77 ± 18 | 1,049 |
| Production on turn 125 | 113.36 | 106.87 | −6.49 ± 3.47 | 188.65 |
| Science on turn 125 | 55.52 | 45.91 | −9.62 ± 2.26 | 77.66 |
| Culture on turn 125 | 41.53 | 40.55 | −0.98 ± 1.64 | 65.54 |

At turn 125 the trial held more cities on 17 maps, tied on two and held
fewer on five. It had more military strength on 19 maps. Science suffered
on 20 maps. By the end of the games the military difference was +70 ± 58.
A CIVVIS seat won 18 games in the baseline and 19 in the trial. That result
leaves the effect on wins uncertain. The two target gaps remain substantial.

## Reproduction and limits

Use the gameplay code at `b6d9421d95` with the military trace field in
this change. First resolve the live, Hot Seat and strategy lists with
`civvis_orders` for each strategy. For each line-up, use the union of
the three resolved `treatments` arrays for the baseline. Append the three
trial names once for the other arm. Use separate files for the two
line-ups and both arms. Run the release `gene_screen` binary for each.

```sh
gene_screen --deployment-genome --games 12 --start-seed "$seed" \
  --players 6 --speed quick --turns 330 --difficulty emperor \
  --rivals firaxis-faithful --handicap rivals --rival-chairs 3 \
  --rival-war-pace 525 --rival-host-tactics --rival-mod rhai-5-live \
  --rival-live-yields --no-host-join --no-measured-pacts --assigned-lanes-stay \
  --live-genome "$genome" --target-mix "$mix" --trace --out "$output"
```

Use seed 4261200 with `religion,culture,science` and 4261300 with
`civvis,domination,diplomatic`. The proxy draws from each mix, so strategies
can repeat. Check paired seeds, civilizations, seats, targets, handicap and
the three changed bits. Read `cities` and `military` from the same trace
sample. Shortening the game changes the Settler payback calculation.
Older traces have no military observation at these turns.

These local simulations used a development binary with the added trace
observation. They model the opposing players and use native simulator
power units. The actual Series 3 games will give the host's military
strength and the result against the Workshop mod. Compare both sides at
the same turn and report Science, cities lost and victories alongside
expansion and military strength before considering any wider use.
