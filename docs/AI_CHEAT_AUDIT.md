# Human-Rules and Cheat Audit: RHAI v5.227 Beta and CIVVIS

This reference document records every departure from strict human-player rules
("cheating") found by line-by-line source and database audits of:

1. **RHAI v5.227 Beta (`rhai-5-227`)** — RomanHoliday's AI Rework v5.227 Beta
   (Steam Workshop item `3840533557`).
2. **CIVVIS** — across its live seat controller (`CivvisControl` +
   `civvis_orders`), its Steam Workshop mod (`CIVVIS AI fix`), its opt-in
   diagnostic handicap modes, and its native simulator (`civvis` /
   `gene_screen`).

It serves as an engineering audit reference for evaluating and calibrating
[Scale of Cheating](CHEAT_SCALE.md) star ratings in the future.

---

## Audit Standard: What Counts as Not Playing by Human Rules

Every system below is evaluated against the same strict baseline — **a single
human player sitting at an unmodded Civilization VI UI screen on even terms**:

1. **Economic and Rule Parity**: Same unit, building, district, tile, upgrade,
   maintenance, and strategic-resource prices; no free units, yields, charges,
   movement refunds, or prerequisite bypasses.
2. **Action Legality**: Actions obey 1-unit-per-tile (1UPT), air-slot capacity,
   district population caps, permanent district/wonder placement, movement
   costs, establishment timers, Anarchy, and policy-unlock windows.
3. **Information Parity (Fog of War and UI Visibility)**: Access only to map
   tiles, units, strategic resources, shuffled tech/civic nodes, and rival
   statistics that unmodded Civilization VI's UI legally exposes to that seat
   at that moment.
4. **Seat Independence and Target Symmetry**: No hidden cross-seat
   coordination, puppet diplomacy, or asymmetric `IsHuman()` targeting rules.

---

## Side-by-Side Summary Matrix

| Dimension | RHAI v5.227 Beta (`rhai-5-227`, default SP/1H) | CIVVIS Live Seat (`CivvisControl`, default unhandicapped) | `CIVVIS AI fix` Workshop Mod (`tools/civ6_control/rivals/`) |
| --- | --- | --- | --- |
| **Database yield / cost / combat bonuses** | **141+ active AI-only SQLite modifiers** at Prince+ (`-1..-4` upkeep, `45–95%` upgrade discounts, `-20%` strategic unit cost, `+30–100%` district/WMD prod, extra strategics + free Uranium, Siege Move-and-Shoot, `+1` Amenity/Luxury, `+10` Loyalty, permanent Rationalism, spy/tourism/free-unit tiers) + **3 hidden AI-only WMD units** | **Zero** (`<UpdateDatabase>` and `<AddGameplayScripts>` absent from `<InGameActions>`) | **Zero mod-added bonuses**. Out-of-the-box `CIVVIS_BONUSES = 'difficulty'` keeps stock Firaxis difficulty bonuses (`+8%` Sci/Cul/Faith, `+20%` Prod/Gold, `+10%` XP on Prince); **`Lv 4 (Prince) - No bonuses` (`fair4`)** strips all bonuses to **zero** |
| **Scripted unit discounts & spawning** | **30–50% era discounts** stacking to **70–99.25% off** AA/Nuclear Sub/Nuclear Bomber/Siege/Support; frozen Builder/Trader/Religious costs; **75%-off Loss-Comp tokens & 100% refunds**; direct `Units:Create` with **0 strategics spent**, **full move/attack on spawn**, **1UPT up to 8 units**, air-slot/building bypasses, anytime Faith Settlers/Builders, Faith Air/Naval via GMC | **Zero** (all training/purchases go through stock `CityManager` at 100% engine cost and resource deduction) | **Zero** scripted Gold or Faith purchases (`Cities.lua` uses `CityManager.RequestOperation(BUILD)` after `CanProduce`) |
| **Free formations & upgrades** | **1 standalone unit promoted to 2-unit Corps / 3-unit Army for 0 cost** when `> 10` tiles from human cities; auto-upgrades **spend 0 strategics**, keep full MP, ignore 2x/3x Corps/Army & game-speed costs, and work in non-suzerain CS / Allied land | **Zero** (stock `UnitCommandTypes.FORM_CORPS` / `FORM_ARMY` / `UPGRADE` only) | **Zero** |
| **Treasury & credit manipulation** | **Spy-proof / deal-proof hidden vaults** (`RH_VAULT_*`) + bailout drip; **same-turn double/triple-spend `SteadyGold` re-minting** + CS levy ratchet; **90% forgivable 0%-interest credit** for Encampment/Barracks/Armory & `120g` Gov Plaza without Reyna; free pre-civic policy clear | **Zero**; actively blocks Civ VI's C++ free mid-turn policy-unlock bug (`CivvisPolicy.changeWindow`) | **Zero**; `Cards.lua` checks `GetCostToUnlockPolicies() == 0` (overwriting C++'s auto-slotted cards at most once on a free civic-completion turn) |
| **`WorldBuilder` / direct map & city edits** | **Destroys & relocates placed Districts and started Wonders**; Ludwig 0-hammer Wonder stamps; custom-formula tile buying + human-only contested tile sniping; **free instant Missile Silos**; remote `67g`/`134g` tile improvements without Builders; 0-charge Roman Forts; remote Railroads; 2x-range WMD aircraft teleports into pillaged Aerodromes; **human-only Settler spite-deletion** | **Zero** direct Gameplay or `WorldBuilder` calls anywhere | No district/wonder deletion, no remote improvements, no spite-deletion. Uses `SetImprovementType` + property charge counter for AI Builders, `cities:Create` + `Kill` for AI Settlers, and `MoveUnit`/`PlaceUnit` hop over friendly units (see Part 2, Section 2.2.G for subtle engine side effects) |
| **Fog of war, stealth & hidden rival state** | **Full omniscient map-hack**: sees all submerged Submarines, invisible `UNIT_SPY`s, unrevealed strategics (`+3.0` district stamp bonus), rival city build queues, WMD counts, slotted policies, unsettled human Settlers, and **exfiltrates human MP client stats over network** (`RH_SelfReport_UI.lua`) | Map tiles, unrevealed strategics, shuffled trees, stealth units (`IsUnitVisible`), `UNIT_SPY`, and unmet civs strictly filtered. **Gaps found**: (1) World Congress pre-ballot peek of AI cast votes/Favor spend when `deploy/live-policy.txt` switches are armed; (2) WC default Heritage Great Work & global per-city religion counts; (3) met rivals' fogged total `population` & `city_count`; (4) systematic reads of stock UI's live stale-fog plot/banner values; (5) met CS `EarlyEmpire` bit | Active enemy unit sight checks `IsVisible` + `IsUnitVisible`. **Gaps found**: (1) `foundPantheon` reads black-shroud terrain/features in city rings 2–3; (2) `claimWonder` / `timber` / `offered` check raw `GetResourceType()` and `Settle`/`Crew` rely on `IsResourceVisible` without `HasTech` (Oil quirk); (3) `occupied()` checks `MapLayers.ANY` without `IsVisible`/`IsUnitVisible`; (4) stale-fog live plot/city reads (`CIVVIS_LAST_SEEN=0` default; `Settle.lua` `knownCities` lacks `HasMet`) |
| **Multi-seat collusion & `IsHuman()` targeting** | **Fake AI-AI puppet wars to feed AI Australia `+100%` Prod**; human-only multi-AI war coalitions, FoW Settler-snipe wars, `1.5x` nuke & `1.15x` naval human targeting; pre-contact AI peace sanctuaries & forced AI-AI peace (`+40%/turn` when fighting a human); C++ deal-refusal override + spoofed leader dialogue | Independent in Single Player and `--free-for-all` Hot Seat / CPL. When `--free-for-all` is omitted in multi-seat Hot Seat, CIVVIS seats default to cooperative non-aggression (`HotseatSeatsNeverWar`, `shares_the_win`, spy/faith sparing, unmet fellow-seat religion check) | Turn-1 pre-contact playbook assignment & Prophet lane swap across AI seats; `mayStrike` Settler escort/detour near peaceful **human** soldiers within 4 visible hexes; AI-only proactive luxury swap offers & bilateral private-city surplus split (`fairTerms`) between CIVVIS AIs. Symmetric war targeting (`0` `IsHuman()` war bias) |

---

# Part 1: RHAI v5.227 Beta (`rhai-5-227`) Audit

## 1.0 Audited Artifact, Lobby Text, and Default Configuration

- **Pinned Workshop artifact** (`tools/civ6_control/rival_mods.py`): key
  `rhai-5-227`, Steam Workshop item `3840533557`, `workshop_updated =
  1798591712`, SHA-256 content digest
  `2ba2c011271a677b7fa69ce0c7cb6f967b2b6171b066caa762a5f1b5da93cebc`
  (`RHAI_V5_Beta.modinfo`, 199 active `UpdateDatabase` SQL/XML files, 81 Lua
  files / 74,351 lines).
- **Lobby description vs. behavior**: `core/Other/RH_AI_Loc_Text.xml:16-27`
  labels the setup header `"AI Behaviour (no bonuses)"` with tooltip `"RHAI
  doesn't raise the AI's difficulty bonuses"`.
