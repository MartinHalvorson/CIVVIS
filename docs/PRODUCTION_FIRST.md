# ProdMaxxer: production first, a victory late

Operator, 2026-12-22: *"add and develop a new civvis ai strategy to our mix for
maximizing early and middle game production. we should try to grow production
over the medium to long term as high as possible and really try to produce
everything fairly efficiently. towards the end of the game we will want to
focus on specific victory conditions certainly, but prod maxxing earlier on."*

`ProdMaxxer` (`foundry` in `strategies::ROSTER`) is that agent: the deployment
genome with one gene of its own, `production-first`
(`src/ai/advanced/production_first.rs`). Until turn 120 of an Online game it
treats every build as an investment. Then it turns to Science, and invests in
that.

## What it does

| Part | The rule | Setting |
| --- | --- | --- |
| Queues | A safe city with an empty queue builds whatever pays for itself soonest, all yields counted in Production, the whole game | payback within 40 turns |
| Learning | What a point of Science or Culture counts in that sum | 0.3 to turn 50, 0.6 to turn 120, 1.2 after |
| Builders | One is trained when the bare tiles citizens already work would pay it back | within 12 turns |
| Research | Once Construction is in: Apprenticeship, Education, Industrialization | |
| Citizens | Each city's governor leans on Production | +0.4 a point |
| Victory | On turn 120 a seat that chose its own lane turns to Science | 48% of the clock |

Builders, research and citizens go back to the shared controller on turn 120.
Queues go back too in a seat assigned a lane other than Science.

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

The agent as it stands against `jack`: six players (three seats each), Online
speed, every victory open, 144 maps and 288 games.

| Turn | `jack` Production | ProdMaxxer | Difference | Total so far | Science | Cities |
| --- | --- | --- | --- | --- | --- | --- |
| 50 | 36.2 | 36.4 | +1% (z 1.4) | +0% | -1% | -1% |
| 65 | 56.5 | 59.1 | +5% (z 8.2) | +1% | +4% | -3% |
| 80 | 86.0 | 92.6 | +8% (z 10.0) | +3% | +3% | -4% |
| 100 | 135.8 | 152.7 | +12% (z 13.9) | +6% | +5% | -3% |
| 120 | 205.8 | 258.3 | +26% (z 24.0) | +12% | +7% | -2% |
| 140 | 282.3 | 347.4 | +23% (z 25.5) | +17% | +21% | -1% |
| 160 | 345.0 | 426.0 | +23% (z 25.0) | +18% | +40% | +1% |

| Games | ProdMaxxer | `jack` | z over maps |
| --- | --- | --- | --- |
| Six players, all 144 maps | **204**, all by Science | 84 (62 Diplomatic, 22 Science) | 8.2 |
| Of those, the 48 maps drawn after every setting was fixed | **64** | 32 | 3.9 |
| Duels, 48 maps drawn after every setting was fixed | **55** (39 Science, 16 Religious) | 41 (23 Science, 17 Religious, 1 Culture) | 2.8 |

The first version won 60 of its 96 duels, on other maps. That gap is within
chance, so read duels as won, not as better or worse than before.

**Where the lead comes from.** By turn 120 it has 4.6 Workshops to 3.2 and 2.4
Factories to 1.1. It pays for them out of its army (23% less spent by turn 80)
and its Settlers (6% less), so it holds 3 to 4% fewer cities from turn 65 to
turn 100 and as many by turn 160. No seat of either agent was eliminated.

**How much is wasted.** Next to nothing, by either agent. Of all the Production
made, the share that went into a build was 99.8% by turn 50, 99.2% by turn 120
(`jack` 99.5%) and 99.8% by turn 160.

**What it does not do.** Through turn 50 it is level with `jack`: the first
fifty turns go to Settlers and the first Builders in both. Everything tried to
change that is below, and the best of it is worth 1%. It is not a live
candidate: these are games against `jack` on this simulator.

## What the second pass changed

The first version (#8648) counted Science and Culture at 0.6 throughout and
gave its queues back on turn 120. Both changes were read as the lead over
`jack` with the change, less the lead without it, on the same maps.

**Science and Culture at 0.3 through turn 50**, on 336 maps to turn 65 and 240
beyond it:

| | Turn 50 | 65 | 80 | 100 | 120 |
| --- | --- | --- | --- | --- | --- |
| Production | +1.2% (z 4.5) | +1.0% (z 2.6) | +1.8% (z 3.1) | +0.3% (z 0.4) | +1.2% (z 1.2) |

It holds 1.7% more cities at turn 65 (z 3.5) and 1.2% less Science at turn 100
(z -1.4). By turn 50 a seat has 0.05 Campuses and not 0.38, and has spent 3%
more on Settlers. The gain is real, small, and over by turn 100. On the 192
maps played after it was chosen it reads +1.2% at turn 50 (z 3.7) and +1.5% at
turn 80 (z 2.3).

**Queues by payback to the end, Science and Culture at 1.2**, on 144 maps: 2.8%
more Production at turn 160 (z 3.3), 4.7% at turn 180 (z 2.9), and 5.9% more
Science at turn 160 (z 4.2). It won 210 of those 288 games against 190 without.
Two of the three runs carried the early weight as well, which has faded by
then. Counting Science at 1.2 and not 0.6 costs 2.2% of the Production at turn
160 and buys 10.5% more Science (48 maps).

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

The second pass tried the first sixty-five turns again. Each row reads against
the first version on the same maps, 48 unless it says otherwise:

| Change | Production, turn 65 | turn 80 | turn 120 | Verdict |
| --- | --- | --- | --- | --- |
| A Settler, when one is due, ahead of the payback queue | -0.8% | +0.5% | +0.9% | 5.6% more cities at turn 65 and no more Production by 120 |
| Urban Planning ahead of God King | +0.7% | +1.7% | +5.1% | not repeated: with the learning weight and a shorter limit, -1.7%, -0.4% and +0.6% on 96 maps |
| Payback limit 25 turns to turn 50, with the learning weight (96 maps) | +0.7% | +2.3% | +0.8% | nothing over the weight alone |
| Luxuries improved for their Amenities, with both of those (96 maps) | +0.4% | +1.2% | +1.5% | no gain |
| All four, with the learning weight (96 maps) | -4.3% | -1.1% | -1.9% | worse |
| Citizens lean on Production to the end | | | | 2.3% more Production at turn 160, no more Science, and 63 wins to 68 without it |

A second Settler for the Monument in the opening book, in three orders, moved
Production at turn 65 by less than 1% on 96 maps.

Two choices were about the victory, so they were played to the end, 96 games
each:

- **Holding the opening to turn 160** kept the same Production lead and won no
  more than `jack`: 49 games to 47.
- **Aiming at Science from turn 1** won 108 games of 192 against the kept
  turn-120 switch, over two sets of maps. It also gave up 2 to 3% of Production at
  turn 80, 4% at turn 140 and 4% of its cities. This agent is the one that
  puts Production first, so the switch stays late; an agent built only to win
  should look at that result again.
