# Compare FFA openings from the same seat

Run an offline review **after** play. Keep saves, full boards, seeds,
skill evidence, consent and results in a private directory outside the
repository. Never feed review output to a player during a game. Keep
network play on hold.

```sh
python3 -m tools.civ6_control.ffa_openings "$private/pairs.jsonl"
python3 -m tools.civ6_control.ffa_openings "$private/pairs.jsonl" --summary
```

Pass the simulator's paired `civvis-ffa-1` JSON Lines directly. Separate
files with one object per arm work too. A pair needs a `reference` and
`candidate`. A third arm named `baseline` can capture an older controller
against the same reference. Use each arm once per board and condition.

The audit checks the full opening digest, recomputes the simulator's
settings digest, and matches the first observation, map, seed, seat,
leader, civilization, lineup and nine opposing players. Use the same
roster in both arms. A shared seed or a similar screenshot is insufficient.
The full state itself stays with the game runner. Retain its original
outputs so the reported opening digest can be checked by replay.

## Find a change to test

1. Read `first_gap`. It flags the earliest common observation with a
   shortfall of one city, one citizen, or at least 10% and one point of
   production, science or culture. It reports candidate minus reference.
   Check military, lost cities, scouting contacts and Settlers in
   `context_delta` when present. A delayed city can reflect a defended raid.
2. Inspect `first_decision` and the changes preceding the gap. The tool
   compares actual choices by turn and kind. Different ordering on a
   simultaneous turn has no effect. Observations precede orders, so an
   order on turn 30 cannot explain a turn 30 gap. `first_by_kind`
   also shows each category's earliest differing choices up to the
   common horizon. Use it to compare Governors, dedications or policies
   when an earlier research difference obscures them. These observations
   suggest hypotheses to test and cannot establish causation.
3. Check `milestone_changes` for exact timing differences such as the
   second settlement, first route or Feudalism. A null turn means that
   event was unobserved by `last_common_turn`. A missing milestone log
   leaves the whole comparison null.
4. With town records, `sites` splits the production delta between common
   locations and sites present in only one arm. It lists the three largest
   drops on shared sites with the build queues. Changed locations include
   captures and relocations. Check city losses before treating them as
   expansion opportunities.
5. Change one choice or one complete opening plan. Replay on development
   boards with identical limits. Inspect turns 30, 50 and 80 separately.
   `deficit_closed` is the reduction from the baseline shortfall to the
   candidate shortfall, each floored at zero. A surplus in one yield
   cannot offset a loss in another.

The summary keeps conditions separate, including the map, roster,
opponents, refusal setting, agents and type of reference. It gives paired
median changes with observation counts, including the production split
when sites are available. `preceding_change_counts` counts how often a
kind of decision differed before the first shortfall. Count each kind
once per opening, even if it recurs. Missing checkpoints remain missing.
Only completed simulator pairs with coherent winners count toward
`gained_first`, `lost_first`, `both_first` or `neither_first`. An abort
withholds both the result and the pair's summary metrics. A partial run
can supply opening observations. Check forced orders, dropped actions,
unplanned seats and eliminations across the entire game in `order_counts`.
Those counts alone cannot attribute a missed order to the focal player.
Check `identical_traces` before crediting a variant. Two named agents can
produce exactly the same recorded decisions, samples, towns and milestones
throughout the supplied run. This comparison cannot see unlogged actions.

## Private human exercises

Use only authorized material. A simulator arm is always a control,
regardless of its name. To compare a person and controllers in the same
host, give the review a private study JSON file. Every file reference is
an object like `{"file":"turn1.Civ6Save","sha256":"…"}` with a relative
path below the study directory and 64 lowercase hexadecimal digits.

| Study field | Required material |
| --- | --- |
| `format`, `scope` | `civvis-ffa-study-1` and `private-ffa-opening-review` |
| `participant` | The reference player's private pseudonym |
| `opening` | Reference to the original unplayed save used in every arm |
| `rules` | Reference to the exact settings JSON including the host version, mods and lobby options |
| `consent` | Reference to permission covering this participant, exercise and use |
| `skill` | Optional separate evidence of this person's FFA record |
| `captures` | Array of references to each seat's capture JSON |

Review the evidence manually. File checks detect substitutions and
missing material. They cannot authenticate a person, their standing,
the permission's contents or the recording process. A skill file is a
separate evidence category. No human result receives a simulated win.

Each capture describes **one focal seat**. Use `format` set to
`civvis-ffa-capture-1`, `arm` as above, and `pilot` set to `human` for
the reference or `controller` for either comparison. Include the following.

* `agent` identifies the participant or controller version. `seat` is
  zero-based. `roster` lists the ten player identifiers in seat order.
  `leaders` holds the ten Firaxis leader IDs. Include `map`, `leader`
  and `civ` for the seat.
* `start_id` and `rules_id` are the verified save and rules file hashes.
  Include the decoded rules as `settings`. The current exercise requires
  ten majors, player observation, independent simultaneous turns, Online
  speed, Prince, zero bonuses at all ten seats and `terms` set to
  `cpl-ffa`. Record actual settings. Exclude incompatible captures.
* `samples` starts with turn 1 before decisions and proceeds in increasing
  turn order. Each entry contains `turn`, `cities`, `pop`, `raw_prod`
  (sum of current city production), `sci` and `cul` (rates per turn).
  Capture at least 1, 10, 20, 30, 40, 50, 60, 70 and 80 when reached.
* `decisions` lists successful actions in turn order, each with `turn`
  and strings `kind` and `choice`. Keep coordinates in the same system.
  Optional `towns` covers all sampled cities with `turn`, `pos`,
  `production`, `pop` and optional `building`. Optional `milestones`
  maps each observed event to the first turn it was present.
* Optional `clock` has one record per turn from 1 through 79 with integer
  `turn`, `elapsed_ms`, `limit_ms` and `missed_defenses`. Record missed
  defenses from a review of time-critical defensive opportunities.
  Leave the clock absent when evidence is unavailable.

`narrowed_without_widening` is evaluated only on full three-arm openings
with matched turn limits, no overruns, no extra total candidate time
versus baseline and no missed candidate defenses. A positive result
requires at least one smaller deficit and no larger one across all 15
checkpoint measurements. Missing evidence yields null.

## Reserve fresh starts

Before tuning, set aside the maps and leaders for the final exercise.
Before opening the reserved games, lock a plan with format
`civvis-ffa-holdout-1`. Its `development` array contains file references
for every development trace or study, using the receipt form above.
Its `cases` array lists the exact intended exercises.

Each case includes `map`, `leader`, `seat`, `rules_id`, `leaders`, the
reference `roster`, `refuse` (null, `pacts`, `luxuries` or `both`) and
`agents` mapping each arm to its fixed player or build identifier.
Include the private operator's `seed` for a simulated game or `start_id`
for a saved human exercise. Use a unique version identifier per controller
and retain the corresponding build separately. Record the SHA-256 of
the plan independently before play.

```sh
python3 -m tools.civ6_control.ffa_openings "$private/reserved.jsonl" \
  --holdout "$private/plan.json" --expect "$recorded_sha256"
```

The audit requires the whole planned set. It rejects a reused seed or
board, a map in development, or a focal leader seen at any development
seat. No case may be silently replaced. A declared holdout only checks
the submitted records. It cannot prove registration time or detect an
unreported run. Retain partial games and review each missing checkpoint.