- **Default setup parameters** (`core/GameSetup/RH_Parameter_Setup.sql:1-67`):
  - `RH_AI_CONFIG_MP_COMPAT = 0` (`Automatic`): `core/Ops/RH_AT_Utilities.lua:104-161`
    maps `0` to **Step 5 ("Everything")** in Single Player, Hot Seat, and
    1-human network games, and to **Step 3 ("Balanced")** in 2+ human network
    games:
    - Step 1 (`Safe`): SQL/XML database bonuses + AI planning/diplomacy Lua.
    - Step 2 (`Extended`): + WMD targeting / aircraft rebase Lua.
    - Step 3 (`Balanced`, 2+ human online default): + `RH_m023.lua` discounted
      `Units:Create` spawning, `WorldBuilder` building purchases, hidden gold
      vaults, `SteadyGold` double-spend re-minting, free policy clears.
    - Step 4 (`Aggressive`): + free FoW 1-unit-to-Corps/Army promotion,
      0-resource auto-upgrades, `WorldBuilder` district/wonder deletion &
      relocation, custom tile buying, loss-compensation tokens (SP/1H).
    - Step 5 (`Everything`, SP / Hot Seat / 1H default): + contested human
      border tile sniping, FoW emergency 1-HP unit upgrades, full mutators.
  - `RH_AI_CONFIG_LATE_STRATEGICS = 1` (Default ON)
  - `RH_AI_CONFIG_FREE_URANIUM = 1` (Default ON — added in v5.227)
  - `RH_AI_CONFIG_SIEGE_MOVE_SHOOT = 1` (Default ON)
  - `RH_AI_SETTINGS = 1` (`LOWER_DIPLO_OFFSET`, Default ON)
  - `RH_AI_CONFIG_STARTING_UNITS = 0`, `RH_AI_CONFIG_STARTING_SETTLERS = 0`,
    `RH_AI_CONFIG_EARLY_AGG = 0`, `RH_AI_CONFIG_CITY_ASSAULT = 0` (Default OFF)

---

## 1.1 Lua Unit Spawning, Discounts, Free Corps/Armies, and Rule-Breaking Upgrades

### A. Stacked Unit Purchase Discounts (`core/Strategies/m01/m03/m09/RH_m023.lua`, Steps 3–5)
Instead of paying `Cost * 4` Gold (plus civ-wide escalation on civilian and
religious units), `RH_m023.lua` computes custom prices and spawns units
directly:

- **Global Era Discount on All Non-Settler Gold Purchases** (`L2446-2480`,
  `L3785-3803`): **30% OFF** (`0.70x`) in Eras 2–4 (Medieval–Industrial) and
  **50% OFF** (`0.50x`) in Eras 5–8 (Modern–Future).
- **Settler Gold Discounts** (`L231-249`, `L3046-3092`, `L3805-3842`): **50%
  OFF** (`160g` vs. `320g` unescalated base) on the first 2 vault Settlers per
  AI, then **35% OFF** (`0.65x` base, ignoring full civilian escalation) on
  every subsequent Settler. Stacks multiplicatively *again* with Monumentality's
  `0.70x` (`35%` / `45.5%` of vanilla unescalated price vs. human `70%` of
  escalated price).
- **Zero Cost Escalation Forever**:
  - **Builders** (`L251-253`, `L5327-5358`, `L10520-10528`): Frozen at base
    `50 * 4 = 200g` forever (`140g` in Eras 2–4, `100g` in Era 5+), and **flat
    `100 Faith`** forever regardless of how many Builders the AI has bought.
  - **Traders** (`L5492-5518`): Frozen at base `40 * 4 = 160g` (`112g` Eras
    2–4, `80g` Era 5+) with zero per-Trader inflation.
  - **Religious Units** (`L257-261`, `L5662-5763`): Frozen at flat `200f`
    Missionary, `400f` Apostle, `280f` Guru, `320f` Inquisitor forever (plus a
    further `0.85x` cut with Holy Order, where humans face runaway per-purchase
    Faith escalation).
- **Multiplicative Class Discounts (Stacking with Era Discounts and 75% Loss-Comp)**:
  - **Anti-Air Gun & Mobile SAM** (`L248-250`, `L5177-5276`): `0.06x` base
    (**94% OFF**) x `0.50` Era 5+ = **97% OFF** (~`64g` instead of `2,160g`),
    or **99.25% OFF (~`16g`)** with a Loss-Compensation token.
  - **Custom AI Nuclear Submarine** (`UNIT_RH_AI_NUCLEAR_SUB`, `L275-277`,
    `L10700-10725`): `0.10x` base (**90% OFF**) x `0.50` Era 5+ = **95% OFF**
    (`136g` instead of `2,720g`), up to 4 subs.
  - **Custom AI Nuclear Bombers** (`UNIT_RH_NUCLEAR_BOMBER` /
    `JET_BOMBER`, `core/Ops/RH_NuclearBombers/RH_m005.lua:125-131, 413-605`,
    Step 2+): Charged `0.75 * Cost` instead of `4 * Cost` = **81.25% OFF**
    (`420g` vs. `2,240g` and `525g` vs. `2,800g`), up to 5 active bombers.
  - **Siege Units** (`RH_m023.lua:270-273, 4189-4247, 10925-10935`): `0.80x`
    all siege, stacked with `0.60x` on Bombard/Artillery/Rocket Artillery =
    **66.4% OFF** in Eras 2–4, **76% OFF** in Era 5+ Gold, and **92.8% OFF**
    in the Grand Master's Chapel Faith loop (`L10927`, double-applying `0.30`).
  - **Observation Balloon / Drone** (`L267, 5052-5105`): `0.30x` base ->
    **79%–85% OFF** (`144g` Drone vs. `1,680g`).
  - **Medic / Supply Convoy** (`L268, 5107-5175`): `0.40x` base -> **72%–80%
    OFF**.
  - **Biplane** (`L274, 4282-4292`): `0.60x` base -> **70% OFF** in Modern+.
  - **Bundled Settler Escort** (`L10248-10265`): Spawns a companion Warrior /
    Swordsman / Line Infantry alongside a vault Settler for `0.25x` list price
    (**75%–87.5% OFF**).
  - **Opening Scouts & Naval Raiders** (`L139-208, 9621-9717`): Up to 2–3
    opening Scouts and 3 Ancient/Classical Galleys/Quadriremes bypass normal
    gold reserves (`50%` off after turn 18).

### B. Loss-Compensation Refunds and 75%-Off Tokens (`core/Strategies/m01/m03/m42/RH_m035.lua:174-232`, Steps 4–5 SP/1H)
Whenever an AI unit disappears outside direct `Events.Combat` / `UnitCaptured`
(bankruptcy disband, nuclear blast, flood/volcano/storm, or city-capture unit
deletion):
- If purchased within the last **10 speed-scaled turns**, the AI receives a
  **100% full Gold refund** (`RH_VAULT_REFUND`, `L200-218`).
- Otherwise, the AI receives **`+1` Loss-Compensation Token** (`RH_LC_LAND` /
  `RH_LC_SEA`, capped at 12 land + 12 naval, expiring after 30 scaled turns),
  slashing the next spawned unit's already-discounted price by an additional
  **75% OFF (`0.25x`)** (`RH_m023.lua:3018-3044, 3790-3803`).

### C. Direct `Units:Create` Engine Bypasses (`RH_m023.lua:2803-3167`, `RH_m005.lua:413-605`)
1. **Zero Strategic Resources Deducted**: `ChangeResourceAmount` is never
   called on unit creation. Custom Nuclear Bombers, Nuclear Subs, GMC Faith
   Tanks/Artillery/Bombers, and Support units do not even check `stock > 0`.
2. **Full Movement and Attack on Purchase Turn**: `UnitManager.FinishMoves` is
   never called; every Lua-bought military, naval, air, or civilian unit moves
   and attacks immediately on the turn it spawns.
3. **1UPT and Air-Slot Capacity Overflow**: Spawns up to **8 stacked units** on
   already-occupied City Centers and Encampments (with `core/UI/RH_BSMFix.lua:43-50`
   overriding `UnitFlagManager` so the UI does not crash on illegal multi-unit
   stacks), and spawns Nuclear Bombers onto full Aerodromes/Cities past air
   capacity.
4. **Building, District, Religion, and Governor-Timer Bypasses**:
   - Spawns Missionaries without a Shrine and Apostles/Gurus/Inquisitors without
     a Temple, forcing the AI's founded religion via `SetReligionType` even in
     cities converted to a rival's religion (`RH_m023.lua:5710-5763`).
   - Gold-spawns Fighters/Bombers without a Hangar or Airport (`L4259-4307`),
     and Faith-spawns Bombers/Jet Bombers via Grand Master's Chapel in cities
     **with no Aerodrome at all** (`L10941-10952`).
   - Grants Victor's *Embrasure* free promotion XP immediately upon assignment
     without waiting 5 turns for `IsEstablished()` (`L1993-2065`).

### D. Illegal Faith Purchases (`RH_m023.lua:10494-10528, 10860-10986`)
- **Anytime Faith Settlers and Builders Without Monumentality**: Spawns
  Settlers (`200f–240f`) and Builders (`100f`) for Faith in any Normal, Dark,
  or non-Monumentality Golden Age once Faith >= `320`.
- **Faith-Buying Air and Naval Units via Grand Master's Chapel**: Human GMC
  permits **Land** combat units only; `RH_m023.lua:10912-10975` Faith-spawns
  `UNIT_BOMBER`, `UNIT_JET_BOMBER`, and `DOMAIN_SEA` fleets (`Frigate`,
  `Battleship`, `Missile Cruiser`, `Destroyer`, `Submarine`, `Ironclad`).

### E. Free 1-Unit -> Corps / Army Promotion Out of Human Sight (`core/Strategies/m01/m03/m06/RH_m020.lua:107-332`, Steps 4–5)
Every 2 turns after Nationalism / Mobilization (until **40%** of the AI's army
are Corps/Armies), `RH_m020.lua` selects a standalone unit and calls
`unit:SetMilitaryFormation(CORPS / ARMY)` — **consuming zero second or third
units, zero Production, zero Gold, and zero Strategic Resources**. Line `42,
169-192` enforces `RH_AF_HUMAN_BUFFER = 10` (scanning human city coordinates
through fog of war) so a unit never mutates into a Corps or 3-star Army within
10 tiles of a human city where the player might see it happen.

### F. Zero-Resource, Full-Move, Foreign-Territory Auto-Upgrades (`core/Strategies/m01/m03/m11/RH_m025.lua:126-823`, Steps 4–5)
- Checks `stock >= 1` (`>= 5` for Oil/Aluminum/Uranium) and **deducts 0
  Strategic Resources**.
