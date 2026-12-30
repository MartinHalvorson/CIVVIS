# Trajan and Early Empire

In BBG and CPL practice, Trajan's capital and other settlements earn their
free City Center building when Trajan finishes Early Empire. A city founded
later gets its building immediately. The delay matters most in the capital.
A Monument there would produce two Culture per turn at full Loyalty before
any yield modifiers. Rome under Julius Caesar never earns this grant.
Gathering Storm keeps the immediate Monument for Trajan.

## What sets the timing

The installed game's `Base/Assets/Gameplay/Data/Leaders.xml` assigns
`TRAIT_ADJUST_NON_CAPITAL_FREE_CHEAPEST_BUILDING` to Trajan's Column at
lines 1092, 1511–1512 and 3642–3644. The amount is one. Despite the name,
`Modifiers.xml` lines 1090–1092 use the player's cities without a capital
exclusion.

BBG 7.5.1 [changes the subject requirement](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/Base/Rome.sql#L5).
Its [generated civic requirements](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/sql/_utils.sql#L50-L58)
test whether the player has Early Empire. The
[leader description](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/7.5.1/lang/english.xml#L1412-L1415)
specifies founded cities.

## How practice resolves the grant

At the first completion, the simulator checks each city Trajan founded
and still owns. It chooses the cheapest eligible City Center building
using the city's production menu. That usually means a Monument. If the
city has built one and knows Pottery, a Granary can be next. A grant
clears the same work from the queue as an immediate purchase. It spends
no Gold and cannot award a second copy.

The [tests](../src/game/leader_remainders/trajan/tests.rs) include a
ten-player Online start, a completed Monument already in
place, work in progress and changes of ownership. The treatment of
captures follows BBG's description. Queue handling and ties between
equally priced buildings follow simulator conventions. Those edge cases
still need a matching Firaxis turn record.
