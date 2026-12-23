# ProdMaxxer: production first, a victory late

Operator, 2026-12-22: *"add and develop a new civvis ai strategy to our mix for
maximizing early and middle game production. we should try to grow production
over the medium to long term as high as possible and really try to produce
everything fairly efficiently. towards the end of the game we will want to
focus on specific victory conditions certainly, but prod maxxing earlier on."*

`ProdMaxxer` (`foundry` in `strategies::ROSTER`) is that agent: the deployment
genome with one gene of its own, `production-first`
(`src/ai/advanced/production_first.rs`). Until turn 120 of an Online game it
treats every build as an investment. Then it turns to Science.

## What it does

| Part | The rule | Setting |
| --- | --- | --- |
| Queues | A safe city with an empty queue builds whatever pays for itself soonest, all yields counted in Production | payback within 40 turns |
| Builders | One is trained when the bare tiles citizens already work would pay it back | within 12 turns |
| Research | Industrialization as soon as Education is in | |
| Citizens | Each city's governor leans on Production | +0.4 a point |
| Victory | On turn 120 a seat that chose its own lane turns to Science | 48% of the clock |

Turns are Online's; costs double at Standard and so do the paybacks.

**Payback** is half the building time plus the cost over the gain. A Factory is
credited with each city within six tiles that it would newly supply, because
Factory Production does not stack. A power plant is credited with the
Factories it lights, a district with the first building it opens, a Market or
Lighthouse with its trade route. Amenities are priced by the yields a happier
city frees. Settlers are asked for before any of this, by the claims every
deployment agent has, and a city with nothing inside the limit falls to the
ordinary governor, so soldiers, wonders and projects are chosen as before.

