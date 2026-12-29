# Trade in private CPL free-for-all practice

Before seating players in the simulator, set
`game.duel_trades = Some(civvis::game::DuelTrades::CplFfa)`. Saves retain
`"cpl-ffa"`. Ordinary `CplPractice` games, team games and
[the two-player duel controls](CPL_DUELS.md) keep their existing choices.

The reference is Multiplayer Helper 1.8.0's
[CPL FFA preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L270-L289).
Its [trade window](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/ui/Replacements/diplomacydealview_MPH.lua#L102-L176)
excludes Gold, Gold per turn, strategic resources, Diplomatic Favor, cities
and captured spies. The preset also
[removes Military Alliances](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/sql/mph_alliance_no_military.sql#L7-L15).
The simulator checks both sides of a deal at proposal and acceptance,
including gifts, peace terms and earlier offers. Mission fees, Open Borders,
friendship and the other four alliance types keep their usual prerequisites.
The checks described here cover deals. Check the event's lobby settings
separately.

## Money on the diplomacy ribbon

The reference lobby enables all victories and ribbon yields. A seat sees
each met major's Gold rounded down to whole coins. A rival's Gold per turn
is unknown. The field stays at zero and provides no payment quote. The
acting seat keeps its exact balances.
The military number uses the simulator's estimate of the army alone,
rounded once after summing the units. Including a share of the treasury
would reveal fractional Gold through that number.

Multiplayer Helper [loads the standard ribbon](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/ui/ingame.xml#L57).
In the installed game, `Base/Assets/UI/DiplomacyRibbon.lua` lines 181–184
and 243–253 gate the readings by capabilities and contact. Lines 519 and
533–536 use `Round(GetMilitaryStrengthWithoutTreasury())` and
`math.floor(GetGoldBalance())`. The income display in
`DLC/Expansion2/UI/Replacements/DiplomacyDealView.lua` lines 2908–2912
belongs to the local player. The FFA preset removes the Gold trade
controls. To check these readings, run
`python3 tools/civ6_scripts.py grep --where ui 'GetMilitaryStrengthWithoutTreasury|GetGoldBalance|GetGoldYield'`.

## Quick Deals

The Gathering Storm deal screen lists available luxuries for each party.
Use `python3 tools/civ6_scripts.py grep PopulateAvailableLuxuryResources`
to find the function in the installed
`DLC/Expansion2/UI/Replacements/DiplomacyDealView.lua`.
The simulator quotes one spare luxury for
one missing luxury between met, living major civilizations at peace. Each
side must retain a copy. Only a seat's own uncommitted copies can go out.

On the usual trade turn, `view.quick_deals(seat)` returns `luxury` offers
with direction `swap`. The `item` is the luxury coming in. Pass the complete
`offer` and `request` through `Action::Trade`. Both quoted gains use the
viewer's own valuation of gaining a first copy for a spare, so the quote
reveals no rival city count. The simulator checks actual holdings and terms
again at commitment. A person can accept or decline before anything changes
hands. The live bridge receives no simulated offers.

## Peace offers

For each direct war with a met rival, the FFA seat's menu reflects whether
the two may settle this turn. This applies to sending an offer, accepting one
and signing with a city-state. The simulator checks again on commitment.
The seat gets no war record, expiry turn or reason for the delay. Refresh the
decision view each turn. The full board keeps the timing rules, including
the minimum war duration and Joint War commitments.

Fighting on an existing front or declaring war on a different rival leaves
an open peace option available. A new declaration or Joint War commitment
blocks immediate peace on the affected front. The planning seat tracks
only that change to its own menu, with no start date or combat history.
