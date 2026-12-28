# City-states in private Premier practice

The installed [Premier stack](CPL_MATCHES.md) and the simulator have the
same 48 city-state identities. A match seats 12 of them. The [opening
importer](CPL_REPLAY.md) resolves six historical names, including Lisbon
as Mogadishu, Babylon as Anshan and Antioch as Venice.

The table describes the unique bonuses for suzerains. Envoy tiers are a
separate calculation. The BBG rules apply in both `bbg` and `cpl_practice`.
Ordinary games retain the Gathering Storm values.

| City-state | BBG behavior |
| --- | --- |
| Geneva | Five additional percentage points for Eurekas, including during war. No peacetime science multiplier. Inspirations are unchanged. |
| Hattusa | Two units per turn of each strategic resource the player can see. Improving a deposit no longer stops the grant. |
| Zanzibar | Cinnamon immediately. Cloves require Banking. Each serves up to six cities. |
| Mexico City | One Amenity for an active Aqueduct, including replacements. The existing regional range bonus continues. |
| Johannesburg | One Production per improved resource class in the city. Ballistics and Industrialization each add one more per class. |
| Jerusalem | One Gold in each city with an active Holy Site. The existing religious pressure effect continues. |
| Ngazargamu | A 10% discount on eligible land unit purchases per active Encampment tier. Barracks, Stable, Basilikoi Paides and Ordu share the first tier. Armory and Military Academy each add one. |
| Nan Madol | One Culture per eligible coastal district and another after Exploration. City Centers, wonders, Aqueducts, Canals, Dams, Neighborhoods and Spaceports are excluded. |
| Anshan | Both Eleanor leaders are excluded from the Great Work Science bonus. Other leaders keep the writing, artifact and relic yields. |
| Chinguetti | Four Faith on each outgoing route, domestic or international, independent of followers. |
| Singapore | Two Production per international route. Two routes to the same player both pay. A city-state destination qualifies. |
| Mogadishu | Two Gold per international route and trader protection on land and water. |
| Venice | Two Gold per luxury resource in the destination city of an international route. |
| Kumasi | Two Culture per route to a city-state, plus one Culture and one Gold per active specialty district in the origin. |
| Samarkand | Two Gold and one Faith per intact Trading Dome in the origin of an international route. |

## Check a balance change

Run [local qualification](CPL_QUALIFICATION.md) against a fresh private
game. The [database checks](../tools/test_civ6_cpl_suzerains.py) follow
the link from the city-state trait through the suzerain condition to the
active modifier. Stock rows can remain in the database after a mod replaces
the attached bonus. Checking the stock modifier ID alone would miss Geneva
and Chinguetti.

The [simulator cases](../src/game/city_state_unique_tests/league.rs)
compare all three profiles, including the effects of pillaging, losing
suzerainty, owning multiple routes to the same partner and reaching an
unlock. Check both the income shown for a route and the income the city
receives. For strategic resources, compare one resource with the batched
turn calculation.

```sh
CIVVIS_CPL_DATABASE="$CACHE/DebugGameplay.sqlite" python3 -m unittest tools.test_civ6_cpl_suzerains
python3 tools/harness_share.py --only src/game/city_state_unique_tests/league.rs
```

## Johannesburg production

BBG 7.5.1 puts the amount and yield on each parent attachment, leaving
its nine child modifiers without those arguments. Three requirements
test for any improved bonus, luxury or strategic resource, respectively.
The active technologies each repeat the three tests. Count each class
once per city, even when several improved resources belong to it.

A private Firaxis replay measured the change at the suzerain transition
on turn 129. The player had Industrialization and lacked Ballistics.
All 13 cities matched the predicted change in Production from modifiers.

| Improved classes | Cities | Additional Production per city |
| --- | --- | --- |
| 1 | 3 | 2 |
| 2 | 4 | 4 |
| 3 | 6 | 6 |

The simulator tests both technologies independently and together. The
other technology combinations still need comparable in-game observations.
Keep saves, private maps and raw yield breakdowns outside the repository.

## First city production

BBG 7.5.1 runs its balanced capital check on a city-state's original
Palace as well as on major capitals. A qualifying tile receives one
Production before the city-state multiplier, or half a point in the
city's income. The grant belongs to the city and leaves the tile unchanged.
It gives the city-state neither a team seat nor a domination capital.

Two private turn-two recordings on Tilted Axis and Rich Riverlands
covered all 24 city-states. With the same city sites and worked tiles,
8 of 24 cities matched before the correction. The other 16 lacked
exactly half a point of Production. All 24 then matched Firaxis in
Food, Production, Gold, Science, Culture and Faith within 0.004 per yield
to allow for rounding. With independent worker choices, 17 of 24 chose
the same tile and 20 of 24 had matching income. Compare worker choices
separately when evaluating strategy.
