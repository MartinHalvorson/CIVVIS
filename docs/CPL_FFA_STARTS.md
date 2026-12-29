# Generated openings for private free-for-alls

`Game::new_ffa_practice(seed, script, leaders)` prepares all ten independent
seats before their first sight of the map. Pass an empty list for a draw or
ten leader IDs, one per civilization, in lobby order. A requested leader
does not take a teammate's position on East-West. All ten seats use
Prince, Online speed and level zero. Fifteen city-states start with their
own Settlers. An ordinary `Game::new_with` keeps its existing setup.

This procedure uses the same [starting resource and water checks](CPL_MAPS.md)
as the team simulator, with no assignments to a front or rear line.

1. Assign sites using start biases. For a dry coast, look for a short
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
This simulator approximation does not import a Firaxis save, reproduce
the entire Better Balanced Maps resource distribution or implement an
event's remap vote. Use it for comparisons between two seats playing the
same opening. It cannot establish tournament eligibility.
