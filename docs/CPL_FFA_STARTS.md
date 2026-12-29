# Generated openings for private free-for-alls

`Game::new_ffa_practice(seed, script, leaders)` prepares all ten independent
seats before their first sight of the map. Pass an empty list for a draw or
ten leader IDs, one per civilization, in lobby order. A requested leader
does not take a teammate's position on East-West. All ten seats use
Prince, Online speed and level zero. Fifteen city-states start with their
own Settlers. An ordinary `Game::new_with` keeps its existing setup.

## Resource distribution

The [MPH free-for-all preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L270-L289)
sets resources to 3 and BBSStratRes to 1. Before selecting city sites,
use the [BBM 1.40.1 rates](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBS_ResourceGenerator.lua#L51-L69).
The [Abundant option](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBS_ResourceGenerator.lua#L131-L142)
raises the placement target from 29% to 32%. Luxuries take 20% of that
budget, strategics 19% and bonus resources the remainder. The final tile
count depends on terrain, water, resource eligibility and start balancing.

On Balanced starts, the [land strategic weight](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/Utility/BBS_ResourceGenerator.lua#L548-L576)
is 1.2. The [Primordial script](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedStarts/blob/4261c6c696336db7976caa185aabad598e6b53a2/Data/BBS%20Maps/primordial.lua#L128-L135)
defines `startconfig` but passes `startConfig` to the generator. The
simulator assumes the fallback to Standard for that pass. In the two
water bands BBM uses a divisor of six for strategic placement and a
smaller adjacency penalty for both luxuries and strategics.

## Starting sites

This procedure uses the same [starting resource and water checks](CPL_MAPS.md)
as the team simulator, with no assignments to a front or rear line.

1. Assign sites using start biases. If a land start falls on a passable
   wonder, try legal sites within two tiles on the same continent.
   A major without a legal land start or a designated sea start fails
   the setup. For a dry coast, look for a short
   river or a suitable neighboring plot. Retain saltwater starts for
   leaders with that preference.
2. Move deposits off capital sites where possible, check Horses and Iron
   close by and move late strategic resources out of the first two rings.
   Try for two or three nearby luxury deposits using the native land
   luxuries of that continent.
3. Place major units. When choosing the city-state sites, seek more than
   six tiles of separation from each major. A city-state claims no
   territory until its own opening turn. A map that cannot accommodate
   all fifteen city-states fails the requested setup.

The map generator can lack a legal tile for a deposit, a replacement
coastal site or a more distant city-state. Inspect the board after a
trial. Keep each planned start in the record, including failed setups.
This simulator uses its own terrain, placement order and random
stream. It does not import a Firaxis save, produce identical resource
locations or implement an event's remap vote. Use it for comparisons between two seats playing the
same opening. It cannot establish tournament eligibility.
