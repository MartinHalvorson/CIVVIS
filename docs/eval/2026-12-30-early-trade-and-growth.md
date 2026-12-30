# Early trade routes and city growth

_2026-12-30 · Online speed, six players on Continents_

## What was asked

In his [Commercial Hub opening](https://www.youtube.com/watch?v=L86-YHkfxbQ)
Herson sends early trade routes within the empire. He also shows
[domestic routes against Deity opponents](https://www.youtube.com/watch?v=7GN4bhlWyzc&t=2640s).
The [indexed transcript](https://huggingface.co/datasets/DeonisDeonnis/civilization6_video_texts_en_ru)
helped locate the opening example. The bonuses depend on the ruleset
and civilization. Use the yields offered in each game.

Does paying more for Production bring those routes home? Does Food
earn more district slots when a city is one citizen short? And when
a rival army cuts across a route, can the Trader take another one?

## How it was measured

### Recorded games

Use the 148 recordings from the [luxury study](2026-12-30-luxury-requests-and-first-copies.md)
and add December 30's 072744Z, 150352Z and 171755Z. The original sample
of 40 Deity games and these three all ran `early-route-feeds-production`,
`trade-growth-to-district` and `trader-fills-the-idle-route`. The other
108 games include older builds and lower difficulties.

Through turn 99, look for a new combination of Trader ID, origin
and destination in consecutive host observations. Match the Trader
at the origin, the offer on that board and the actual route in the next
observation. Match plots and destination owner because two players can
use the same city ID. Require a verified `TRADE_ROUTE` for that unit
and turn. A menu can be truncated. Only compare offers the host showed.

For a five-turn check, find the first observation five turns after
departure. Count a Trader as missing only if its ID is absent from
both units and active routes. Exclude missing observations. This test
cannot tell who took a Trader or whether another route would have
saved it.

## What it measured

### How often Traders went home

Of 1,016 starts, 974 matched an offer and 966 also had a verified order.
609 of those went to our own cities. When the menu contained both a
domestic and a foreign destination, 502 of 790 went domestic. Through
turn 40 the corresponding count was 74 of 101.

Eight verified destinations appeared to give up at least one yield
without gaining any over another domestic offer. In seven cases another
Trader took that pair from the same city on the same turn. At Nicaea
on turn 87 of 072744Z, going to Trebizond would have added one Food.
There were enemy troops at the city. The Trader took the route to
Constantinople and was still present five turns later.

Of 586 verified domestic starts with a five-turn observation, 15 of
130 Traders were missing when the empire was at war at departure,
compared with 11 of 456 at peace. Several routes can come from a single
game. War, terrain and opposing armies vary across these observations.