- Replaces units via `Destroy` + `Units:Create` (copying XP/promotions/formation)
  with **full movement and attack on the upgrade turn**.
- Upgrades inside **any City-State territory (even without Suzerainty) or
  Allied territory** (`L435-466`; humans require own or Suzerain territory).
- Charges `max(40, (toCost - fromCost) * 2)` before upgrade discounts —
  **ignoring 2x Corps and 3x Army cost multipliers (50%–66.7% off) and
  Epic/Marathon speed multipliers (33%–67% off)** while chain-skipping up to 12
  unit tiers in one action (`L377-409`).
- **Fog-of-War Emergency 1-HP Upgrade Pass** (`L625-823`, Step 5): Upgrades
  wounded units outside human sight (`> 10` tiles from human cities) with 0
  cooldown from hidden `RH_VAULT_G`.

---

## 1.2 Hidden Vaults, Double-Spend Credit Minting, Credit Districts, and Free Policy Swaps

1. **Spy-Proof, Deal-Proof, Insolvency-Proof Hidden Vaults** (`RH_m023.lua:407-422, 9835-10035`, `RH_m105.lua:235-248`, Steps 3–5):
   - Skims 45%–95% of gross GPT each turn into hidden player properties
     `RH_VAULT_G` (cap `1,500g–2,000g`), `RH_VAULT_TR`, `RH_VAULT_OD`, and
     `RH_VAULT_F`.
   - Vaulted gold cannot be stolen by human Spy *Siphon Funds*, does not appear
     on the diplomacy screen, shields savings when Immortal/Deity free-unit SQL
     triggers drain `-40%/-80%/-95%` of visible treasury, and feeds a `Bailout`
     drip (`-netGold + 15g`/turn) that prevents negative-treasury unit
     disbanding.
2. **`SteadyGold` Same-Turn Double/Triple-Spending & Levy Ratchet** (`core/Strategies/m01/m03/m77/RH_m087.lua`, `RH_m088.lua`, `core/Ops/RH_SteadyGold.sql`, Steps 3–5):
   - After Lua scripts spend or vault start-of-turn gold on
     `PlayerTurnActivated`, `RH_m088.lua` (`PlayerTurnStartComplete`) mints
     **100% of the start-of-turn balance `+ 1g`** back into visible Treasury so
     the C++ AI can spend the *same* gold a second time that turn (`RH_S14.Top`
     mints it back a *third* time after mid-turn diplomacy deals), tracking
     the duplicate as 0%-interest `RH_SG_DEBT`.
   - **City-State Levy Ratchet** (`RH_m087.lua:79-89`): When an AI levies a
     City-State, `last` is deliberately preserved at `seen` (the full pre-spend
     re-minted balance), causing `RH_m088.lua` to mint the entire borrowed sum
     *again* on the following turn atop unpaid debt.
3. **Gold-Buying Districts Without Reyna + 90% Forgivable Credit** (`core/Strategies/m01/m03/m04/RH_m019.lua:190-516`, `core/Strategies/m01/m03/m47/RH_m105.lua:34-257`, Steps 3–5):
   - `RH_m019.lua` completes Encampments at unescalated base `54 * 4 = 216g`
     (ignoring up-to-10x district progression scaling) plus Barracks and Armory
     via `WorldBuilder` with **only `25g + 10%` down** (`90%` financed at 0%
     interest, repayments paused while threatened, **100% forgiven if the city
     or district is lost**, and placed even while pillaged/besieged).
   - `RH_m105.lua` completes a stalled Government Plaza after 15 turns for flat
     `120g` from `RH_VAULT_OD` without Reyna/Moksha, and redirects city
     projects (`PROJECT_ENHANCE_DISTRICT_*`) into hidden hammers that
     materialize stalled districts via `WorldBuilder.CityManager():CreateDistrict`
     at locked-in survey cost even while an enemy unit occupies the plot.
4. **Free Policy Clear Before Civic Completion** (`core/Strategies/m01/m03/m32/RH_m092.lua:41-70`, Steps 3–5):
   - Whenever `TurnsLeftOnCurrentCivic == 1`, calls `ClearPolicySlot` across
     all slots for `0` Gold (granting a free mid-civic policy reset even if the
     civic slips).

---

## 1.3 `WorldBuilder` District/Wonder Edits, Free Improvements, Teleports, and Spite-Deletion

1. **Destroying & Relocating Placed Districts and Started Wonders** (`core/Strategies/m01/m03/m20/RH_m028.lua`, Steps 4–5):
   - Calls `WorldBuilder.CityManager():DestroyDistrict` (`L4918-5382`) to erase
     already-placed districts and re-stamp them elsewhere — including deleting
     a placed specialty district outright (`FreeRecv`) to free a population
     district-cap slot — and calls `BuildQueue:RemoveBuilding` (`L6986-7272`)
     to delete/relocate placed or partially built Wonders. (In Civilization VI,
     placed districts and wonders are permanent.)
   - **Ludwig II Zero-Hammer Wonder Stamps** (`Placeholders`, `L6992-7168`):
     Stamps up to **4 zero-hammer Wonder foundations per turn** without
     switching active city production, harvesting Ludwig's unfinished-wonder
     Culture adjacency for `0` Production while filtering via omniscient
     `RivalWonders`.
   - **Unrevealed Strategic Resource Peeking** (`L2039, 2141-2188`): Reads raw
     `plot:GetResourceType()` without `IsResourceVisible`, blocking Wonders/Dams
     on unrevealed strategics and awarding **`+3.0` placement bonus to stamp
     districts directly onto unrevealed Niter/Coal/Oil/Aluminum/Uranium** for
     automatic extraction upon future tech unlock.
   - **Custom-Formula Tile Buying & Contested Human Border Sniping** (`L4648-4684,
     5099-5116, 7314-7378`): Buys plots via `WorldBuilder.CityManager():SetPlotOwner`
     at `50 * (1 + 0.5*(ring-1)) * (1 + 0.25*era)` (ignoring tech/civic plot
     inflation, enemy units, and `WC_RES_BORDER_CONTROL` bans), swaps sister-city
     plots that have districts under construction, and runs a **human-only
     contested border tile snipe (`CONTEST_AI = false`)** within 6 tiles of
     human cities (checked through fog of war).
2. **`WorldBuilder` Building Purchases Bypassing Occupation, Pillaging, Anarchy & Congress** (`RH_m023.lua:6384-7023`, Steps 3–5):
   - Uses `WorldBuilder.CityManager():CreateBuilding` without checking enemy
     unit occupation on the district, pillaged prerequisite Tier-1/2 buildings,
     Anarchy, or World Congress building bans.
3. **Free Missile Silos, Remote Builder-Less Improvements & Zero-Move Routes**:
   - **Free Instant Missile Silos** (`RH_m021.lua:491-536` -> `RH_GPMS` in
     `RH_AT_Utilities.lua:275-292`): Stamps `IMPROVEMENT_MISSILE_SILO` for `0`
     Gold, `0` Military Engineers, and `0` charges.
   - **Remote Builder-Less Tile Improvements** (`RH_m023.lua:5775-5978,
     7626-7773`, Steps 3–5): Remotely stamps strategic improvements for `67g`
     (`1/3` of a base Builder) and Eureka improvements (Pastures, Quarries,
     Farms, Mines, Fishing Boats, Ironclad Coal Mine) for `134g` with **no
     Builder on the map**, even while enemies are nearby or features aren't
     cleared.
   - **Zero-Charge, Zero-Move Roman Forts / Maori Pa** (`RH_m051.lua:173-224`)
     and **Remote Capital Railroad + Zero-Move District Railroads**
     (`RH_m046.lua:265-324`).
4. **Unit Teleports, Post-Nuke Move Refunds, and Human-Only Settler Spite-Deletion**:
   - **2x-Range WMD Aircraft Teleport into Pillaged Aerodromes**
     (`RH_m041.lua:128-245`, Step 2+): Teleports Bombers/Jet Bombers up to
     **20 / 30 tiles** (2x vanilla rebase range) via `UnitManager.PlaceUnit`,
     never checking `IsPillaged()` on target Aerodromes, plus `ChangeMovesRemaining`
     move restoration after WMD strikes (`RH_m085.lua:115-233`) and forced
     `ABILITY_WMD_STRIKE` injection (`RH_m022.lua:9-73`).
   - **Map-Wide Great Person Teleport + Move Restore** (`RH_B083.lua:183-262`),
     **Zero-Move Escort Snap Ignoring ZOC/Rivers/Cliffs**
     (`RH_m036.lua:3598-3672`), **Hungary River-Bend Settler Teleport &
     Zero-Move `Cities:Create` Founding** (`RH_m028.lua:2654-2765`,
     `RH_m036.lua:3389-3431`, `RH_m049.lua:860-885`).
   - **100% Human-Only Fog-of-War Settler Spite-Deletion**
     (`core/Strategies/m01/m03/m30/RH_m049.lua:23-43, 222-331, 1229-1514`):
     Scans `Players[humanId]:GetUnits()` **through fog of war and peacetime**
     and calls `Players[ai]:GetUnits():Destroy(settler)` whenever a human
     2-move unit is within 2 tiles or a human 3+-move unit is within 4 tiles,
     solely to deny the human a capture. Never deletes Settlers threatened by
     Barbarians or other AIs.

---

## 1.4 Multi-AI Collusion, Fake Puppet Wars, Anti-Human Targeting, and UI Spoofing

