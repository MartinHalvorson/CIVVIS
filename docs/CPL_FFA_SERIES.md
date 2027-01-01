# Compare two FFA players across many starts

Use the private simulator to measure first places. The comparison changes one
seat and keeps the other nine players, map, leaders, rules and opening fixed
within each pair. A result measures play against that field of computer players.
A human match requires a separate, authorized setup.

## Start with a control

Build a local CLI that supports `civvis ffa`. Choose a new private directory
outside the repository. The commands below use a short control with the same
strategy on both sides. The reviewer permits only planning time to differ.

```sh
cargo build --locked --profile games --bin civvis
binary=target/games/civvis
study="$private/check"
key=$(python3 -m tools.civ6_control.ffa_series prepare "$study" "$binary" \
    --candidate jack --seed 1140200 --pairs 2 --through 30)
echo "$key"
python3 -m tools.civ6_control.ffa_series play "$study" "$binary" --expect "$key"
python3 -m tools.civ6_control.ffa_series review "$study" --expect "$key"
```

For a full series, use another directory, a fresh seed range, a different
`--candidate` and no `--through`. The default `--reference` is Jack. Keep
the printed digest with the planned number of pairs and the hypothesis
**before** playing. The plan records the executable's SHA-256 and every
fixture. A saved digest checks that a plan still matches. It cannot prove
when a plan was made or whether a start was used elsewhere.

The runner uses one job unless given `--jobs N`. Repeat the same play
command to resume with that build. Completed pairs are checked and skipped.
Each pair gets one numbered JSON Lines file, readable by the
[opening reviewer](CPL_FFA_OPENINGS.md). Interrupted attempts and failures
leave a `.partial` file and any stderr. Inspect and report them. After a
successful retry the raw outcomes remain available, but the incomplete
attempt keeps the overall verdict open. A changed build needs a new series.

## Conditions to compare separately

Every ten consecutive fixtures starting at the beginning of a block cover
ten map scripts and all ten seats. Every hundred cover all map and seat
combinations. The map order shifts every twenty fixtures. Over two hundred
fixtures, each arm runs first once at each combination of map and seat.
Seat order rotates within the selected field. An announced
opponent in the public pressure draft replaces the player in that seat,
even when the field already has raiders. Keep fresh confirmation games
separate from development and control games.

