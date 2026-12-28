# Private map review

The [Premier League rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
describes technical remaps and ordinary remap votes separately. Apply these
checks to both sides of a private comparison before inspecting the outcome.
Keep the same draft. If a roll is rejected, record the reason and use the next
roll for **both** games. Keep all rejected starts for review.

## Technical evidence

The private observer helper takes starting plots, including city-states, and
looks for a set of sites reachable from each player's spawn. Each site must
be at least four hexes from the others and from all starts. Each trip can use
up to seven turns. The settler must still have movement to found a city that
turn. The helper uses two moves per turn, terrain and feature costs, river
crossings, passability and the host's own adjacency and distance functions.
It counts only land paths and assumes no roads or leader bonuses.

* Count four cities including the capital on Lakes, Pangaea, Rich Highlands,
  Rich Riverlands and Seven Seas. The private check treats Pangaea Ultima
  East–West as a Pangaea variant under the same four-city requirement.
* Count three on Continents & Islands, Primordial and Tilted Axis.

The compact result lists coordinates and arrival turn for each additional
site. No route or hidden map data goes to the players. This checks opening
geography independently per player. It cannot predict later borders,
military blocks, city races or changes to movement. A conservative search can
miss a legal route. A population drop to one through turn ten also requires
review of its cause. A flag calls for review before voting. Only an accepted
technical decision grants a new roll without charging a token.

## Generated practice starts

On balanced Premier maps outside East vs West, the simulator checks the
two rings and expansion paths before placing units. A deficient start can
move up to six tiles on its continent. A new site must preserve spacing,
coastal access, any satisfied civilization bias, the estimated site quality
and the other players’ existing expansion room. It cannot cover a resource
or put a village within three tiles.

For a team confined to one continent, the generator can exchange two
compatible sites between teams if both teams then span continents. The
draft, team order and terrain stay fixed. If no legal correction exists,
the ordinary review still flags the opening. This pass cannot change a
recorded BBM board.

## Ordinary votes

Record one JSON array per fixture, with one entry for each successive roll.
Use distinct roll IDs. A technical decision records the turn it was granted
and the evidence. A vote records eight booleans in the uncast order
`1 2 2 1 2 1 1 2`. The following private example consumes team 1's token
on the second roll and keeps the third roll.

```json
[
  {"roll":"A","kind":"technical","turn":1,"evidence":"verified start gap of nine"},
  {"roll":"B","kind":"vote","turn":10,"votes":[true,false,false,true,false,false,false,false],"confirm":11},
  {"roll":"C","kind":"vote","turn":10,"votes":[false,false,false,false,false,false,false,false]}
]
```

Run `python3 -m tools.civ6_control.cpl_remap decisions.json` to check the
record. Each team starts with one token. A split counts as yes. A team
without a token must vote no. Private games charge each team that votes yes.
A successful vote is confirmed after turn ten rolls over. If both tokens are
gone, use `{"roll":"D","kind":"keep","turn":10}` for the next valid map.

A null `final` means a new roll is still needed. This verifier checks the
decision record. It cannot grant an official ruling, confirm the contents
of an evidence reference or conduct an MPH vote on behalf of humans.