1. **AI Australia Permanent `+100%` Production Fake "Pocket-War" Feeder** (`core/Strategies/m01/m03/m62/RH_m045.lua:11-458`):
   - Every 10 turns when an AI plays John Curtin (`LEADER_JOHN_CURTIN`) and has
     no active Citadel of Civilization trigger, selects a distant, land-separated
     AI "lamb" (`>= 13` tiles away, not fighting a human), forces the lamb to
     execute `DeclareWarOn(eAustralia, WarTypes.SURPRISE_WAR)` so AI Australia
     receives **+100% Production across all cities**, tags the war fake in
     `ExposedMembers.RH_ACC_PocketWars` so tactical scripts ignore it, forces
     `MakePeaceWith` after 12 turns, and rotates to the next AI lamb.
2. **Human-Only Multi-AI War Coalitions & Asymmetric Targeting**:
   - **Pre-`DIPLOMATIC_SERVICE` Multi-AI Coalitions Against Humans Only**
     (`RH_m030.lua:302-1243`, `RH_m061.lua:75-150`): From Turn 15, coordinates
     1 Anchor + up to 4 Primary + 3 Helper AIs into simultaneous war-prep and
     surprise/formal war declarations exclusively against **human** targets,
     using higher betrayal probabilities when Friendly/Allied for 15 leaders
     (e.g., Gandhi `1.5x + 10%`, Robert the Bruce `1.3x + 5%`).
   - **Human-Only FoW Settler-Snipe Wars** (`RH_m048.lua:758-895`) and
     **Human-Only Canada Denouncement Wars** (`RH_m026.lua:22-137`).
   - **Declared Friends Act as Defensive Pacts (`1.0x` vs. Human, `0.55x` vs.
     AI)** (`RH_m018.lua:14, 300-418`): Friends of an attacked AI roll
     `20%–85%` to immediately declare retaliation war on a human attacker,
     reduced by `45%` when the attacker is another AI.
   - **Explicit Anti-Human Multipliers**: **`1.5x`** nuke target score on human
     players (`RH_NuclearStarts.sql:18`, `RH_m042.lua:513-517`); **`1.15x`**
     naval target score on human players (`RH_m039.lua:34, 686`); victory wars
     against runaway leaders bypass the 4th-war brake (`RH_m055.lua:2059-2120,
     2597-2660`).
3. **Pre-Contact AI Peace Sanctuaries, Neighbor Rings, Forced AI-AI Peace & Global Cartels**:
   - **Turn-5 Far-Side "Development Zone" Sanctuary** (`RH_m027.lua:120-253`):
     Grants 2–4 AIs farthest from humans (`>= 26` tiles, pre-contact) `+20`
     mutual opinion and a hard inter-member war ban so they boom unmolested.
   - **Turn-30 Human-Neighbor Ring** (`RH_m040.lua:183-342`): Grants the 5 AIs
     nearest the human `+6..+12` pre-contact mutual opinion.
   - **Forced AI-vs-AI White Peace (`+40%/turn` When Fighting a Human)**
     (`RH_m037.lua:501-540`, `RH_m060.lua:772-922`): Calls `MakePeaceWith` on
     stale AI-AI wars after 30 turns (humans exempted) and adds **`+40%` per
     turn** white-peace probability between two warring AIs whenever either AI
     is at war with a human.
   - **Global Pre-Contact Victory/Wonder/GP Cartels**: Pre-contact victory-lane
     quotas (`RH_m011.lua`), Great Scientist/Engineer pass-versus-buy cartel
     (`RH_m032.lua`), Mahabodhi/Colosseum/Monumentality claim locks, and global
     telepathic settle-plot reservations (`RH_m028.lua`, `RH_m049.lua`).
4. **C++ Peace-Deal Refusal Override & Human UI Dialogue Spoofing** (`RH_m119.lua:148-232`, `core/UI/RH_PeaceTalks_UI.lua:34-77`):
   - Intercepts `AI_REFUSE_DEAL`, forces peace via
     `DealManager.EnactWorkingDeal`, and rewrites `LeaderResponseText` in the
     human's diplomacy UI to fake acceptance dialogue.

---

## 1.5 Omniscient Map-Hacks, UI-to-Gameplay Bridge, and Multiplayer Client Exfiltration

1. **Full Map-Hack Across Units, Cities, Stealth, Spies & Unmet Civs**:
   - Reads exact coordinates of all **submerged Submarines / stealthed units**
     (`RH_m039.lua:346-378`, `RH_m005.lua:224-258`) and **invisible enemy
     `UNIT_SPY` units** (`RH_m055.lua:807-856`).
   - Reads rival cities' **active `CurrentlyBuilding()` and remaining hammers**
     without Spies or visibility (`RH_m042.lua:454-470`, `RH_InGameExp.lua:498-561`,
     used to nuke/snipe Spaceports and Wonders).
   - Reads Turn-1 unrevealed strategic plots, unsettled human Turn-1 Settler
     coordinates, every Barbarian camp globally, polar ice/ocean connectivity,
     and **unmet human proximity** (raising army/navy spending floors by
     **`1.5x`** whenever an unmet human city is within 12–18 tiles;
     `RH_m066.lua:126-145`, `RH_m023.lua:4500-4545`).
2. **UI-to-Gameplay Privileged Bridge (`core/UI/RH_InGameExp.lua`)**:
   - Exposes 49 UI-only getters/mutators on `ExposedMembers.RH_EXP`, feeding AI
     Gameplay scripts rival WMD counts, slotted policy cards, Golden Age
     dedications, exact Era Score, build queues, fractional tech progress,
     unmet staycationers, and `"fired_blind"` `AIR_ATTACK` dispatches bypassing
     `CanStartOperation`.
3. **Multiplayer Human Client Exfiltration (`core/UI/RH_SelfReport_UI.lua:41-116`)**:
   - Runs inside **every human client's local UI context** in 2+ human online
     games, reading that human's private Culture Victory %, Exoplanet
     light-years/turn, Space Race stage, and Diplomatic VP and transmitting
     them over the network via `UI.RequestPlayerOperation(localId,
     PlayerOperations.EXECUTE_SCRIPT, { OnStart = "RH_SelfReportRecv", ... })`
     to AI Gameplay scripts.

---

## 1.6 SQLite Database AI-Only Bonuses, Hidden WMD Units, and Shared Rules

Applying all 199 active `UpdateDatabase` files in exact `RHAI_V5_Beta.modinfo`
`LoadOrder` to a clean Gathering Storm gameplay database (excluding impossible
pre-Medieval + Future-civic AI valuation dummies and stripped blocks such as
`RH_FreeAntiAir_Strip.sql`) yields **3 custom AI-only units** and **141+
active AI-only modifier attachments** (including 5 rows in `BeliefModifiers`
and `ImprovementModifiers`, whose uppercase `ModifierID` column
`tools/rival_mod_audit.py` previously skipped):

### A. Three Hidden AI-Only WMD Units (`Units`, `RH_HideAIUnits.sql`, `TechAndCivicUnlockables_RH_Units.lua`)
Disabled for humans (`PLAYER_IS_HUMAN` -> `MODIFIER_PLAYER_UNIT_BUILD_DISABLED`)
and hidden from Civilopedia and Tech Tree icons:
1. `UNIT_RH_NUCLEAR_BOMBER` (`Cost = 560`, `Bombard = 0`, `Range = 12`, WMD-only
   bomber unlocked at `TECH_ADVANCED_FLIGHT`).
2. `UNIT_RH_NUCLEAR_JET_BOMBER` (`Cost = 700`, `Bombard = 0`, `Range = 17`,
   unlocked at `TECH_STEALTH_TECHNOLOGY`).
3. `UNIT_RH_AI_NUCLEAR_SUB` (`Cost = 680`, unlocked **one full era early** at
   `TECH_ADVANCED_FLIGHT` instead of `TECH_TELECOMMUNICATIONS`).

### B. Always-On AI-Only Database Modifiers (Lv 4 Prince and Up)
- **Unit Maintenance, Cost & Upgrade Discounts**: `-1` Gold/turn per unit
  always, stacking with `-1` at `TECH_GUNPOWDER` (`-2` total) and `-2` at
  `TECH_REPLACEABLE_PARTS` (`-4` total); `-20%` production cost on strategic
  units; **45% Gold / 35% Strategic Resource permanent upgrade discount** plus
  **`+50%` Gold / `+50%` Resource upgrade discount** attached to 13 military
  production policy cards (stacking to **95% Gold / 85% Resource off**).
- **Extra Strategic Resources & Free Uranium**:
  - `+1/turn` extra Horses, Iron, Coal, Oil, Aluminum, Uranium and `+2/turn`
    Niter per improved source from Turn 1, stacking again at Military
    Engineering, Industrialization, Chemistry, Combined Arms, and Nuclear
    Fusion (`core/Main/RH_LAI_Main2.sql`).
  - `+12/turn` free Aluminum and `+4/turn` free Uranium at `TECH_FUTURE_TECH`;
    `+3/turn` free Aluminum and `+3` free Power per Spaceport at
    `CIVIC_EXODUS_IMPERATIVE`.
  - **Added in v5.227 (`core/Other/Scale/RH_AI_Free_Uranium_Option.sql`,
    `RH_AI_CONFIG_FREE_URANIUM = 1`)**: **`+2/turn` free Uranium** unconditionally
    upon researching `TECH_NUCLEAR_FISSION` (`TechnologyModifiers`), plus
    **`+1/turn` free Uranium from every `IMPROVEMENT_OIL_WELL` and
    `IMPROVEMENT_OFFSHORE_OIL_RIG`** (`ImprovementModifiers`).
- **District, WMD & Corps/Army Production Multipliers**: `+100%` Manhattan
  Project & Operation Ivy; `+75%` Nuclear & Thermonuclear Device; `+40%` Canal;
  `+30%` Aqueduct & Spaceport; ~`25%–45%` Corps/Army/Fleet/Armada training
  discounts.
