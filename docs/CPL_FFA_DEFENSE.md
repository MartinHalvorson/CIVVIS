# Emergency defense in private FFA practice

A garrison that finishes a wounded catapult can spend the only shot
that would have stopped a city capture. This pass looks for that choice
before the ordinary controller plans the rest of its turn.

## Use

A private practice seat can call `civvis::ai::ffa_tactics::defend` on its
own planning board before `take_turn`. Pass the board, the active seat ID
and the number of inputs still available. Deduct `report.attempted`
from that allowance, including any `report.refused`. The call attempts at
most four orders. Zero switches it off. The caller controls pacing and
the turn clock.

The report counts what happened on the planning board. Another player
can still move first at simultaneous commit. Read
`SimultaneousCensus` for orders dropped there. An earlier shot can
invalidate the attacker's capture order. An earlier move can invalidate
CIVVIS's shot. Neither case grants a free retry.

## Decisions

- Read the seat's current observation after each result. Use the engine's
  legal city and ranged shots. A refused order consumes an input and sets
  aside its source and destination for this pass.
- Check whether a visible attacker could capture a city and survive the
  return blow. Allow for recovery on the observed tile before the rival
  acts. A city reduced to zero health cannot hit back. Consider a
  mobile approach to such a city from up to three tiles away.
- Estimate the damage available from independent shooters within the
  remaining inputs. Use the game's lowest roll, which is the only roll
  in the league rules. Prioritize a possible capture over a certain kill
  elsewhere. Break ties in favor of threats the available orders can stop.
  Among equally urgent responses, favor the shooter with fewer other
  targets and use city fire before spending a mobile unit's shot.
- Check visible threats to exposed settlers and builders within three
  tiles. A civilian can step directly into an adjacent friendly city with
  at least 100 HP and no visible immediate capture threat. Leave linked
  groups intact.

The pass considers enemy majors already at war. It leaves declarations,
purchases, upgrades, army movement and ending the turn to the ordinary
controller. An approaching attack is an estimate based on visible units
and remembered terrain. Earlier moves, covered approaches and coordinated
enemy attacks can change the outcome.

## Check the exchange

```sh
python3 tools/harness_share.py --only src/ai/ffa_tactics -- cargo test --profile ci --locked --lib ffa_tactics -- --nocapture
```

The tests place units on a three-major practice board. In four paired
positions a catapult at 1 HP and an adjacent attacker both stand in range
of the garrison. Each defense gets one command before the enemy attempts
to take the capital. The test replays the first command of the ordinary
`jack` controller and the emergency response separately. Both the shot
and the enemy reply use the game rules. These constructed positions
measure an immediate exchange. They give no estimate of match win rate
or performance against human opponents.
