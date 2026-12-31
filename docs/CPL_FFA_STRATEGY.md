# Play the FFA practice seat

Use `ffa` in a [private simulator comparison](CPL_FFA.md). This controller
opens with Moonshot's Science plan and can change its victory target as
the game develops. To isolate the added decisions, play the same seat
as `moonshot` on the other side. For a comparison against the general
player, use `jack`. Rotate the measured seat as well as the map.

```sh
cargo build --locked --profile games --bin civvis
target/games/civvis ffa --reference moonshot --candidate ffa \
    --seed 503221 --map lakes --seat 6 --measure-time > "$private/open.jsonl"
```

Set `private` to a directory outside the repository. Keep game records
there. Inspect the [openings](CPL_FFA_OPENINGS.md) together with first
places. Turns 30, 50 and 80 can show a delayed settler, a weak theater
opening or the first route that failed to launch. A game stopped at an
opening checkpoint cannot establish who would have won.

## Put the economy under pressure

`ffa-raid` is a practice opponent based on Siege. Starting on turn 22,
it can assemble troops near a known town. It trains through turn 51
using ordinary production, aiming for three melee and three ranged
units. It leaves at least one city out of this special training plan.
Staging routes need visible, unoccupied land outside rival territory.

From turn 36 through 65, this opponent looks for a town in sight with
at most 30 wall HP and enough nearby friendly population to have a
chance of holding it. It needs four fit soldiers within three tiles,
including two able to take the town, and at least five inputs remaining.
An existing pact remains binding. The legal menu must permit the war.
A single offensive front can postpone peace while support and sight
last, until two military losses or six turns without progress.
The opponent has no information about which seat is being measured.
It may target a different neighbor or never get the opportunity.

```sh
target/games/civvis ffa --reference jack --candidate ffa \
    --opponents ffa-raid,foundry,moonshot,holy,ffa-raid,jack,tourist,siege,foundry \
    --refuse both --order-limit 16 --measure-time \
    --seed 503222 --seat 2 --map highlands > "$private/pressure.jsonl"
```

Every major is subject to the same refusals and submission limit. These
conditions test the value of a scarce input. A count of 16 orders has
no established equivalence to a human turn timer. Inspect actual wars,
who was attacked, resulting cities held and the strongest bystander.
Repeat with only one condition changed at a time before attributing a
difference to that condition.

### Check how much time a plan would leave

