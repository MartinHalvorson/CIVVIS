# Comparing two players in a free-for-all

Use `civvis ffa` for private, ten-player simulator practice. It plays the
same seat on the same starting board twice. Only that seat's controller
changes. The other nine controllers can react differently to different play.

```sh
cargo build --locked --profile ci --bin civvis
target/ci/civvis ffa --seed 98201 --seat 4 --map pangaea \
    --reference jack --candidate tourist --pairs 3 > matches.jsonl
```

This runs six games on three boards. The rows alternate between reference
and candidate. Even seeds play the reference first. Odd seeds play the
candidate first. Keep the command, source revision and full output together.
An error stops the run. Check the exit status and pair count before drawing
conclusions.

## Choose the field before seeing the starts

* `--candidate` is required. `--reference` defaults to `jack`. Use
  [player names](../src/strategies.rs) that support the player view.
  The [practice players](CPL_FFA_STRATEGY.md) `ffa` and `ffa-raid`
  can also occupy any seat. Inspect `reviews` in the results to see
  the reasons and host outcomes for their extra decisions.
* Add `--audit-builders` to [check new Builders](CPL_FFA_STRATEGY.md#count-actual-builders),
  their initial charges and the work they completed on the host.
  This replays each game after play and costs additional time.
* `--seat` counts from zero through nine. Seat zero is the default. The
  default opponents, in order skipping that seat, are
  `tourist,siege,moonshot,holy,jack,holy,moonshot,siege,tourist`.
  Pass nine comma-separated names to `--opponents` to change the mix.
* `--leaders` takes ten comma-separated Firaxis leader IDs in seat order,
  **including** the measured seat. For this drill, choose distinct
  civilizations. The runner checks the actual identities after setup.
  Without a list, the simulator draws civilizations for the seed.
  With the [draft exercise](../tools/civ6_control/ffa_draft.py) installed,
  `python3 -m tools.civ6_control.ffa_draft --map pangaea --leaders`
  prints a list for a Pangaea practice game.
* `--map` accepts `pangaea` (default), `lakes`, `rich_highlands`,
  `continents_islands`, `east_west`, `primordial`, `rich_riverlands`,
  `seven_seas`, `tilted_axis` or `highlands`. `--seed` defaults to zero.
  `--pairs` defaults to one and takes consecutive seeds.
* For a stress test, repeat with `--refuse luxuries`, `--refuse pacts` or
  `--refuse both`. Every seat declines deals containing luxuries, declarations
  of friendship and alliances, or both groups respectively. Trade routes
  and plain peace remain available. This models the effect of a refusal
  before the game transfers anything. It does not model negotiation or
  the delay of a reply. Keep these records separate from ordinary games.

## What each player sees

At each seat's turn after upkeep, the host makes a separate board from
that player's observations. This happens **before** the player receives
control. Orders on that copy can change its plan, but moving a Scout
or claiming a city-state cannot expose a unit hidden at the start of
planning. Two players can each expect to become Suzerain and finish tied.
In that case neither may have planned using the city-state's hidden army.

The host resolves the orders on the real simulation board. New sight
becomes available at the next observation. This is conservative for a
player who could see a successful movement immediately in the game.
Look for `settings.visibility` set to `after_upkeep` in both records.
The simulator can settle a quoted exchange between two computer players
immediately. Such a swap measures the in-game trade model. Only a
recorded human response can establish acceptance by a human.

## Combat at the start of a turn

Under the [CPL stacking rule](https://cpl.gg/rules/exploits/), a player in
active combat must separate units that occupy the same layer first. The
practice runner applies this to every major before calling its strategy.
On that player's board it checks land, naval, support and religious units
within three tiles of a city or Encampment under visible threat. A threat
here is a hostile military unit within three tiles of the base. A unit
and its civilian escort use different layers.

The player tries a noncombat move, then making room with an adjacent unit
and moving into its place. With no exit it tries to disband an eligible
extra unit in the simulation. If that fails, it withholds other orders.
The `separation` records match each opening order to its own host
receipt, including any change of unit ID. A partial submission, unmatched order or blocked group sets
`review`. Keep the raw result but withhold qualification. The simulator
cannot establish human click order, exceptions for an opponent attacking
first, or rulings on stacks created between frames.

## Read a pair

Add `--through 80` to stop at the start of turn 80. The ordinary turn
limit stays in force. Only a real game ending counts. Check
`result.finished` before counting `result.first`. Keep early victories and
eliminations in the record even when the last requested snapshot is missing.

* `start_id` identifies the serialized opening and `rules_id` identifies
  the comparison conditions, including refusals and the SHA-256 digest of
  the executable in `settings.binary_sha256`. Match both IDs, the seat,
  leaders and nine opposing controllers before comparing two runs. Each
  arm starts with fresh controllers. The recorder runs outside their
  decision path.
* `samples` gives the focal seat at the start of turn one, every tenth turn
  and the requested cutoff. `towns` breaks these readings down by city
  location. `payback` gives towns founded by this seat exactly ten and
  twenty turns later. A site lost by then contributes zero with `held`
  false. A city razed in its founding cycle can have no recoverable site.
  Look for `unknown` in founding decisions and exclude ambiguous sites
  from location comparisons. `milestones` gives the first turn the
  recorder saw each achievement.
* `field` gives all ten seats every tenth turn from turn 30 and at a
  requested cutoff. `ending` gives all ten at a real finish. Use
  `raw_prod` for production before item bonuses and `yields.production`
  for what the cities are building. When two seats fight, compare both
  with the same eight bystanders in the other game. These are private
  reports outside the controllers' observations. The report also records
  the tourist target, space projects and travel speed, religion majorities,
  converted civilizations and capitals held.
* `decisions` includes selected orders that took effect, with city locations
  in place of transient city IDs. `swaps` counts direct trades involving
  the focal seat with a luxury on each side. `orders` is the simultaneous
  resolution report for the whole table. Positions and logs are for review
  after play. Keep them out of the next game's controller.
* `--measure-time` adds `planning` entries for each turn taken by the
  focal seat. Compare `planned_by_kind` with `committed_by_kind` to
  find gaps. The host attaches a receipt to each submitted order. An
  order can be committed, dropped during binding or execution, or skipped
  after elimination or a game ending. `changes` lists dropped and skipped
  orders and those the host rebound to different IDs. Its `index` starts
  at zero in the acting seat's plan. A rebound order may still succeed.
  An inconsistency between the submitted plan and the host's receipts
  stops the run. Timing is in microseconds and
  excludes world preparation, simultaneous commit, communication and
  animation. Compare on the same host under similar load. A clock reading
  is no guarantee that a player acted before an opponent.
* `--order-limit 16` gives each major the first 16 non-EndTurn orders of
  its plan. The host truncates plans before resolving them. City-states
  keep their usual turns. `submissions` records how many orders each major
  planned and submitted. Cross-check the rows for each seat against
  `calls_per_seat`. The table's `orders.planned` counts submitted
  orders including those of city-states. The focal timing report still
  describes planning the whole turn. This tests which actions come first
  under a fixed input budget. It cannot reproduce clicks, lag or elapsed
  game time.
* Try `--seconds-per-order 3` for a limit that grows with the turn
  number. It uses only the [base time for a regular turn](CPL_FFA_STRATEGY.md#practice-at-a-fixed-input-rate).
  Read `input_limit` on each submission and on each measured planning
  entry. Choose either this option or `--order-limit`. Omit both for
  unrestricted practice.

## Review a war after play

For each war involving the focal player, `wars` records all ten players
after the cycle in which fighting starts, five and ten turns later if the
war continues, and after it ends. A single snapshot covers simultaneous
changes on several fronts. Each `changes` entry identifies the other seat
and separates elimination from an ordinary end. Losses and kills are
cumulative against that opponent across wars. Subtract the earlier
reading when evaluating a campaign. An unfinished war stays open.

With `--measure-time`, check `planning[].peace` at the start of each
decision. For a known opponent at war, it distinguishes a new peace
offer on the menu, an outstanding offer of our own, and a legal reply
to an incoming offer. The offer can close before resolution. Compare
committed actions and the next standings before crediting an exit.
Reading this menu is outside the timed call. No observer record goes
back to the controller.

## Limits of the exercise

The reference is Multiplayer Helper 1.8.0's
[FFA preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L270-L289)
and its [BBG overrides](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config_BBG.xml#L8-L11).
We use a Large map, New world age, an Ancient start, no barbarians and the
FFA trade restrictions. No player can trade Gold, Gold per turn, strategic
resources, Diplomatic Favor, captured spies or cities, or sign a military
alliance. Spare luxuries can change hands.

Both arms use the same [generated starts](CPL_FFA_STARTS.md) and
[capital minimums](CPL_FFA_CAPITALS.md). The generator applies BBM
Abundant rates before it chooses sites. The host checks that every
major and city-state begins with a Settler and no cities. The city-states
claim their land only on their first turn.

For this benchmark we chose ten independent majors, fifteen city-states,
the simulator's CPL practice rules, Balanced starts, a flat map, zero
disasters, Online speed, 250 turns and all six victories. Every major
plays at Prince with zero bonus levels and plans from its own player
view. The simulator applies simultaneous plans in seat order. It cannot
test a race to act first, human concessions, real diplomacy, competitive
timers or the full mod pack's generator on a Firaxis host. These choices do not establish a tournament rulebook.
Check the organizer's current format and permission before arranging
any exhibition. Keep automation off the public ladder.