The pressure exercises require a CLI with the `ffa-raid` opponent. The
practice field requires `ffa` as a player. Builder review requires the
replay option. Those features are part of the
[practice players change](https://civvis.ai/github/pull/12478).
With an older CLI, run the control above before committing to a series.

| Option at preparation | Exercise |
| --- | --- |
| `--field mixed` | Rotate among three mixes, including all nine deployment strategies in the first. This is the default. |
| `--field industry` | Alternate four or five production specialists with science specialists. |
| `--field pressure` | Face two independent raiders and seven regular rivals. |
| `--field practice` | Face nine copies of the FFA practice player. |
| `--draft random` | Use the simulator's usual leaders. This is the default. |
| `--draft unrestricted` | Use the [draft planner](CPL_FFA_DRAFT.md) before map generation. |
| `--draft two_leader_bans` | Remove its top two leaders. |
| `--draft two_civilization_bans` | Remove both top civilizations and their other leaders. |
| `--draft public_pressure` | After the leader bans, show one opposing raider before picking and seat the pressure player there. |
| `--refuse luxuries`, `pacts` or `both` | Apply the same refusals to every player. |
| `--order-limit N` | Submit only the first N orders per major per turn. City-states use ordinary turns. |
| `--seconds-per-order N` | Give every major the same turn-based order cap. Choose 1–24 whole seconds. Incompatible with `--order-limit`. |
| `--audit-builders` | Replay committed orders to inspect the charges and jobs of newly acquired Builders. |
| `--through T` | Review openings at a cutoff without scoring a series win. |

The optional pacing exercise uses Multiplayer Helper’s regular competitive
base clock. Turns 1–5, 6–10, 11–20, 21–30, 31–50, 51–75, 76–100 and
101 onward get 30, 35, 45, 65, 70, 75, 80 and 85 seconds respectively.
Reserve one second for planning and five for overhead, then divide the rest
by N and round down. With `--seconds-per-order 5`, the first four orders
fit on turn 5 and the first five on turn 6. Cities, units, wars and measured
runtime never change the cap. Each submission and focal planning record
includes `input_limit`. This simulator exercise tests order priorities
under a fixed schedule. Human input times remain unknown.

## Read the report

* `firsts` appears only for a complete series without a cutoff. Count
  `gained` when only the candidate came first and `lost` when only the
  reference did. The two-sided exact sign test asks whether these changed
  pairs favor one side more than a fair coin would. It assumes independent
  starts. Trying many variants and choosing the best invalidates a
  confirmatory interpretation.
* `victories` counts victory types for the entire table in each arm.
  `winners` counts first places by strategy across all seats, so a frequently
  repeated strategy has more chances. `focal_victories` counts only wins by
  the measured seat by victory type. Use `firsts` for the paired test.
  `checkpoints` gives candidate minus reference for pairs reaching the same
  turn. Always read the sample sizes. Early finishes reduce later samples.
* `planning_us` pools calls for the focal seat. It excludes the host,
  interface and other players. Machine load affects it. An order cap tests
  priorities under truncation. With `--seconds-per-order` only,
  `over_one_second` counts calls exceeding the planning allowance.
* `seconds_per_submission` subtracts planning time from the estimated
  [regular turn clock](CPL_FFA_STRATEGY.md#check-how-much-time-a-plan-would-leave)
  and divides what remains by submitted orders. A timed-out turn gets
  zero. The fifth percentile describes busy turns. Turns with no
  submission or no estimate are excluded. Actual input times are unknown.
* `focal_orders` counts the measured player. Submitted orders break down
  into committed, dropped and skipped. The `rebound` count overlaps with
  those outcomes. It counts orders that needed a change of unit, city or
  other ID. For the individual orders inspect `planning[].changes`.
* `decisions` counts the [practice player](CPL_FFA_STRATEGY.md)'s
  additional orders by reason and outcome. Separate planning refusals
  and withheld orders from commitments, drops and skipped submissions.
  The review checks the reported kind, order index, any change of IDs
  and the host outcome. A committed offer alone does not imply agreement.
  These reasons cover the additional decisions only. Use `focal_orders`
  for totals across the entire planner.
* `orders` counts the whole table. `lost_seats` counts submitted plans that
  never reached the host cursor. A victory can stop a turn early, or a
  seat can be eliminated before it acts. A player appearing during
  resolution increments `unplanned_seats`. Inspect both counts alongside
  applied orders and drops. An aborted game cannot enter the results.
* With the [Builder review](CPL_FFA_STRATEGY.md#count-actual-builders),
  `builders` counts the measured seat's units by the active policy at
  creation. `changed` means the policy was different before and after that
  order. Total initial charges and completed jobs include all these groups.
  The second pass runs after play, outside the planning time.
* When the executable records `pacts` and `ages`, the reviewer also checks
  for agreements forbidden between checkpoints and inconsistent spending
  of dedication choices. Use the last observation per world era and the
  actual expiration turns for the measured seat.
* `market` groups submitted offers by intended direction, kind and outcome
  when the executable records them. The reviewer checks the measured seat's
  outbound offers against its receipts, and compares committed trades in
  both directions with the totals on the host. Proposals are separate.
  A proposal can remain unanswered.
* Inspect `forced_resolutions` for a city decision completed by the host
  after the submitted orders ran out. Counts cover the entire table.
  An extra answer has no player receipt. Check this especially when
  measuring limited inputs. The primary comparison retains every pair.
  On a scored series with such answers, `without_forced` also counts
  outcomes on the remaining pairs. Selection by what happened during
  play makes this a diagnostic only.
* Review exits with a nonzero status for missing pairs or invalid evidence.
  Missing pairs, incomplete attempts and unresolved unit separation keep
  `firsts` null. The `review` list records any fixture, arm, seat and turn
  with unconfirmed opening moves in active combat. Check
  `incomplete_attempts` separately.

Only the reviewer reads the full postgame records. Keep the plan, private
game data and seeds away from the players.
