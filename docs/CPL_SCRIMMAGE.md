# Paired practice without difficulty bonuses

Use `civvis scrimmage` to compare two AI lineups in the simulator. Each
pair plays one map twice. The civilizations, starting locations, city-states
and initial random state stay in their seats. Only the agents swap ends.

## Run a pair

Build the command once from the repository root. Both examples use agents
from the [player roster](../src/strategies.rs).

```sh
cargo build --locked --release --bin civvis
target/release/civvis scrimmage --side-a siege --side-b jack --map lakes --seed 20261228
```

For four players per side, list each team's agents in its own seat order.
Here the first game seats Siege, Swing, Foundry, Jack, Tourist, Holy,
Moonshot and Forward. In the second game Swing takes the first seat.

```sh
target/release/civvis scrimmage \
  --side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward \
  --map lakes --seed 20261228 --pairs 2 --jobs 1 > pairs.jsonl
```

The default is a single pair on Lakes with seed 0. More pairs take consecutive
seeds. One planning worker is the default. Extra workers plan seats during the
same turn. They cannot change the commit order. The command rejects unknown
agents or options, uneven sides, bonus overrides, mods and arbitrary turn limits.

Use `--inspect-starts` with the same arguments to print the initial deal
without playing. Compare `opening_balances` with the [host’s first
sample](CPL_OPENING.md) and `rules_fingerprint` with the [local
qualification](CPL_QUALIFICATION.md). Pick the seed range before comparing agents. Keep every
result, including a split pair, a draw or a flagged map. Check the exit
status and the number of records before pooling runs.

## Reuse a draft or the actual Firaxis map

Use [opening replay](CPL_REPLAY.md) to apply a recorded 4v4 draft on
generated maps with `--draft`, or to play one pair on the recorded BBM
terrain with `--opening`. Either choice accepts `--history` to check
automatic bans.

## Compare duel deadlines

The Royal Rumble and PPL Duel presets in Multiplayer Helper 1.8.0 use
[150 and 137 turns respectively](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml).
Both [disable Religious victory](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config_BBG.xml).
Religion itself remains available. The presets also differ on other settings.
Use the following comparison to study the two switches in isolation.

```sh
run_civvis_duel() {
  target/release/civvis scrimmage --side-a siege --side-b jack --map lakes --seed 20261228 "$@"
}
run_civvis_duel
run_civvis_duel --duel-no-religious-victory 250
run_civvis_duel --duel-no-religious-victory 150
run_civvis_duel --duel-no-religious-victory 137
```

Compare the first two runs for the effect of removing one victory path.
Compare the last three for the effect of a shorter game. Each plays to a
victory or the score deadline. Group results by `format` and `max_turns`.
The option selects `duel_no_religious_victory` and accepts only those
three limits. It cannot change a team match. Check the resolved
`lobby.victories` and starting positions with `--inspect-starts` first.

### Count distinct opponents

For a comparison between different agents, add `--require-distinct-duel`
to both the inspection and the game. It refuses self-play, including
aliases. Without this option intentional mirror games still work.

```sh
run_civvis_duel --duel-no-religious-victory 137 --require-distinct-duel --inspect-starts
```

The first roster name for each opening policy appears in
`lobby.duel_agents` in side A, side B order. Group by this pair and the
game settings when combining runs. The names requested for the actual
seats stay in `games[].agents`. The check compares the deployed switches,
controller, industry opening and available victory target. It does not
predict how different policies will play on a particular map.

For example, Forward uses the same expansion rule as Jack. Holy starts
with a distinct objective only when Religious victory is enabled. With
it off, both Holy and Forward play as Jack. Matching Tourist against each
of those three names would repeat one comparison.

### Isolate friendship

[PPL Duel](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L439-L471) disables
[declarations of friendship](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/sql/mph_diplomacy_no_fs.sql).
A friendship prevents a declaration of war. In this engine it is also
a prerequisite for an alliance. Use the same opponents, map, seed and
deadline in both runs.

