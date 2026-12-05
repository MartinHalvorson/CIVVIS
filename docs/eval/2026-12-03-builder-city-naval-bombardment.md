# A Builder can enter its city under ranged naval fire

In T9's native Deity Online Pangaea duel `civvis-t9-20261203T150534Z`, a
Zulu Builder (393220) stayed at (40,15) on turns 26, 36 and 39. The host
verified a one-turn path into Umgungundlovu at (40,16). The city's native
readback was undamaged, but the Builder's move was refused each time for
a visible barbarian Quadrireme. The named reason was the ship's BaseMoves
radius, not a native path into the city. This comes from the same 35 Builder
capture holds in the match, including 17 attributed to Galleys or Quadriremes.
The other eight of those 17 were to water and are not false holds of this kind.

The installed `Units.xml` identifies the Quadrireme as naval ranged.
A naval ranged strike can wear down an enemy city, not move the ship into
and capture it. When a host-observed ship has that ranged class and no
active coastal-raiding ability, its distance circle does not by itself make
the Builder's own city center capturable. Keep any positive native path,
other visible threats in the same batch, the naval-melee gate, raid-capable
units, ownership and unknown-terrain checks. Keep the existing ordinary-land
exception and the separate Settler check. City coordinates are read once per
pre-actuation batch, where the guard leaves ownership unchanged.

The Lua test puts the actual Builder and Quadrireme at the turn-26 native
coordinates. Before the change the host shim refuses the destination. The
regression keeps holds for water, another player's city, a district, unknown
terrain or ability, active raiding, a positive native path and a separate
Galley in range. An accepted move in this harness does not measure native
capture probability, Builder output or an effect on the Deity win rate. Check
those results in the next eight eligible native T9 Deity games.