With `--measure-time`, each focal `planning` entry includes
`clock_seconds`. It estimates a regular turn on the
[FFA preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L270-L289)
using the [Competitive clock](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/ui/Additions/TurnProcessing.lua#L93-L172).
The estimate counts every living major as human, uses the simulator's
turn number and opening counts, and assumes no adjustment by the host.
It omits special Congress phases. Only the recorder sees the estimate.
It never changes a plan or the cap.

Subtract `elapsed_us / 1000000` from this estimate, then divide by
`submitted` on turns with orders. The result is the average number of
seconds available per submission before accounting for latency, other
host time, diplomacy and the number of clicks each order requires.
Use the actual event clock and an agreed input rate for an exhibition.

### Practice at a fixed input rate

Choose a whole number from 1 to 24 seconds per order. Compare plans
under the same public schedule, even when one side of a pair has
more cities or a war starts. Only the turn number changes the cap.

```sh
target/games/civvis ffa --reference moonshot --candidate ffa \
    --seconds-per-order 3 --measure-time --seat 4 --map lakes \
    --seed 503223 > "$private/paced.jsonl"
```

The simulator takes the base clock shown above and reserves one second
for planning plus five for other overhead. It divides the remaining
seconds by the chosen cost, rounding down. It omits the extra seconds
for cities, units and war. Every major gets the same limit. A dropped
order uses an input. An unsubmitted order has no effect on the host.
Unused inputs expire at the end of the turn.

| Turn | Base seconds | Inputs at 3 seconds each |
| --- | ---: | ---: |
| 1–5 | 30 | 8 |
| 6–10 | 35 | 9 |
| 11–20 | 45 | 13 |
| 21–30 | 65 | 19 |
| 31–50 | 70 | 21 |
| 51–75 | 75 | 23 |
| 76–100 | 80 | 24 |
| 101 onward | 85 | 26 |

Verify `settings.seconds_per_order` and compare `input_limit` with
`submitted` and `committed` for the measured player. Check all ten
seats in `submissions`. Flag any measured `elapsed_us` over 1,000,000
for review. The drill never sleeps or changes outcomes to match the
speed of the machine. The time per order is an assumption. A human
may need several clicks for one order.

## Decisions to review

| Situation | What to look for |
| --- | --- |
| An unhappy city | Price an extra amenity from its effect on yields and growth. Look for a missing luxury that a Builder can reach, a city-state relationship that can deliver it, or a legal swap of spare copies. Prefer a partner further from winning when offers have equal value. |
| The first government | Once Political Philosophy is in, consider Feudalism while no other civic is in progress. With a weak Culture economy, open Drama and Poetry first. Check both the turn Serfdom was slotted and the Builders it benefited. |
| A recent settlement | Compare a visible domestic route, an improved worked tile and a local purchase. Reserve Gold for mobilization. Only start a trade district or building with capacity in demand, a free queue and a short construction time. Check population, useful production and district capacity after founding. |
| An age transition | Price the next reachable threshold in the final two turns. Try a useful Envoy or earned Great Person first. Spend only when it crosses the line in the current view and leaves a reserve. Recompute the benefit of each remaining Heroic choice. |
| A pact ending | Reassess nearby forces and victory progress. Cover an empty border city from a reserve. Renew a useful flank, or turn down a lock that would prevent a needed defense. A pause on a repeated swap does not block peace. |
| Combat | Use critical shots and retreats first. Look for a recently lost home city that is visible and recoverable. Price reachable objectives against setbacks, time since progress and stronger outsiders. Offer a plain exit when it is available and the campaign has stalled. |
| A change of victory plan | Check the player's economy, public standings and visible routes to victory. Compare the first production, research and spending decisions after a change with the same opening under the previous player. |
| A closing race | Track the gap between foreign tourists and their moving target. Buy a cultural defense only within ten turns of the leading domestic pool at CIVVIS's present rate. Consider denying access, starting a serial launch and sending a Spy to a known Spaceport while there is time to act. Leave parallel lasers and Power to the regular planner. Preserve the regular response to a religious threat. |
| A crowded turn | Conserve inputs by joining steps only along an identical visible, unoccupied route. In peace, move founding, idle research, Builder jobs and empty city queues ahead of routine movement. Give priority to ready Traders and Great People completing a job. Keep transfers with their planned route. Replay the whole plan on the player's copy and use the original if the new order fails. |

### Choose a victory

The extra review runs every five turns from turn 25, and every turn
near an imminent win or the turn limit. It leaves a counterattack
against a particular rival alone. It uses the acting player's view.
The postgame field records are for analysis only.

* **Check for a first religion.** From turn 25 through 40, a peaceful
  player can consider a Prophet before researching Astrology. Require
  an open founding race with no religion founded, three cities, three
  contacts and Production at least equal to the turn number. A known
  rival must have at least as many technologies and earn over 15% more
  Science. Check that the leader can earn a Prophet. Look for a Holy
  Site worth at least three Faith on a visible, unworked city tile
  without an improvement or resource. If Faith income is below half
  the Science rate, require four Faith at one site and at least three
  in another city.
* **Get the first site built.** After confirmation, take Astrology at
  the next open research slot. Through turn 55, look for a healthy city
  with a free queue and a legal placement. Prefer the site that yields
  the most Faith before turn 60 after paying construction time. Stop
  once the first Holy Site is under construction. Leave military and
  urgent victory responses in place.
* **Reconsider an unbuilt Holy Site.** From turn 55, if that opening
  still has no religion, no pending Prophet and no Prophet points per
  turn, check whether Culture has become competitive. Otherwise return
  to Science if enabled. Confirm a switch five turns later.
* **Check whether the religion has spread abroad.** From turn 70
  through 85, an early founder without a foreign majority can switch
  to Culture if the same cultural and economic tests below pass twice.
  A foreign majority counts even if the founding empire itself follows
  a different religion. Keep pursuing Religion if Culture is weak.
* **Compare investments.** From turn 40 through 85, a peaceful player with enough
  Production and at least three contacts can leave Science before
  tourists or converts accumulate. Look for a rival who is at least
  level on technologies and earns over 15% more Science. Strong Faith
  needs a credible way to found or spread a religion.
* **Look for room to win on Culture.** With public yields from at
  least five opponents, a productive empire can spot an opportunity
  from turn 50 and commit from turn 55. Allow time for early Campuses
  to affect the standings. Through turn 65, look for at most one cultural
  rival and a faster researcher. Count a cultural rival when its
  Culture matches or exceeds its Science and is at least half the
  turn number. At turns 70 to 85, require two faster researchers
  instead. In both cases the player's Culture must reach 80% of both
  its Science and the highest reported Culture, and its domestic
  tourists must reach 80% of the largest rival domestic pool at
  both reviews. A jump in the public visitor target can cancel a
  pending switch even when the strongest rival is still unseen.
  From turn 55 a strong cultural economy near the domestic lead can
  also justify Theater Squares with fewer contacts. With three or
  more cultural rivals, still check the strongest reported rate.
  A domestic leader earning at least 25% more Culture than Science
  can invest even while competitive in research.
* **Keep a productive fallback.** At turn 75 the industrial plan can
  still protect a Science opening with fewer than two Theater Squares
  and Culture below 120% of Science. Later reviews can change course.
* **Compare finishes.** Consider the next 65 turns. Check research,
  launch production and remaining flight against a shrinking tourist
  gap. For Religion, check actual majorities, charges, purchases and
  travel. For Domination, check captured capitals, known targets and
  an army able to take them. Allow a third more time for these two
  campaigns. Within six diplomatic points, budget two per regular
  Congress session. In the final ten turns, consider Score only with
  a strict lead over a fully met field.
* **Avoid costly reversals.** Usually require a lead of more than six
  turns over a credible current plan and confirmation five turns
  later. Act sooner for a finish within ten turns or when time is
  short and only the new route beats a visible rival's flight or
  tourism projection.

These are planning estimates. Count first places across all victory
types on matched starts. Track changes in orders and the eventual
victory type separately. A more varied set of wins alone does not
establish stronger play.

Check that the player can spend its inputs on the selected victory.
On an overflowing peaceful turn, a player pursuing Religion moves a
planned spread of its own religion ahead of routine walks. A player
pursuing Culture does the same for a concert. Keep the unit's approach
in order. Founding, idle research and civic choices, dedications and
Congress votes still come first. The full plan must replay legally on
the player's copy and fit the normal policy rules. Compare
`planned_by_kind` with `committed_by_kind` in `planning` to see which
orders survived the allowance and simultaneous resolution.

### Check a last-turn defense

After mandatory moves, the player can spend up to four inputs on
emergencies. In the fixed-damage practice game, an unwalled capital
with 1 to 80 HP can fall to a landing or a
fast unit two tiles away. Look for a visible approach and up to one
supporting bombardment. A nearby land attacker already threatening a
town takes precedence. When one or two legal shots can kill the incoming
unit, focus both on it as needed. Recheck the view before each shot.
Any of the four inputs left are available to the usual defense.

Look for `intercept` in `reviews` to identify these shots. The other
emergency orders use `defend`. Check each host outcome.
Review which side acted first and whether the capital stayed in CIVVIS's
hands. A planned interception can arrive too late. The simulator cannot
establish who would win a simultaneous click in a human match.

## Plan one set of policy cards

Every major in `civvis ffa` uses the [same confirmation rule](CPL_FFA_POLICIES.md).
On the player's own copy, the planner keeps its last proposed set, removes
the cards that have to go, then adds the new ones. If it changes
government, it checks the new slots first. The orders must fit together
inside the allowance. While at peace, a player can fill earlier vacancies
before other routine actions. The stack checks and emergency response
still come first.

A slot can remain empty after a government change. For example, one
input can adopt Chiefdom, but the next turn needs at least two inputs
to fill both slots. If a replacement also needs a removal the player
can keep the old card and fill only the empty slots. A full set stays
in place if there is no time for the proposed change.

Check the purchases under the cards that actually took effect. For
example, a Builder receives no extra charges from Serfdom if the player
proposed it only briefly and then confirmed another economic card.
The planner replays the other orders on its own observation to check
that they are still possible. It can keep the old cards to save a
purchase. A host refusal never gives the player a second attempt.

## Count actual Builders

Add `--audit-builders` to the simulator command to replay the committed
orders after play. It adds a second pass and checks the resulting save
against the original one. This option works with either player, including
the regular lineups. No player receives any part of the replay.

For each new Builder, `builders` shows the action that created it,
the charges it actually received and the active Builder charge policy
immediately before and after that action. An `end_turn` can include
production at upkeep. A city foundation or movement can also grant a
unit. Separate those sources. A policy that changed during an action
leaves the timing uncertain. Other bonuses can contribute charges.

Compare the `jobs` on each Builder, including the turn and the improvement
or clearing operation. These are committed Improve and ImproveBeside
orders by the measured player. Other uses such as contributing to a
project are outside this count. Compare at the same turn and keep
unspent charges distinct from work already done.

## From a proposed decision to a result

`reviews` covers extra decisions by the measured practice seat. It does
not repeat the regular planner's entire log. Use `planning` with
`--measure-time` for that seat's counts and changes.

* `reason` names the decision and `order` is the proposed action.
  A local refusal has an `error`, no index and no host outcome.
* A planned action has a zero-based `index` within the seat's turn.
  Only submitted actions can get a host outcome. The recorder checks
  the turn, seat, index and planned action against the actual receipt.
* `bound` can have different identifiers when the host resolves a plan.
  Read `outcome` for a commitment, drop or skip. A missing outcome
  cannot be counted as success. Even a committed proposal can go
  unanswered. Check the resulting deal, war or next city observation.

`market` counts submitted proposals, peace terms and direct trades by
outcome. A `swap` is a direct trade with a luxury on each side.
`outgoing` and `incoming` describe the intended direction relative to
the measured player. `others` covers the rest of the table. Check the
commitment count before crediting a transfer. A dropped or skipped
order need never reach the other player.

The recorder checks both sides of these submissions and the terms after
the host binds each order. A [disabled item](CPL_FFA_MARKET.md), Gold
demand or Military Alliance stops the comparison. Accept and Reject
refer to a previous proposal by number and add no terms. Delegation and
Embassy fees are separate. The recorder cannot certify human consent.

`pacts` records changes in the measured seat's actual friendship,
alliance and peace expiries at the start of a turn. An absent expiry
means that agreement is inactive. Count a renewal once even if several
approaches preceded it. A proposal in the final cycle may have no later
observation. A recorded change alone cannot show which offer caused it.

In this setup the [BBG peace treaty](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/XP1/Governors_XP1_or_XP2.sql#L420-L421)
lasts one turn. It can expire before the next opening. Keep the army in
position until a new observation shows it is safe to move. The separate
minimum war duration controls when a peace offer becomes available.
Check the `ended` entries in `wars` and the survival of both players.
Joining the same [emergency coalition](../src/game/congress.rs) can
also end a war. Only credit a negotiated exit when the host records
the agreement.

`ages` records the first observation of each of the next two world eras
and changes to the number of unspent dedication choices. Read the last
entry per era for the set actually held. A window closing before the
last choice can leave unspent choices.

Both practice players run only inside the simulator's `ffa` command.
They receive the same post-upkeep player view as their opponents. Each
keeps its own history of public observations and attempted approaches.
The recorder receives decisions in one direction. It never supplies a
player with board identifiers, results or other players' orders. The
host resolves conflicts once. A failed commitment gets no extra attempt
on the real board.

The regular player list, live seats, Workshop and network games do not
select these practice players. Use separate, authorized host evidence
for any comparison with people. Keep the reference settings and their
[limits](CPL_FFA.md#limits-of-the-exercise) attached to the results.
