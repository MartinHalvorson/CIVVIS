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

@@RESULTS@@

## What was tried and dropped

Each row is one change to the settings above: 48 maps, six players, 96 games
closed at turn 125, beside `jack` at the same tables. The kept settings are the
first row.

| Change | Production, turn 80 | turn 100 | turn 120 |
| --- | --- | --- | --- |
| **Kept: Industrialization after Education** | +6.0% | +15.5% | +30.5% |
| No research goal | +6.3% | +10.5% | +19.6% |
| Industrialization after Apprenticeship | +5.4% | +15.0% | +29.5% |
| Idle Gold buys by payback too | +5.5% | +14.6% | +28.4% |
| Builders clear unworked Woods (no research goal) | -1.9% | +1.6% | +11.0% |
| A city due a Settler is left to train it (no research goal) | +6.2% | +10.4% | +19.5% |
@@MORE@@

Two choices were about the victory, so they were played to the end, 96 games
each:

- **Holding the opening to turn 160** kept the same Production lead and won no
  more than `jack`: 49 games to 47.
- **Aiming at Science from turn 1**, beside the kept turn-120 switch on two
  sets of maps, won 108 games of 192. It also gave up 2 to 3% of Production at
  turn 80, 4% at turn 140 and 4% of its cities. This agent is the one that
  puts Production first, so the switch stays late; an agent built only to win
  should look at that result again.
