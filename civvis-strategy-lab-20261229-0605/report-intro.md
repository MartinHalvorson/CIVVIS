# Economic timing on the Science path

## What the recordings show

At ledger `05096164` through 2026-12-29 05:24 UTC, the six-player Continents Deity seat won 23 of 42 games. Rivals won 13 by Science. Of seven seats assigned Science, one won by Diplomacy. All five with Diplomatic victory disabled lost. Those seven include five games against RHAI, one against the stock opponents and one against the AI fix. The game versions, other victory settings and active rules differ. These are examples of decisions to revisit. The tests below use matched maps to measure their effects.

Run `python3 tools/live_status.py --ref 05096164` against a checkout with that ledger history. For each of its seven Science runs, take the first nonterminal state per turn in `runs/<tag>/events.jsonl.gz`. Sum city Production and population. Count completed buildings and districts and active routes. Each cell below is the median of seats observed at that turn. The seat eliminated at turn 76 drops out of the last row.

| Turn | Seats | Cities | Population | Production | Science | Culture | Campuses | Libraries | Universities | Active routes |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 50 | 7 | 4 | 14 | 34.6 | 14.0 | 10.2 | 2 | 1 | 0 | 1 |
| 75 | 7 | 6 | 25 | 70.0 | 35.6 | 16.7 | 3 | 3 | 0 | 1 |
| 100 | 6 | 7.5 | 47.5 | 122.5 | 68.3 | 45.5 | 4 | 3.5 | 1.5 | 3.5 |

## Timing Builders

The [competitive opening guide at the Feudalism chapter](https://www.youtube.com/watch?v=L86-YHkfxbQ&t=4363s) and the [indexed account of the opening](https://www.youtubesummary.com/summary/L86-YHkfxbQ) suggest preparing Builders before unlocking Serfdom. The [midgame guide](https://www.youtube.com/watch?v=z2IctrOY0sU&t=514s) covers when to give up the card. The examples use multiplayer balance changes. The local model grants two charges at creation for Serfdom in `Game::builder_charges`. No fixed multiplayer turn or governor bonus carries over.

For each civic, record its first appearance among completed civics. In the interval after Defensive Tactics through the Feudalism observation, count new Builder IDs first seen with three or four charges. The last column asks whether that same tile was a city training a Builder in the preceding turn's final observation. A queue match is evidence of an opportunity. It cannot prove how the unit arrived or what the player could have done with extra charges.

| Run | Defensive Tactics | Divine Right | Feudalism | First Serfdom | New Builders | Queue matches |
|---|---:|---:|---:|---:|---:|---:|
| `civvis-20261223T152003Z` | 53 | 77 | 81 | 82 | 4 | 4 |
| `civvis-t11-20261229T042750Z` | 54 | 72 | 75 | 76 | 4 | 3 |
| `civvis-t12-20261224T202542Z` | 53 | 74 | 78 | 79 | 5 | 2 |
| `civvis-t12-20261224T203545Z` | 62 | 86 | 90 | 142 | 7 | 7 |
| `civvis-t12-20261224T204824Z` | 75 | — | — | — | — | — |
| `civvis-t12-20261224T205307Z` | 57 | 78 | 81 | 82 | 6 | 6 |
| `civvis-t12-20261229T012213Z` | 58 | 85 | 91 | 98 | 4 | 4 |

All six finishers took Drama and Poetry, Theology, Recorded History, Civil Service and Divine Right in between. The wait ranged from 21 to 33 turns with a median of 26.5. Only the two December 29 recordings include an explicit Feudalism offer in the civic menu. On the older boards the replay reconstructs availability.

The opt-in `science-feudalism-for-builders` moves Feudalism ahead of the second government after Political Philosophy, in a Science empire of at least three cities without an immediate threat or recovery plan. It reuses the completion check for Builders already queued. The host must quote an imminent completion and a free policy change. The test leaves training schedules alone. Choosing an earlier civic can delay the extra policy slots, Recorded History and Natural Philosophy.

In a paired replay of the first state at Defensive Tactics, the proposal changed from Drama and Poetry to Feudalism in six of seven games. The one-city seat held its course. The seven opening controls and six observations when Feudalism was already known kept all orders. Both arms used the same current Science list, with only this flag added. These are proposed orders on recorded boards.

## Trade and district slots

The [growth guide](https://www.youtube.com/watch?v=UfRggDDyj7o&t=70s) and its [indexed summary](https://www.youtubesummary.com/summary/UfRggDDyj7o) connect food to the extra district unlocked at population 4, 7 and 10. Only one Bank stood across the six surviving empires at turn 100. The more frequent decision concerns which city receives a route's food. The [opening with Magnus and Commercial Hubs](https://glasp.co/youtube/iHzDeFGafKU) and the [earlier economic timing study](2026-09-10-competitive-economy.md) explain why the origin matters.

Through turn 125, compare the first appearance of a Trader, origin and destination combination with the immediately preceding observation. In 96 of 97 starts or changes, the idle Trader stood at the origin with movement and the host had quoted that pair. Of those 96, 61 were domestic. For an opportunity count, consider cities at population 3, 6 or 9 with the current slots in use, at least two spare Housing, covered Amenities and at least 76 Loyalty. Skip a cash deficit below 100 Gold in reserve. Divide the remaining food by the current surplus and then by the surplus plus quoted route food. Round up and cap the baseline wait at ten turns. This estimates a single growth event at today's rates.

On 44 of the 96 occasions at least one offered pair shortened that estimate. Six were at the current origin, and all six selected a qualifying route. The others require moving first. That costs a turn, can displace income or an urgent project and may leave a different set of routes available. This count does not assume the transfer pays.

The [midgame priorities](https://www.youtubesummary.com/summary/z2IctrOY0sU) also motivate testing whether a city should commit early to an Industrial Zone. In 29 cities offered a University by turn 110, 11 waited at least ten turns for the first observed start or completion. Several other claims can win that queue. Turning off the early Industrial Zone claim leaves ordinary scoring, the Industrial Zone itself and the Factory available.
