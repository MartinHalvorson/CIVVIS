# Liang in the league simulator

The BBG and Premier practice rules use four establishment turns. Guildmaster
adds a Builder charge. Reinforced Materials protects against disasters and
adds one Production on each Floodplain or Volcanic Soil. Agriculture adds one
Food on improved resources and on City Centers settled on a resource.
Zoning Commissioner follows Agriculture and adds one Production on the same
tiles. A pillaged improvement does not pay either bonus.

Parks and Recreation follows Reinforced Materials. Its City Park requires
Games and Recreation and flat land. A city can have one. It supplies three
Science, two Culture, two Housing, one Amenity and two Appeal on adjacent
plots. Liang can leave after construction. A Builder can make a Fishery
with Celestial Navigation even before Liang is appointed.

Housing Boom follows either Parks and Recreation or Zoning Commissioner.
The host attaches unrestricted district Housing and Amenity modifiers and
describes them as applying to every district and Wonder. The simulator counts
one of each for the City Center, every working district and every working
Wonder. That treatment of pillage and ruins follows the simulator's existing
district rules. It has not been confirmed in a live game.

[The projection](../tools/civ6_bbg_liang.py) checks the tile conditions, Builder
permissions and improvement modifiers. The reconstructed cache can retain an
obsolete Water Works prerequisite because it lacks deletion cascades. The
generator drops that edge only when BBG has removed Aquaculture itself.
[Private checks](../tools/test_civ6_cpl_liang.py) and the
[governor tree comparison](../tools/test_civ6_cpl_governor_trees.py) read the
resolved Premier database independently. [City tests](../src/game/governor_runtime_tests/liang.rs)
check both branches, yields, Builder choices, Housing and Amenities.
