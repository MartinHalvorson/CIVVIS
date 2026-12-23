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
| Research | Once Construction is in: Apprenticeship, Education, Industrialization | |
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

## How it is measured

`production_curve` seats the named agents at one table and plays each map once
for each agent named, the agents moving one chair on each time. Every chair is
therefore played by every agent, and a difference is read between games that
share the map, the civilization and the start. Unpaired, 48 games could not
tell a 5% change from none.

```text
cargo run --release --features developer-tools --bin production_curve -- \
    --agents jack,foundry --games 96 --jobs 2 --start-seed 1 --out rows.jsonl
cargo run --release --features developer-tools --bin production_curve -- --read rows.jsonl --against jack
```

`--until 125` closes each table at turn 125, on the full game's clock, for a
question the opening alone answers. `--victories` limits the ways to win and
`--players 2` plays duels. A row carries what a seat's Production came from
and what it went into, so a change that only moves spending shows as that.

## What it measured

The finished agent against `jack`, on maps no setting was chosen on. Six
players (three seats each), Online speed, every victory open, 48 maps and 96
games:

| Turn | `jack` Production | ProdMaxxer | Difference | Total so far | Science |
| --- | --- | --- | --- | --- | --- |
| 50 | 38.0 | 37.6 | -1% (z -1.2) | +0% | +18% |
| 80 | 89.7 | 97.0 | +8% (z 6.8) | +4% | +12% |
| 100 | 143.8 | 164.1 | +14% (z 8.4) | +6% | +11% |
| 120 | 215.6 | 272.3 | +26% (z 13.2) | +13% | +10% |
| 140 | 292.2 | 357.3 | +22% (z 11.5) | +18% | +20% |
| 160 | 356.8 | 426.2 | +19% (z 12.7) | +18% | +41% |

| Games | ProdMaxxer | `jack` | z over 48 maps |
| --- | --- | --- | --- |
| Six players | **62**, all by Science | 34 (27 Diplomatic, 7 Science) | 3.3 |
| Duels | **60** (46 Science, 13 Religious, 1 Culture) | 36 | 3.6 |

**Where the lead comes from.** By turn 120 it has 4.7 Workshops to 3.5 and 2.7
Factories to 1.2. It pays for them out of its army (26% less spent by turn 80)
and its Settlers (10% less), so it holds 5% fewer cities at turn 100 and as
many by turn 160. No seat of either agent was eliminated in these games.

**What it does not do.** It is no faster than `jack` through turn 50. The first
fifty turns go to Settlers and the first Builders in both, and nothing tried
below moved them. It has not been rated yet, and it is not a live candidate:
these are games against `jack` on this simulator.

## What was tried and dropped

Every row played the same 48 maps, six players, 96 games closed at turn 125,
and reads against `jack` at the same tables. The standard error at turn 120 is
about 2 points.

| Research order | Production, turn 80 | turn 100 | turn 120 | Total by 120 |
| --- | --- | --- | --- | --- |
| No goal of its own | +6.3% | +10.5% | +19.6% | +10.3% |
| Industrialization after Education | +6.0% | +15.5% | +30.5% | +14.0% |
| Industrialization after Apprenticeship | +5.4% | +15.0% | +29.5% | +13.9% |
| **Kept: Apprenticeship, Education, Industrialization after Construction** | +8.1% | +16.6% | +29.6% | +15.2% |
| The same, begun after Currency | +3.3% | +7.3% | +21.1% | +8.8% |

The kept order was chosen on 48 other maps, beside "Industrialization after
Education": 2.3% more Production in total by turn 120 (z 2.7), 6% more Science
at turn 100 (z 4.3) and as many cities.

Added to "Industrialization after Education":

| Change | Turn 80 | turn 100 | turn 120 | Verdict |
| --- | --- | --- | --- | --- |
| Nothing (finished code) | +6.8% | +13.5% | +26.8% | |
| Nothing (trial build) | +6.0% | +15.5% | +30.5% | |
| Idle Gold buys by payback too | +5.5% | +14.6% | +28.4% | no gain |
| Pantheon chosen by the land's Production | +5.6% | +14.6% | +30.6% | no gain |
| Policy cards count Production twice | +5.0% | +14.7% | +30.2% | no gain |
| First Builder ahead of the Settlers | +4.3% | +12.6% | +27.8% | no gain, and 5% fewer cities than `jack` against 2% |
| Mining first | +4.9% | +11.3% | +26.6% | the same |
| Wonders by payback (Ruhr Valley, Colosseum, Pyramids) | +7.2% | +15.8% | +29.8% | real, but nothing on top of the kept research order |

Without a research goal, Builders that clear unworked Woods cut the lead at
turn 120 from 19.6% to 11.0%, and leaving a city due a Settler to train it
changed nothing.

Two choices were about the victory, so they were played to the end, 96 games
each:

- **Holding the opening to turn 160** kept the same Production lead and won no
  more than `jack`: 49 games to 47.
- **Aiming at Science from turn 1** won 108 games of 192 against the kept
  turn-120 switch, over two sets of maps. It also gave up 2 to 3% of Production at
  turn 80, 4% at turn 140 and 4% of its cities. This agent is the one that
  puts Production first, so the switch stays late; an agent built only to win
  should look at that result again.
