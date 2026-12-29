### Can the Trader start in the other city?

At Uruk on turn 63 of `civvis-t12-20261224T202542Z`, sending a Trader to Nippur paid two Food and one Production. From Nippur back to Magnus at Uruk, the quote was five Food and three Production. The extra yields would go to Nippur, a city of five. The comparison has to allow for the time and capacity spent moving the Trader, and for any lost production in Uruk.

Look for departures from a city with an established Magnus and Surplus Logistics through turn 100. Match a mobile Trader, its offered destination and a new active route on the next observation. Look at routes into that city from a smaller one with up to six citizens, spare Housing and adequate Amenities. Compare nine turns there with ten here. Require a surplus of Food and no loss in Production, Gold, Science, Culture or Faith. Exclude wars, a pinched treasury, danger and time-sensitive builds such as a Wonder. The initial screen left 10 of 56 departures across three recent games and 12 of 73 across four earlier games. The latter count excludes Apadana, a Wonder even though the offered build did not mark it as such.

A private test based on `c823e493a1` also protected projects, launch sites and military queues. It required the smaller city to choose Magnus using the existing destination rule. Through turn 100, eight of 272 proposed routes in the recent replays changed into requests to move the Trader. Seven came from just 68 Science proposals. In the earlier sample, one of 361 changed, also in Science. In each of those nine cases the original route actually started in the host game. Four next-turn observations still showed the better quote. The other five had no free slot. A route quote does not guarantee the host would permit moving the Trader.

The forward trials used 48 assisted Science pairs from 1870600000 and 48 without the bonus from 1870700000. These are separate experiments outside the totals in the main table. Read the action sequence by Trader ID in every game with a transfer, matching the full original journal and game results apart from timing. Two Traders on the same tile can make a single departure look like two successful starts.

| Science | Games with a transfer | Moves | Sent to Magnus | Wins | Production at 100 | Science at 100 |
|---|---:|---:|---:|---|---:|---:|
| With bonus | 7 | 10 | 8 | 28 → 28 | −6.36 ± 9.43 | −0.84 ± 4.06 |
| Without bonus | 2 | 4 | 3 | 0 → 0 | +0.04 ± 0.04 | +0.34 ± 0.34 |

On 1870600028 at turn 44 two Traders moved to city 250. One took the route back to Magnus and one went to city 168. Both departed by the next turn opening. Without the bonus, three transfers on 1870700021 reached the intended destination, two by the next observation and one by the second. The fourth move, on 1870700024, occurred at turn 101, after the economic comparison. That Trader went elsewhere after six observations. The simulator can dispatch again in the same turn. The order history of the first planning step missed these actions. An origin change would need coordination across Traders and a check of host execution. Leave it out of the live rules.