- **Combat, Movement, Spies, Loyalty, Amenities & Culture**:
  - **Siege Move-and-Shoot** (`MODIFIER_PLAYER_UNIT_ADJUST_MOVE_AND_ATTACK` on
    all AI siege units after moving).
  - **`+1` Builder movement**; **`+10` Loyalty/turn** on captured cities;
    **each Luxury serves `+1` extra city** (`+2` extra cities at Immortal+
    with `TECH_ECONOMICS`).
  - **Spies**: `+2` escape boost, `+1` to `+3` offensive operation levels, and
    **`+1` Diplomatic Visibility (`+3` Combat Strength)** over any civ where
    the AI has a Spy with *Linguist* or *Disguise*.
  - **Permanent Free `+100%` Rationalism** at `CIVIC_IDEOLOGY` without slotting
    the card; **auto-themed 3-slot Museums/Wonders** at `CIVIC_NATURAL_HISTORY`;
    **1 free Settler** upon picking Monumentality.
  - **Hidden Policy, Belief, Building & Leader Boosts** (masked from Extended
    Policy Cards / Better Report Screen and Civics Tree by
    `core/UI/RH_BRS_PolicyFilter.lua` and `CivicsTreeIconLoader_Favor.lua`):
    `+2` Gold/city on *Colonization*/*Veterancy*; pre-Medieval `+1/+4` Science
    on *Natural Philosophy* and `+8` Production on *Craftsmen*; `+2` Science on
    *Counter-Culture*; `+3` Gold/city on Tier-3 Governments; duplicate 2-for-1
    first Envoy on *Oligarchy*/*Fascism*; `+1` Envoy on Tier-1/2/3 Gov Plaza
    buildings & `+4` Envoys on Colosseum / National History Museum;
    `BeliefModifiers` **`+6` Faith/city** (`AI_BEL_BOOST_2`) and pre-Medieval
    **`+10` Gold/city** (`AI_BEL_BOOST_3`) on *Just War* plus pre-Medieval
    **`+6` Faith/city** (`AI_WORK_ETHIC_FAITH_MODIFIER`) on *Work Ethic*; AI
    Gandhi `+15` Production/city per handicap step at `TECH_SCIENTIFIC_THEORY`
    + extra Faith/Combat buffs.

### C. Difficulty-Scaled Database Extras (Lv 5 King to Lv 8 Deity)
- **Tourism**: `+8%` per step above Prince (`+8%` King, `+16%` Emperor, `+24%`
  Immortal + `+10%` at *Cultural Hegemony* = **`+34%`**, `+32%` Deity + `+10%`
  = **`+42%`**).
- **Classical Strategic Flood & Stockpile Caps**: King `+2/t` Oil (`+10` cap);
  Emperor `+1–2/t` all strategics (`+20` cap); Immortal/Deity `+2–6/t` per
  source (`+70` cap).
- **Free Units**: Emperor+ `+2` Military Engineer charges, free Aircraft
  Carrier on Seaport, 2 free tech Builders (3 on Deity), and pre-Construction
  building-triggered Builders; Immortal/Deity **free Settlers** on Gov Plaza /
  Gov Plaza buildings / Diplo Quarter / Consulate / Chancery and **free
  Builders** on IZ / CH / Harbor buildings (draining `-40%/-80%/-95%` of
  *unvaulted* visible gold while `RH_VAULT_G` shields savings), plus `1`
  (Immortal) / `2` (Deity) free Supply Convoys per Spaceport (`MajorStartingUnits`,
  `AiOnly = 1`).

### D. Shared Rule Edits and Asymmetric Locks
- **All-seat rule changes** (already tabulated in [CHEAT_SCALE.md](CHEAT_SCALE.md)):
  `DIPLOMACY_WAR_MIN_TURNS = 15`, `DIPLOMACY_PEACE_MIN_TURNS = 15`,
  `COMBAT_STRENGTH_REDUCTION_INSUFFICIENT_FUEL = 15` (was `20`), Trade Policy
  `+4g` paid to sender instead of receiver, Ibn Khaldun doubled (`4%/8%`),
  City-States `+350%` military / `+500%` wall production + free Classical
  Ancient Walls, harsher warmonger/agenda penalties, and *Alpine Training*
  extended to Heavy Chariots & Warrior Monks.
- **Asymmetric table locks**: 20 terrain-feature improvement rows (e.g.
  hillside Farms) replaced by `PLAYER_IS_HUMAN` modifiers so AI Builders follow
  scripted layouts; 7 ordinary units (Scout, Ranger, Spec Ops, Fighter, Jet
  Fighter, Quadrireme, Privateer) disabled from AI city queues via
  `MODIFIER_PLAYER_UNIT_BUILD_DISABLED` while `RH_m023.lua` spawns them via
  Lua.
- **Default-OFF options & unloaded `<Files>`**: `RH_AI_CONFIG_CITY_ASSAULT = 1`
  (`1.4x` assault force vs. human cities), `STARTING_UNITS` /
  `STARTING_SETTLERS` (4–16 free compensation Builders/Warriors); 8 dead files
  listed in `<Files>` (`RH_m056..058`, `RH_m001..004`, `RH_m024`) are never
  loaded by `<InGameActions>`.

---

# Part 2: CIVVIS Human-Rules and Fair-Play Audit

CIVVIS interacts with Civilization VI through three distinct surfaces:
1. **`CivvisControl`** (`tools/civ6_control/mod/` + `src/bin/civvis_orders.rs`
   + `src/mirror/` + `src/ai/`): drives a human-slot CIVVIS seat in Single
   Player (`tools/civ6_play.py`), Hot Seat (`tools/civ6_hotseat.py`), and CPL
   matches.
2. **`CIVVIS AI fix`** (`tools/civ6_control/rivals/` + embedded `solo.payload`):
   the standalone Steam Workshop mod (`3859997201`) that drives Computer (`AI`)
   opponent slots inside Single Player, Hot Seat, and opt-in multiplayer.
3. **Optional Diagnostic Handicap Modes & Native Simulator**
   (`CivvisHotseatHandicap.{sql,lua}`, `tools/ai_bonuses.py`, `src/strategies.rs`,
   `src/bin/gene_screen.rs`).

Each surface was audited against the same four human-rules criteria applied to
RHAI v5.227 above, cross-checked directly against Firaxis's shipped UI scripts.

---

## 2.1 Live Seat Controller (`CivvisControl` + `civvis_orders`)

### A. Verified Zero-Bonus / Zero-Mutation Baseline
- **Zero Database or Gameplay Modifications**: In unhandicapped Single Player
  and Hot Seat runs, `CivvisControl.modinfo` (`tools/civ6_control/install.py:216-332`)
  contains **no `<UpdateDatabase>`** and **no `<AddGameplayScripts>`** in
  `<InGameActions>` — only UI contexts (`CivvisControlAgent.xml`, `TopPanel`
  wrapper `CivvisControlHeartbeat.lua`, popup closer `CivvisControlAutoClose.lua`).
  In `--quick-game` Hot Seat, `tools/civ6_hotseat.py:4843-4859` clamps any
  Settler–Warlord CIVVIS row to `DIFFICULTY_PRINCE` so Civ VI's
  `PLAYER_IS_LOW_DIFFICULTY_HUMAN` modifiers never grant CIVVIS low-difficulty
  human combat/XP bonuses.
- **100% Legal UI Command Dispatch**: Every action in
  `tools/civ6_control/mod/CivvisControlAgent.lua` (`lines 23900-29500`)
  executes through stock Civ VI UI requests (`UnitManager.RequestOperation`,
  `UnitManager.RequestCommand`, `CityManager.RequestOperation`,
  `CityManager.RequestCommand`, `UI.RequestPlayerOperation`,
  `culture:RequestPolicyChanges`, `culture:RequestChangeGovernment`,
  `DiplomacyManager.RequestSession`, `DealManager.SendWorkingDeal`). There are
  **zero** `WorldBuilder` calls, **zero** `Units:Create` / `CreateBuilding` /
  `SetPlotOwner` / `ChangeGoldBalance` calls, and **zero** cost, resource,
  1UPT, or movement overrides.
- **Active UI-Only Rule Guards Enforced Beyond C++**:
  1. **Blocks C++ Free Mid-Turn Policy Swaps**: Civ VI's C++
     `culture:RequestPolicyChanges` does not enforce the UI's Gold unlock gate.
     `CivvisPolicy.changeWindow(culture)` (`CivvisControlAgent.lua:880-893`,
     enforced at `lines 8228, 26299, 26425`) requires
     `GetCostToUnlockPolicies() == 0` and `PolicyChangeMade() == false`,
     refusing out-of-window policy edits.
  2. **Enforces 10-Turn Great Work Art Lock**: `CivvisPalaceRehang`
     (`line 9736`) and `CivvisMuseumSwaps` (`line 9788`) enforce
     `GlobalParameters.GREATWORK_ART_LOCK_TIME` (10 turns) before
     `MOVE_GREAT_WORK`.
  3. **Blocks Unintended Surprise-War Unit Operations**:
     `CivvisLedger.refuseWarStarter` (`lines 22680-22820`) refuses movement and
     strike orders that would bypass the human UI war-confirmation prompt.
- **Verified Fog-of-War, Stealth, Resource & Rival-Secret Redactions**
  (enforced in CI by `tools/test_civ6_fair_play.py`):
  - Unrevealed map plots are exported as holes (`plotRevealed(pid, x, y)` at
    `lines 4684-4727, 16896`).
  - `visibleResourceName` (`lines 16196-16219`) requires **both**
    `IsResourceVisible(row.Hash)` and `HasTech(PrereqTech)` /
    `HasCivic(PrereqCivic)` (permitting `IsResourceVisible` alone only for
    `RESOURCE_OIL` when legally revealed early by Great Scientist James Young).
  - Tech & Civic Shuffle (`CivvisMenus.treeShuffled`, `lines 10132-10248,
    14685-14740`) hides unrevealed nodes, costs, boosts, and prerequisites.
  - All foreign units (majors `line 13967`, city-states `line 14521`,
    Barbarians/Free Cities `line 14858`) require `CivvisUnitVisible(pid, unit)`
    (`IsVisible(x, y) == true` **and** `IsUnitVisible(unit) == true`), hiding
    submerged Submarines/stealth units, and `line 13976` unconditionally drops
    foreign `UNIT_SPY` units.
  - `rivals` (`line 13878`), `minors` (`line 14485`), `city_states_gone`
    (`lines 12445-12500`), and third-party `at_war_with` (`lines 19043-19057`)
    are gated on `HasMet`. Met rivals export only tech/civic *counts* (never
    identities), never export Food/Production/unit counts/WMD stockpiles
    (`isOwn`-only at `lines 12575-12638`), and never export rival build queues,
    slotted policies, dedications, or governor rosters.
  - CPL lab observer scripts (`tools/civ6_control/cpl_*.lua`) run only in
    offline verification harnesses, never in `CivvisControl.modinfo`.

