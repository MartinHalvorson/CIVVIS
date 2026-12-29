### How much Gold buys a better job?

Herson's [opening example](https://www.youtube.com/watch?v=L86-YHkfxbQ) saves Gold for an early Trader. [The opening notes](https://www.youtubesummary.com/summary/L86-YHkfxbQ) put the trade-off in context. An internal route pays the origin every turn. A useful Builder or Monument can also be worth buying. This raised a question about CIVVIS's habit of buying land first.

In the 40 recordings, median time from the first route slot to an active route was nine turns. Fifteen took at least twenty. The game recorded the Currency boost by the time the seat learned Currency in 36. In the other four, after capacity appeared and before Currency, no observed Trader offer was affordable on the turns the slot needed a Trader. Six of the nine precisely matched plot purchases in that interval went unworked for the next ten turns. They cost 270 Gold. The price of the plots alone cannot show that the seat would have bought a Trader.

For turns 1 through 74, match a verified purchase to a single offered plot that changed from unowned to that city's ownership. Require one applied plot purchase in that frame, an exact fall in Gold by the quoted amount on the next observation of the same turn, exported plot yields, and a citizen list on each of the following ten turns. Count any assignment in the empire on any frame of those turns. There were 162 matches from 236 receipts. Repeat on 64 earlier six-player Continents Deity games started December 15–22 with at least 90 turns, excluding continuations. There were 192 usable matches from 282 receipts, after excluding two without yields. Starting tile records were distinct across each sample. Of the 354 matches, four had cheaper quotes from another city. The combined difference was 65 Gold before checking whether the intended city could take over the plot.

Compare land without a visible resource or extra yield paying 1 Food and 2 Production, 1 and 3, or 2 and 2. A spare is an idle land plot assigned by the host to this city within three tiles of its centre. It must be in sight, free of a district and flooding, and pay at least as much of each of the six yields. The centre is never a spare.

| Unworked purchases within ten turns | No spare | One spare | Two or more |
|---|---:|---:|---:|
| Initial 40 games | 12/59 | 13/19 | 30/31 |
| Earlier 64 games | 15/98 | 12/18 | 24/26 |

In the earlier games, having any such spare raised the observed unused share by 66.5 percentage points. Resampling the 64 games with replacement 10,000 times and taking the middle 95% gave 49.0 to 82.0 points. This is an association. In particular, a plot may be intended for a district, a chop or a resource. Of those 26 purchases with two or more alternatives, three recorded work, an improvement, a cleared feature, a district or a wonder within ten turns. By thirty turns eleven showed at least one of those signs of use. Waiting can still leave time to buy the land later, with the risk that the cost or owner changes.

The [land purchase check](https://civvis.ai/github/pull/12492) applies to observed plots offering 1 Food and 2 Production, 2 and 2, or 1 and 3. A visible resource or any other positive yield keeps the plot in contention. The governor must have left at least two eligible plots idle in the city's own territory. Each must match or beat all six yields. At least one must be beyond the reach of every other friendly city. The test still allows a better plot, land for a resource or an immediate purchase for a district.

Play the same recordings through turn 74 from the beginning at `0d3457b66e`, with and without this check. In 16,906 decisions, 149 changed in 35 different games. At the first difference of each game the original explanation always named the production purchase. Later differences can reflect internal plans as well as the latest offer. The host still supplies its original observations.

| Sample | Changed plot orders matching a verified payment | Unworked for ten turns | No plot order in the new plan | A different plot |
|---|---:|---:|---:|---:|
| Recent 40 | 24 | 23 | 21 | 3 |
| Earlier 64 | 19 | 17 | 14 | 5 |
| First difference in a game only, both samples | 15 | 15 | 12 | 3 |

The 43 matching payments cost 1,867 Gold. The eight substitute plots were quoted at 445 Gold in total. This does not estimate savings. Cheaper choices may disappear, the seat may return to buy land and there can be other uses for Gold. The originals already showed work or development on 8 of 43 within ten turns and 21 of 43 within thirty. Longxi's purchase on turn 50 was worked on turn 58. Chengdu's on turn 29 and Beijing's on turn 35 in the same game (`civvis-t11-20261229T042750Z`) each sat unworked for ten turns.

In `civvis-t12-20261216T195718Z` the first changed choice at Aduatuca on turn 21 replaced a 40 Gold land purchase with a Trader costing 80. The seat had 112 Gold and an empty route slot. The host offered the Trader. That recording contains no receipt for buying it. A replay reports missed purchases when the proposed unit is absent from the recorded next turn, even if the host never got the order.

Repeating all 104 games with the arm order reversed reproduced all 16,906 decisions for each binary. Instructions rose by 0.027 ± 0.010 log percent per recording. Child CPU time on the first run rose 0.72 ± 0.29 log percent and elapsed time rose 1.65 ± 0.67. The results include the cost of the different orders and the host replay. Sixty games in the simulator reached the purchase reason in 37 cases. The simulator lacks these host observations and all 572,630 comparison lines matched.