```sh
run_civvis_duel --duel-no-religious-victory 137 --duel-pacts on
run_civvis_duel --duel-no-religious-victory 137 --duel-pacts off
```

With `off`, both seats are barred from signing friendships or alliances.
They can still trade, declare war and make peace. The switch does not
force war or reproduce all the preset's diplomacy and resource settings.
It applies to duels only and can also be used without a deadline change.

An explicit switch records `lobby.duel_pacts` and `games[].relations`.
The referee counts turns observed before planning, how many were in
contact, under a pact (including alliances), allied or at war, and the
first turn observed at war (`null` if none). A change that begins and ends
between samples can go uncounted. A forbidden pact seen at a sample or
at game end invalidates the pair. Neither agent receives the counts.
Omitting the switch preserves the regular rules and output.

### Restrict deal items

To test the [trade limits](CPL_DUELS.md#restrict-trade-separately) in
each duel, compare the same command with and without `--duel-trades`.
Only one agent per side is eligible. This option changes neither pacts
nor the turn limit.

```sh
run_civvis_duel --duel-no-religious-victory 137 --duel-pacts off --duel-trades ppl
run_civvis_duel --duel-no-religious-victory 150 --duel-pacts on --duel-trades royal-rumble
```

Check `lobby.duel_trades` for the selected rule in both the inspection
and the paired result. Omit the option for ordinary deal rules. Comparing
the two examples directly changes three settings at once.

## What gets checked

By default both formats use Ancient starts, Online speed with the full 250-turn cap,
Balanced starts, New world age, no barbarians,
disaster intensity zero, no optional game modes and all six victory paths.
One victory suffices. The mercy rule is off. Duels use BBG. Four per side
uses `cpl_practice`, which adds the six Expanded luxuries and the
[BBM wonder pool](CPL_WONDERS.md) to BBG.

Every major gets **level zero**. The command checks the actual deal for
difficulty grants, yield percentages, experience and combat strength.
Prince on its own can still grant bonuses. Each major must use the player
observation interface. Agents receive no advance announcement of opponents'
victory plans. These checks cover setup and planner configuration. They
cannot detect every possible information leak or adjudicate fair play.

Four per side uses the [Premier League Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
playing order `1 2 2 1 2 1 1 2`, Standard size and a target of 12 city-states.
A duel uses two independent seats and the smaller Duel map. Its results
belong in a separate comparison. By default both use
[simultaneous planning](SIMULTANEOUS_TURNS.md) with a fixed order of
execution. There is no live timer or race to click.

## Compare turn order

In a duel, select the same turn order as
[human practice](CPL_DUELS.md#start-a-private-game) with
`--turn-structure sequential`. Each player sees the effects of the previous
seat's actions before choosing its own moves. In simultaneous play a unit
can be lost between planning and execution. The first seat acts first in
both modes. Always keep both legs of each pair.

This example holds the map, seats and selected PPL rules constant.
Use an explicit mode in both runs to get the same combat measures.

```sh
for mode in simultaneous sequential
do
  target/release/civvis scrimmage --side-a siege --side-b jack \
    --map lakes --seed 20450000 --pairs 3 --require-distinct-duel \
    --duel-no-religious-victory 137 --duel-pacts off --duel-trades ppl \
    --turn-structure "$mode" > "duels-$mode.jsonl"
done
```

Match records by seed and `side_at_seat_zero`. Check that the deals and
rules match before comparing results. Group by `turn_structure`, and report
wins, war turns and losses by seat. A lower loss count could reflect less
time at war. The explicit choice is limited to duels. Sequential seats
always run one at a time regardless of `--jobs`.

## Review the deal and result

Each line is a JSON object. A normal run writes only complete pairs. An
inspection writes one start per seed without a `games` field.

For four per side, add `--require-clear-start` to screen both legs before
either plays. A flagged seed stays in the output with `start_accepted`
set to false, the reasons in `starts.pl6_review` and no `games` field.
Declare this choice before the run. Keep the rejected seeds in the report.
There is no automatic reroll.

| Field | How to interpret it |
|---|---|
| `format`, `seed`, `map`, `lobby`, `civs`, `teams`, `cheat_levels` | Check the actual setup. Seats and teams are numbered from zero. |
| `starts.settlers`, `starts.city_states` | Initial settler coordinates and the actual city-state count. |
| `starts.expansion` | Per-seat list of compatible city coordinates and earliest arrival turns with movement left to found. A null entry needs review. |
| `starts.pl6_review` | Four per side only. Inspect close placements, missing rings, the city-state count, teams on a single continent and excluded wonders. Inspect any flagged housing and expansion routes. |
| `games[].winner`, `winning_seat`, `victory`, `turn` | Winner A or B follows the agents across the swap. A draw has a null winner. |
| `games[].combat.by_seat` | Explicit turn order. Military units and cities lost to majors by physical seat, including the last action. `combat.units_lost_to_majors` totals both seats. |
| `games[].logged_actions` | Explicit turn order. Action log length over all players, including city-states and turn endings. |
| `games[].orders` | Simultaneous play only. All seats combined. Planned orders split into applied, dropped and unattempted. An elimination or a victory can prevent a plan from reaching execution. |
| `dropped_by_kind`, `unit_conflicts`, `forced` | The first groups rejected actions. The others count unit disagreements and compulsory choices. They can overlap with rejections and should be read separately. |
| `games[].step_refusals` | Simultaneous play only. First and later refused steps for the same unit during one seat's plan. Add both groups to recover `orders.dropped_by_kind.move`. |

A blocked route can leave several later steps out of reach. Inspect the
first refusals before counting movement mistakes. The report keeps a
separate count for spent movement, zone of control, lost units and
pending city decisions. When the engine gives only a generic refusal,
the label describes the target at execution time. An occupied tile or
a distant target need not be the cause. The totals exclude long-range
`move_to` orders. No unit identity or hidden tile is sent to a player.

In the map review, major starts within nine tiles and city-states within six
tiles are flagged, including across the horizontal seam. The first two
rings must be complete. The housing test includes Mayab and coastal
Australia. Starts at sea or later moves can require separate review.

The [same conservative test as the private host](CPL_REMAP.md) looks for
three additional sites on Lakes, both Pangaea variants, Seven Seas, Rich
Highlands and Rich Riverlands. It looks for two on the other three maps. Each route uses land only and leaves
movement to settle by turn seven. All sites for a player must be mutually
compatible with each other and the starting cities. This does not allocate
land among rivals. A failed search calls for review. The test omits
leader movement bonuses, later disasters, remap votes and staff rulings.
The review never changes the board or feeds information to an agent.

Four per side excludes Bermuda Triangle, Matterhorn and Namib Sand Sea
before placing wonders. A different eligible wonder can fill each slot.
The practice pool has 54 entries before the three exclusions. Compare
`lobby.excluded_natural_wonders` with `starts.natural_wonders` to check a
deal. Duels and ordinary games keep their own wonder pools.

Four per side uses the [nine Premier maps](CPL_MAPS.md). Choose `lakes`,
`pangaea`, `rich_highlands`, `continents_islands`, `east_west`, `primordial`,
`rich_riverlands`, `seven_seas` or `tilted_axis`. Ordinary `highlands` remains
available for duels. On East-West the first two players of each team start
in the rear. The draw excludes Mali and restricts coastal starts to the
rear. The review checks the actual leaders and the starting columns.

The simulator validates a supplied draft and can check automatic bans from
round history. Without a transcript the draw is automatic. The private
[Firaxis host](CPL_MATCHES.md) runs the original game mods. Use
[local qualification](CPL_QUALIFICATION.md) to compare the two openings.

Count independent **maps** when assessing results. Two wins on the same
map are one sweep. Pairing controls seat advantage but cannot establish
strength against human players. Use disclosed private exhibitions for that.
The league prohibits scripts in competition.