### B. Audited Departures from Strict Human-UI Parity in `CivvisControl`

1. **[Critical When Armed in `deploy/live-policy.txt`] World Congress Pre-Ballot Peeking of Rivals' Secret Cast Votes and Session Favor Spend**:
   - **Files & Lines**: `CivvisControlAgent.lua:30535-31521` (`CivvisDvCastSoFar`,
     `CivvisDvPredict`, `CivvisDvJoinWinner`, `CivvisWcJoinPlurality`,
     `CivvisWcJoinCast`), invoked during live ballot submission at
     `lines 43422-43427, 43718-43734, 43930-43985`; switch defaults in
     `tools/civ6_switches.py:72-158`; armed for Single Player ladder climbs in
     `deploy/live-policy.txt:49-56` (`CIVVIS_DV_JOIN_WINNER=1`,
     `CIVVIS_DV_JOIN_CAST=1`, `CIVVIS_DV_CLAIM_CAST=1`, `CIVVIS_WC_JOIN_CAST=1`,
     `CIVVIS_WC_CARRY_TIE=1`, `CIVVIS_WC_CARRY_OFFERED=1`,
     `CIVVIS_WC_MILITARY_EDGE=1`). Off (`False`) by default in bare
     `civ6_play.py` and `civ6_hotseat.py` unless explicitly passed.
   - **Why it violates human rules**: Civ VI processes AI Congress votes inside
     C++ right before opening the human player's Stage 1/2 ballot, and shipped
     `DLC/Expansion2/UI/Additions/WorldCongressPopup.lua` deliberately hides
     both `GetReview()` (`lines 191-192`, hidden until `stageNum == 4`) and
     mid-session Favor deductions (`line 466`, displaying
     `GetFavorEnteringCongress()` instead of `GetFavor()`). Before casting
     CIVVIS's vote, `voteWorldCongress` calls `wc:GetReview(pid)` and
     `GetFavorEnteringCongress() - GetFavor()`, revealing every AI rival's
     exact cast `(OptionChosen, ResolutionTarget, Votes)` — including unmet
     AIs. When those policy switches are armed, CIVVIS moves its ballot onto
     the winning `(option, target)` for 1 free vote (or minimum Favor) to
     collect `+1` Diplomatic VP per resolution, or computes exact minimum votes
     to win `+2` DVP / inflict `-2` DVP / break ties / debuff a duel rival's
     chosen unit class.

2. **[High — Enabled by Default] World Congress Reads of Rivals' Private Great Work Slots and Global Per-City Religions**:
   - **Files & Lines**: `CivvisControlAgent.lua:43412-43429` (`candidates` from
     `PlayerManager.GetAliveMajorIDs()` without `HasMet`),
     `30019-30050, 30243-30325` (`CivvisHeritageTourismByType`,
     `CivvisHeritageDenial`, `CivvisHeritageCultureSeat`, called at
     `lines 43817-43829`), and `30072-30165` (`CivvisReligionMajorityCounts`,
     `CivvisWorldReligionCondemn`, `CivvisWorldReligionTarget`, called at
     `lines 43805-43814`).
   - **Why it violates human rules**:
     - On `WC_RES_HERITAGE_ORG`, `CivvisHeritageTourismByType(leader)`
       (`HeritageDenial ~= false`) iterates every city and Great Work slot of
       the leading culture rival — including **unmet** rivals, **unrevealed**
       cities, works inside the 10-turn art lock, and rivals **at war** whose
       Deal screen cannot be opened — to sum exact Tourism by
       `GreatWorkObjectType`.
     - On `WC_RES_WORLD_RELIGION`, `CivvisReligionMajorityCounts()`
       (`WorldReligionGuard ~= false`) iterates every city of every alive major
       (including **unmet** majors and **unrevealed** cities) calling
       `city:GetReligion():GetMajorityReligion()`. Stock
       `Base/Assets/UI/PartialScreens/WorldRankings.lua:1990-2065` exposes how
       many *civilizations* each religion has converted, not exact per-city
       majorities across unrevealed empires.
     - *(Note: Scalar DVP, domestic/visiting tourists, and completed space-project
       counts across `candidates` DO appear in stock `WorldRankings.lua` /
       `WorldRankings_Expansion2.lua` even for `"Unmet Player"` entries, so
       those scalar victory-progress reads match stock UI.)*

3. **[Medium-High — Enabled by Default] Met Rivals' Exact Total `population` and `city_count` Across Unrevealed Fog Cities**:
   - **Files & Lines**: `CivvisControlAgent.lua:12561-12639, 13885-13887`
     (`publicEmpireStats` -> `rivals[].public_stats`), imported by
     `src/mirror/rivals.rs:297-327` into `game.observed_public_empire_stats`.
   - **Planner consumers**:
     - `population`: read by `src/ai/advanced/one_war.rs:1191-1212`
       (`front_production` under `parity-reads-the-front`) to compute
       `front_pop / rival_total_population`. Stock Civ VI UI never displays a
       rival's exact total population across unrevealed cities (Score Details
       in `WorldRankings.lua:1066-1071` reports only composite `CATEGORY_EMPIRE`
       score).
     - `city_count`: read by `src/belief.rs:271-276, 307-309`
       (`RivalBelief::unseen_cities_of`),
       `src/ai/advanced/duel_scout_charts_the_rival.rs:190-195`,
       `src/ai/advanced/religion_seat_charts_the_rivals.rs:196-204`,
       `src/ai/advanced/spare_charges_hold_the_majority.rs:241-247`, and
       `src/ai/advanced/victory_portfolio/learned_clock.rs:1332-1337`. While a
       human at peace can count a met rival's non-capital cities on the Deal
       screen (`+1` capital), stock UI hides the Deal screen during the 10-turn
       mandatory war cooldown.
     - *(By contrast, `wonder_count`, `suzerain_count`, and `mirror_standings`
       at `lines 3495-3558, 12549-12559` are consumed only by spectator overlays
       and never read by `src/ai/`.)*

4. **[Conditional — Multi-Seat Hot Seat When `--free-for-all` Is Omitted] Cross-Seat Cooperative Defaults**:
   - **Files & Lines**: `tools/civ6_hotseat.py:918-928`,
     `CivvisControlAgent.lua:437-447, 10885-11002, 14078, 20935-20944, 21042-21049,
     24806, 26780-26790, 28695-28710, 28751`, `src/mirror/rivals.rs:274-288`,
     `src/game.rs:14296-14302` (`shares_the_win`).
   - **Behavior**: Each Hot Seat CIVVIS seat runs an isolated UI context and
     planner process seeing only its own `PlayersVisibility[pid]`. However,
     unless `--free-for-all` is passed (CPL FFA and `SOLO_SETTINGS` in
     `install.py:1311-1315` **do** set `HotseatFreeForAll = True`), multi-seat
     `civ6_hotseat.py` defaults five teammate switches to `true`: refusing
     inter-CIVVIS war orders (`CivvisHotseatTeammate`), marking fellow CIVVIS
     seats as shared-win allies (`shares_the_win`), refusing offensive Spy
     missions against fellow seats (`CivvisHotseatSpyRefused`), and reading
     `Players[seat]:GetReligion():GetReligionTypeCreated()` across
     `cfg.HotseatSeats` (even pre-contact) so CIVVIS seats spare and propagate
     each other's religions.

5. **[Low-Medium — Stock Civ VI UI Quirk Read Automatically] Live Stale-Fog Tile and City-Banner Reads (`IsRevealed == true`, `IsVisible == false`)**:
   - **Files & Lines**: `CivvisControlAgent.lua:13903-13944, 14491-14518,
     16328-16576, 16896-17135`.
   - **Stock-UI comparison**: Direct verification against Firaxis's shipped
     `Base/Assets/UI/ToolTips/PlotToolTip.lua:633-825` and
     `DLC/Expansion2/UI/CityBanners/CityBannerManager.lua:757-769, 1255-1330,
     1903-2095, 3425-3455` confirms that **unmodded Civilization VI's own UI**
     updates plot ownership, features, improvements, pillage flags, districts,
     wonders, yields, and revealed foreign city banners (population, capital,
     wall/garrison HP, defense strength, majority religion) live in stale fog!
     `CivvisControlAgent.lua` is actually *stricter* than stock `PlotToolTip.lua`
     (which leaks `GetBuildingsAtLocation` and `GetConstructionsAtLocation` on
     stale-fog tiles, whereas `CivvisControlAgent.lua` never reads foreign city
     buildings/queues and gates `cityRangedStrength`, non-center district
     health/pillage, and fallout on `IsVisible == true`), though `exportTiles`
     sweeps all revealed plots automatically every turn without mouseover
     effort (unless frozen via `CIVVIS_LAST_SEEN = 1`).

6. **[Low] Met City-State `enforces_borders` Civic Bit & Defense-in-Depth Log Drops**:
   - `CivvisControlAgent.lua:14649-14653` (`src/mirror.rs:9828`) reads
     `minor:GetCulture():HasCivic(EarlyEmpire)` on met city-states (which stock
     UI does not directly display from afar without testing border entry).
   - Two raw log fields in `events.jsonl` — unrevealed origin coordinates on
     incoming foreign trade routes (`line 12650`) and numeric player IDs on
     unmet city-state envoys/suzerains/religions (`lines 14612, 14642, 15167`)
     — are verified **discarded** by `src/mirror.rs:2540-2544` (`city_at(pos)`
     check) and `src/mirror/rivals.rs:884` (`seat_of_host` met-rival map) before
     reaching the planner.

---

## 2.2 Steam Workshop Mod (`CIVVIS AI fix`, `tools/civ6_control/rivals/`)

### A. Architecture and Turn Execution
`tools/civ6_control/rivals/__init__.py:151-199` packages two layers into
`CIVVIS AI fix` (Workshop item `3859997201`):
1. **Embedded Single Player Engine** (`solo.payload(embedded=True)` + compiled
   `CivvisPlanner.lua`): `CivvisSolo.lua` reserves each CIVVIS computer seat
   (`SS_TAKEN`) during its turn so Firaxis's C++ AI skips it, running the
   compiled planner through `CivvisControlAgent.lua` (`CivvisSoloBody.lua`).
   (`CivvisSolo.sql` suppresses C++ `AiOperationTypes` and
   `TRIGGER_AVAILABLE_SPY` on active seats to prevent dual-engine crashes, and
   `CivvisSolo.lua` executes AI-to-AI wars/friendships/alliances only when
   `CanDeclareWarOn` / `IsDiplomaticActionValid` and mutual `pact_welcome` pass.)
2. **Lightweight `rivals/*.lua` Scripts + `CivvisPriorities.sql`**: Drive
   `Deals.lua` / `QuickDeals.lua` / `Price.lua` / `Bonuses.lua` in all Single
   Player games, and drive full turn orders in **Hot Seat**, on Single Player
   fallback/rest turns (e.g., pending deals or seats >11), and in priority-only
   opt-in network multiplayer.
   - `CivvisPriorities.sql` (`priorities.py:1-425`), `CivvisVotes.sql`, and
     `CivvisVotesXP2.sql` contain **zero** yield, cost, maintenance, upgrade,
     resource, loyalty, or combat bonuses — only native `AiLists` /
     `AiFavoredItems` weights, 3 UI notifications, and internal runaway-leader
     opinion `CIVVIS_FEARS_<LeaderType>`.
   - `CivvisAdjacencies.sql` runs in every game and gives nobody anything: each
     player keeps exactly the district bonuses it had. It only writes the list
     of exceptions (`ExcludedAdjacencies`) in one row a bonus instead of up to
     152, because Civ VI's core searches the whole list after every order.
     `tools/test_civ6_adjacency_exceptions.py` compares every seat.

### B. Out-of-the-Box Bonus Default vs. Zero-Bonus Option (`CivvisBonusOptions.sql`)
- **Default (`CIVVIS_BONUSES = 'difficulty'`, `"Match game difficulty"`)**:
  Applies no SQL/Lua handicap override (`rivals/__init__.py:114-123`). If a
  human starts a **Prince** game without opening Advanced Setup, CIVVIS computer
  seats inherit Firaxis's stock Prince AI modifiers (`+8%` Science, Culture, and
  Faith; `+20%` Production and Gold; `+10%` unit XP; `+1` tech/civic boost in
  Base Game `RULESET_STANDARD`).
- **Strict Zero-Cheat Parity (`CIVVIS_BONUSES = 'fair4'`, `"Lv 4 (Prince) - No
  bonuses"`)**: `CivvisOpening.sql:1-62` and `Bonuses.lua:1-38` detach all 7
  `HIGH_DIFFICULTY_*` `TraitModifiers` and delete the `AiOnly = 1`
  `DISTRICT_CITY_CENTER` `MajorStartingUnits` rows for CIVVIS seats (while
  re-attaching `"stock"` bonuses to any Firaxis AI seats in `CIVVIS + Firaxis`
  split games and leaving human players and city-states untouched), resulting
  in **0 yield, XP, combat, boost, or starting-unit bonuses** even when the
  human's own difficulty is Deity.

### C. Fog-of-War, Black-Shroud, and Unrevealed Resource Gaps in `rivals/*.lua`
1. **Unrevealed Black-Shroud Terrain/Feature Read in `foundPantheon`**
   (`rivals/Work.lua:126-146`):
   - Scans every plot within `range = 3` of owned cities where
     `plot:GetOwner() == id or plot:GetOwner() == -1` **without checking
     `PlayersVisibility[id]:IsRevealed(plot:GetIndex())`**. Although line `143`
     checks `HasTech(reveal.Index)` on resources, unscouted black-shroud
     terrain, features, and tech-unlocked resources in rings 2–3 around early
     cities are counted when scoring Pantheons.
2. **Unrevealed Strategic Resource Checks**:
   - `rivals/Cities.lua:1253` (`claimWonder`): Scores candidate plots for
     `BUILDING_GREAT_LIBRARY` and `BUILDING_OXFORD_UNIVERSITY` with
     `(plot:GetResourceType() >= 0 and 3 or 0)` — omitting `knownResource(plot,
     player)` (`Cities.lua:807-825`) and penalizing tiles that secretly hold
     unrevealed future Niter/Coal/Oil/Aluminum/Uranium by `+3` so wonders avoid
     crushing them.
   - `rivals/Research.lua:208, 232` (`survey` -> `timber`) and
     `rivals/Crew.lua:320` (`offered`): Check raw `plot:GetResourceType() < 0`
     without checking whether the resource is revealed to `player`.
   - `rivals/Settle.lua:83-89` (`landValue`) and `rivals/Crew.lua:41-42`
     (`resourceWorth`): Check `IsResourceVisible(kind.Hash)` without also
     checking `HasTech(PrereqTech)` / `HasCivic(PrereqCivic)`. Because Civ VI
     can return `IsResourceVisible == true` for `RESOURCE_OIL` before
     `TECH_REFINING` (documented in `Cities.lua:807-809`), unrevealed Oil can
     receive `+1.5` settlement value in `Settle.lua` and suppress Farm
     placement (`rare = 0`) in `Crew.lua`.
3. **Fogged / Stealthed Unit Occupancy Check in `occupied(id, plot)`**
   (`rivals/Crew.lua:107-113`):
   - While `enemyNear`, `look`, `dangerous`, and `company` strictly check both
     `sight:IsVisible(x, y)` and `sight:IsUnitVisible(unit)`, `occupied()` calls
     `Units.GetUnitsInPlotLayerID(x, y, MapLayers.ANY)` with neither check,
     letting Settlers and Builders see ahead of movement whether a reachable
     destination 2–4 tiles away in stale fog (or holding a stealthed unit / Spy)
     is occupied.
4. **Stale-Fog Live Plot/City Reads (`CIVVIS_LAST_SEEN = 0` Default &
   `Settle.lua:20-28`)**:
   - `CivvisSetup.sql:26-28` defaults `CIVVIS_LAST_SEEN` (`"CIVVIS last
     sightings"`) to `0` (OFF) in Single Player (so loading saves does not lose
     fog memory), leaving the Single Player engine with live stale-fog plot/city
     updates (and `publicEmpireStats` met-rival totals) unless toggled ON.
   - `rivals/Settle.lua:20-28` (`knownCities`) never checks `CIVVIS_LAST_SEEN`
     or `diplo:HasMet`: if an **unmet** major or city-state later founds a city
     on a previously scouted tile now in stale fog (`IsRevealed == true`),
     `knownCities` detects the city, `owner:IsMajor()`, and its live population
     for loyalty and 3-tile settle spacing.

### D. Turn-1 Pre-Contact Roster Coordination and `IsHuman()` Asymmetries
1. **Turn-1 Pre-Contact Strategy Assignment & Prophet Ceding**
   (`rivals/Site.lua:71-112`, `rivals/Plan.lua:34-61, 96-135`,
   `mod/CivvisSoloEmbedded.lua:1022-1049`):
   - Deals complementary, non-colliding victory playbooks across AI seats at
     Turn 1, swaps `holy` off non-founder leaders (e.g., Kongo) by checking
     `PlayerConfigurations` across unmet AI seats, and passes the table-wide
     AI strategy string (`workers[id].table`) so adaptive AI seats cede the
     Great Prophet race when an unmet CIVVIS rival drew `LeapOfFaith`. (After
     Turn 1, AIs fight and compete symmetrically with zero AI-AI peace bias.)
2. **Anti-Human Peacetime Settler Escort & Detour (`mayStrike`)**
   (`rivals/Crew.lua:148-154`, used by `Crew.lua:177, 200-225` and
   `rivals/Settle.lua:159-164, 370`):
   - `return other:IsMajor() and other:IsHuman() and not civvisSeat(owner) and
     diplo:CanDeclareWarOn(owner)`: when an AI rival is not behind in Science,
     its Settlers ignore peaceful AI military units, whereas a peaceful
     **human** military unit within 4 visible hexes (without Friendship,
     Alliance, or peace treaty) triggers an escort assignment and 2-hex
     capture-hazard avoidance.
3. **AI-Only Proactive Luxury Swaps & Bilateral Private-City Surplus Split**
   (`rivals/Swaps.lua:84-133`, `rivals/Deals.lua:51-127`):
   - `Swaps.lua:86` (`not partner:IsHuman()`) proactively sends 1-for-1 spare
     luxury swaps and GPT luxury bids only to AI majors, never to humans. When
     both partners are CIVVIS AIs (`kin`), `fairTerms` reads both seats' full
     private `positionOf` city tables (including unrevealed cities) to split
     trade value 50/50 before submitting via `DealManager.SendWorkingDeal`.
   - *(All war declarations in `Coalition.lua:30-35, 96-103` and
     `Plan.lua:366-402` have **zero** `IsHuman()` bias and strictly require
     `IsDiplomaticActionValid`.)*

### E. Gameplay Lua API Workarounds and Subtle Engine Side Effects (`rivals/Work.lua`, `Cards.lua`, `CivvisSolo.lua`)
Because Civ VI ignores UI `BUILD_IMPROVEMENT` and `FOUND_CITY` requests on
`SS_COMPUTER` slots, `rivals/Work.lua` emulates them in Gameplay context while
enforcing `> 0` remaining MP, `CanHaveImprovement`, `IsValidFoundLocation`, and
charge/unit consumption, leaving five minor mechanical discrepancies versus
human UI operations:
1. **Builder Charge Property (`Work.lua:63-102`)**: Places improvements via
   `ImprovementBuilder.SetImprovementType` and tracks spent charges in
   `CivvisRivalsWork1` rather than C++ `m_iBuildCharges`. Consequently: (a) an
   enemy capturing a partially used Builder receives its un-decremented C++
   charges; (b) if C++ spends the final remaining charge on an unscripted turn,
   the 0-real-charge Builder survives until `Work.lua:79` kills it at the start
   of the AI's next turn; and (c) unit-operation hooks on `BUILD_IMPROVEMENT`
   (such as Gaul's Mine Culture Bomb) do not fire.
2. **Settler Founding Under Dark Age `POLICY_ISOLATIONISM`
   (`Work.lua:195-204`)**: While `Observe.lua:214` blocks *training* Settlers
   under `POLICY_ISOLATIONISM`, `leadSettlers` checks
   `cities:IsValidFoundLocation` without checking whether
   `POLICY_ISOLATIONISM` (*"nor settle new cities"*) is currently slotted before
   calling `cities:Create(x, y)` + `UnitManager.Kill(unit)`.
3. **`PlaceUnit` Friendly-Unit Hop & City River-Crossing Cost
   (`Work.lua:3-57`)**: When `walk()` uses `PlaceUnit` to pass across
   contiguous friendly-occupied hexes onto a free tile, intermediate tiles skip
   mid-step sight/ZOC hooks; and `stepCost()` (`lines 6-10`) waives river
   movement cost into/out of city centers even before bridges unlock.
4. **Civic-Turn Policy Replacement (`Cards.lua:444-451`)**: Omits
   `PolicyChangeMade()` while requiring `CivicCompletedThisTurn() == true` and
   `GetCostToUnlockPolicies() == 0`, allowing `Cards.lua` to replace C++'s
   auto-slotted deck once during that free civic-completion turn.
5. **Symmetrical Barbarian Clan Camp-Defender Hold
   (`mod/CivvisSolo.lua:319-349`)**: Calls `UnitManager.FinishMoves` on
   Barbarian anti-cavalry units standing on `IMPROVEMENT_BARBARIAN_CAMP` in
   Barbarian Clans mode so C++'s `UNITAI_EXPLORE` tag does not make camp
   sentries wander off un-dispersed camps (applies equally across the map).

---

## 2.3 Optional Diagnostic Handicaps and Native Simulator

1. **Opt-In Handicap Isolation (`CivvisHotseatHandicap.{sql,lua}`,
   `tools/ai_bonuses.py`)**:
   - `CivvisHotseatHandicap.{sql,lua}` are **physically absent** from installed
     `CivvisControl` builds unless `--cheat-level`, `--civvis-difficulty`,
     `--rival-cheat-level`, `--agent-cheat-level`, or `--firaxis-cheat-level`
     is explicitly passed (`tools/civ6_control/install.py:1553-1635`).
   - When requested, `CivvisHotseatHandicap` attaches exact linear Firaxis
     difficulty rungs (`0` = stock Prince AI bonus through `4` = Deity, plus
     extrapolated `5` = Lv 9 and `6` = Lv 10; see [CHEAT_SCALE.md](CHEAT_SCALE.md)).
   - Every Single Player run using those flags writes `native-diagnostic.json`
     (`ai_bonuses.MARK`) before launch and requires a `civvis-bonus-` tag
     prefix (`tools/ai_bonuses.py:55-58, 250-264`) so `civ6_ladder.py` excludes
     it from unassisted rankings; Hot Seat runs record `seat_cheat_levels` and
     `firaxis_cheat_levels` in `table.json` / `people_elo.py:124-135`.
2. **Native Rust Simulator (`civvis` / `gene_screen` / `strategy_elo`)**:
   - Every roster strategy plans through `through_fog` (`Ai::set_fog_honest(true)`,
     `src/strategies.rs:209-212`) on a per-seat fog-redacted clone
     (`game.player_decision_view(pid)`, `src/ai/player.rs:265`), seeing only
     explored tiles, actively visible units, frozen `remembered_cities` for
     fogged cities, and its own revealed future tech/civic tree.
   - Two live-mirror behaviors carry over into simulated benchmarks unless
     toggled off:
     1. `congress_host_joiners` (`src/bin/gene_screen/one_game.rs:302`,
        disabled via `--no-host-join`): models live `WcJoinCast` / `DvJoinCast`
        / `DvClaimCast` pre-ballot Congress peeking (`Game::join_the_cast`,
        `src/game/congress.rs:786-860`) to match `deploy/live-policy.txt`
        ladder games.
     2. `ObservedPublicEmpireStats.city_count`
        (`src/game/player_view/rival_seats.rs:161-165`): exposes met rivals'
        city count (`population` is `None` in `rival_seats.rs`).
   - All `gene_screen` field-calibration flags (`--rival-victory-pace`,
     `--rival-live-yields`, `--rival-mod`, `--rhai-live`) modify only opponent
     benchmark chairs, never the measured CIVVIS seat.

---

## Part 3: Implications for Future Cheat-Star Rating Evaluation

1. **Why RHAI v5.227 Exceeds What Database-Only Gold Pricing Captures**:
   - The 2026-12-24 methodology in [CHEAT_SCALE.md](CHEAT_SCALE.md#how-a-mods-steps-are-counted-2026-12-24)
     assigned RHAI v5 `+1` difficulty step (`1–5` stars) by pricing visible
     unit-maintenance savings and an estimated `30%–80%` Gold-spend discount
     against one Firaxis difficulty step's yield delta, while explicitly noting
     that strategic resources, Siege Move-and-Shoot, Spies, Tourism, and
     Immortal/Deity free Settlers/Builders were left unpriced.
   - The v5.227 audit shows substantial additional non-database and newly added
     value beyond that partial Gold estimate:
     - **New in v5.227**: Unconditional `+2/turn` free Uranium at Nuclear
       Fission + `+1/turn` free Uranium per Oil Well / Offshore Oil Rig
       (`ImprovementModifiers`), plus 5 `BeliefModifiers` / `ImprovementModifiers`
       attachments missed when scanning only mixed-case `ModifierId`.
     - **Unpriced Lua resource & hammer creation**: `SteadyGold` double/triple
       spending of start-of-turn gold + City-State levy ratcheting; **free
       1-unit -> 2-unit Corps / 3-unit Army conversion** out of human sight (up
       to 40% of the AI's military); **0 strategic resources consumed** on all
       Lua-spawned and auto-upgraded units; **90% forgivable 0%-interest credit**
       on unescalated `216g` Encampments + buildings and `120g` Gov Plazas
       without Reyna; free instant Missile Silos and remote `67g`/`134g`
       Builder-less improvements; `WorldBuilder` relocation of placed
       districts/wonders and `+3.0` district stamping onto unrevealed
       strategics; **AI Australia permanent `+100%` Production fake pocket
       wars**; human-only multi-AI war coalitions, forced AI-AI peace (`+40%/t`
       when fighting a human), human-only Settler spite-deletion, and full
       map-hack / MP client exfiltration.
   - Any future recalibration of `elo_page.MOD_CHEAT_LEVELS` for `rhai-5-227`
     should distinguish between **Step 1 (`rhai-5-fair` / Safe)**, **Step 3
     (2+ human online)**, and **Step 5 (SP / Hot Seat / 1H default)**, where
     the full Lua mutator stack operates.

2. **How CIVVIS Should Be Classified on the Scale**:
   - **Yield / Cost / Combat / Unit Handicap Axis (what Scale of Cheating stars
     currently count)**:
     - `CivvisControl` (unhandicapped SP / Hot Seat / CPL) and `CIVVIS AI fix`
       on **`Lv 4 (Prince) - No bonuses` (`fair4`)** grant **0** bonus yields,
       **0** discounts, **0** Combat Strength or XP bonuses, and **0** extra
       units (`0` stars / non-cheating on the handicap scale).
     - `CIVVIS AI fix` at its out-of-the-box lobby default
       (`CIVVIS_BONUSES = 'difficulty'`) on a **Prince** game inherits Firaxis's
       stock Prince AI package (`+8%` Sci/Cul/Faith, `+20%` Prod/Gold, `+10%`
       XP — row `0` of the Firaxis table in [CHEAT_SCALE.md](CHEAT_SCALE.md#what-each-level-hands-an-ai),
       distinct from `fair4` zero-bonus parity).
   - **Information-Parity & Strict Competitive Human-Rules Axis (follow-up
     hardening candidates if strict zero-leak UI parity is desired)**:
     - In `CivvisControl`: gating or retiring `deploy/live-policy.txt` World
       Congress `GetReview` / live-Favor pre-ballot peeking (`WcJoinCast` /
       `DvJoinCast` / `DvClaimCast`); restricting `CivvisHeritageTourismByType`
       and `CivvisReligionMajorityCounts` to public/met-and-visible knowledge;
       and gating `publicEmpireStats` (`population`, `city_count`) + city-state
       `enforces_borders` out of planner inputs during fog/war-cooldown windows.
     - In `CIVVIS AI fix` (`rivals/`): adding `IsRevealed` to `foundPantheon`;
       using `knownResource` in `claimWonder`, `timber`, `offered`,
       `Settle.lua`, and `Crew.lua`; adding `IsVisible` + `IsUnitVisible` to
       `occupied()`; adding `HasMet` to `Settle.lua` `knownCities`; and checking
       `POLICY_ISOLATIONISM` before `cities:Create` in `Work.lua`.
