# The scale of cheating, 0 to 6

> **Just want to play Civ VI against fair AI?** Subscribe to
> [CIVVIS AI fix on Steam](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/steam-mod-civvis-ai-fix/)) — normal Civ VI
> rules (no modded units or balance changes), fast deterministic AI (not an LLM)
> running 100% offline inside Single Player, proven beating Lv 8 Deity with zero
> AI bonuses. Pick **Advanced Setup → CIVVIS bonuses → Lv 4 (Prince) - No
> bonuses** for zero AI handicaps (see the
> [interactive bonus table](https://civvis.ai/steam-mod-civvis-ai-fix/#bonus-levels)).

## In plain English

- **Why "scale of cheating"?** Stock Civilization VI makes higher difficulties harder mostly by giving the AI bigger yield multipliers, extra starting Settlers/Warriors, and a Combat Strength bonus — not by making smarter decisions.
- **Even stock Prince gives the AI small boosts:** Civ VI's own Lv 4 (Prince) AI receives `+8%` Science/Culture/Faith, `+20%` Production/Gold, and `+10%` unit XP. In CIVVIS AI fix, both the default **Match game difficulty** on Settler–Prince and **Lv 4 (Prince) - No bonuses** turn all of those off so every CIVVIS opponent plays strictly on equal footing (#13773).
- **Stars on the ELO Leaderboard:** On [civvis.ai/charts/elo-rankings](https://civvis.ai/charts/elo-rankings/), `(none)` means zero AI bonuses; each star (`★`) adds one difficulty step of handicaps (up to Lv 10 / Deity+2, or extra bonuses added by third-party AI mods).
- **Jump straight to the numbers:** [Exact bonus table by level](#what-each-level-hands-an-ai) · [How AI mods are scored](#ai-mods-on-the-scale)

---

Civilization VI makes its own AI harder by handing it bonuses, not by making
it play better. The scale of cheating counts those bonuses in the game's own
steps over Prince: King is 1 and Deity is 4. Prince is 0, though its AI already
gets one step of yields and combat XP.

Operator, 2026-12-08: "add a lv 5 and lv 6 on the cheat scale (so what a lv 9
ai and a lv 10 ai would cheat at). make sure we can model firaxis ai cheating
in civvis. we should be able to add this capability to any of the ais."

So the scale runs two steps past Deity, and any AI can be put anywhere on it:
a CIVVIS strategy, the simulator's stand-in for the Firaxis AI, a person's
seat, and in the real game a CIVVIS seat or a row Civ VI's own AI plays.

## What each level hands an AI

In [CIVVIS AI fix version 10](CIV6_WORKSHOP.md#choosing-an-ai-difficulty),
**Lv 4 (Prince) - No bonuses** gives CIVVIS opponents no difficulty bonuses
at all, and as of #13773 the default **Match game difficulty** also gives
CIVVIS opponents zero bonuses on Settler through Lv 4 (Prince) while matching
King through Deity. The Prince row below describes Civ VI's own AI. Select
**Prince with Firaxis bonuses** to reproduce that row independently of the
game difficulty. Older Prince saves and the launcher's numeric native
difficulty keep that row.
The unit counts below are extras for an Ancient start. Later starts use
the military unit specified by the active ruleset for that era.

| Level | Name | Science, Culture, Faith | Production, Gold | Unit XP | Combat Strength | Extra Warriors | Builders | Extra Settlers |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| — | Lv 1–3 Settler to Warlord | none | none | none | 0 | 0 | 0 | 0 |
| — | **Lv 4 (Prince) - No bonuses** (CIVVIS fair play) | none | none | none | 0 | 0 | 0 | 0 |
| 0 | Lv 4 Prince (stock Firaxis AI) | +8% | +20% | +10% | 0 | 0 | 0 | 0 |
| 1 | Lv 5 King | +16% | +40% | +20% | +1 | 1 | 1 | 0 |
| 2 | Lv 6 Emperor | +24% | +60% | +30% | +2 | 2 | 1 | 1 |
| 3 | Lv 7 Immortal | +32% | +80% | +40% | +3 | 3 | 2 | 1 |
| 4 | Lv 8 Deity | +40% | +100% | +50% | +4 | 4 | 2 | 2 |
| 5 | Lv 9 (Deity+1) | +48% | +120% | +60% | +5 | 5 | 3 | 2 |
| 6 | Lv 10 (Deity+2) | +56% | +140% | +70% | +6 | 6 | 3 | 3 |

**The yields were one step too low until 2026-12-24.** The game's rows read as
+8% and +20% a step over Prince, and the simulator paid them so. Real games pay
one step more at every level from Prince
([the readings](fidelity/native-difficulty-yields-2026-12-24.json)), as they do
for Combat Strength. Older results at King and above met weaker rivals than the
same command gives now. `--rival-rung -N` counts from the game's level, so
`-3` now gives what `-2` gave; a field with `--rival-live-yields` steers to the
real rivals' yields and hardly moves.

**Combat XP also starts at Prince.** On 2026-12-25,
[ten-point combat awards](fidelity/native-difficulty-xp-2026-12-25.json)
made the extra step measurable. Prince through Deity pay 11 through 15 XP.

**The base-rules table plays without bonuses.** The simulator leaves an
explicit step 0, a person or an exempt seat unassisted. With no person or
exempt seat at a Prince table, nobody gets the Prince AI bonus. The real
game can explicitly give CIVVIS the Prince package. The planner reads that
choice separately from a generic zero.

Levels 0 to 4 are the game's own rungs, audited row by row against the
shipped database ([FIDELITY.md](FIDELITY.md), "The difficulty ladder, table by
table"). Food is never handicapped.

Levels 5 and 6 are not in the game: it ships no difficulty past Deity. They
are the same shipped amounts carried one and two steps on:

- The yields and XP are `LinearScaleFromDefaultHandicap` in the
  game's `Leaders.xml`: one fixed amount a step, so a ninth and tenth level
  are the same formula read two steps further.
- Combat Strength goes up 1 a step from Deity's 4. That 4 is what the game's
  own combat preview shows at Deity
  ([the native readback](fidelity/native-deity-combat-2026-11-05.json)).
- Warriors are 1 a step. Builders and Settlers follow the half-step pattern
  the shipped start table already has from King to Deity (Builders 1, 1, 2, 2;
  Settlers 0, 1, 1, 2), so 3 and 2 at Lv 9 and 3 and 3 at Lv 10.

The numbers live in `data/cheat_scale.json` (`lv9`, `lv10`), beside the game's
ladder in `data/difficulties.json`. `Rules::cheat_rung(level)` reads a level
off both. Lv 9 and Lv 10 are never a game's difficulty: the ladder stays the
game's eight rungs, which the lobby, the fidelity audit and the AI behaviours
that key on Deity all read. They are only ever one seat's bonus package. A
"Lv 9 game" is a Deity game whose AI seats are each dealt level 5.

What the scale does not carry at any level: extra map vision, smarter play,
city-state walls, barbarian strength or the human-side penalties. Those stay
with the game's own difficulty.

## In the simulator: any seat, any level

`GameOptions::seat_cheat_levels` deals a major seat its own level. That level
is then the whole of the seat's handicap (yields, Combat Strength, XP, start
units), whatever the game's difficulty gives the other seats and
whoever plays the seat. A seat that is not dealt one plays the game's rung as
before, so nothing changes for a table that deals none.

On the command line, for every command that takes `--difficulty`:

```sh
# Every AI seat a Lv 9 AI.
civvis simulate --players 4 --cheat-levels 5

# Seat by seat: nothing, Lv 9, the game's own rung, Lv 10.
civvis simulate --players 4 --difficulty deity --cheat-levels 0,5,-,6
```

One number is every seat no person holds (`--human-seats`). A list has one
entry per major seat in seat order, and `-` leaves a seat on the game's rung.

A lobby request (`/new`) takes the same thing as `cheat_levels`: `5`,
`"0,5,-,6"` or `[0, 5, null, 6]`. The game's state reports it as
`seat_cheat_levels`, a save keeps it, and the pregame odds price each seat on
its own level.

## In the real game

`tools/civ6_hotseat.py` has two flags
([CIV6_HOTSEAT_HANDICAP.md](CIV6_HOTSEAT_HANDICAP.md)):

- `--agent-cheat-level 0–6` gives a CIVVIS seat a level's whole package. Our
  seats are Hot Seat humans, which the game gives nothing.
- `--firaxis-cheat-level 5` (or `6`) raises the rows Civ VI's own AI plays.
  Such a row already has its difficulty's bonuses from the game, so only the
  steps past them are attached: a Deity AI plus one step is a Lv 9 AI.

```sh
# Two CIVVIS seats against four Lv 9 Firaxis AIs.
python3 tools/civ6_hotseat.py --players 6 --civvis-seats 2 \
    --difficulty DIFFICULTY_DEITY --firaxis-cheat-level 5
```

In Single Player, `--civvis-difficulty 1` through `8` sets the original
controller and `--rival-mods civvis-ai-fix --ai-fix-difficulty 1` through
`8` sets the Workshop opponents. The launcher also accepts `--cheat-level
match` for the highest opposing level and `--rival-cheat-level` to raise
computer players. See [Single Player examples](CIV6_HOTSEAT_HANDICAP.md#in-a-single-player-game).

Lv 9 and Lv 10 were read back from real games on 2026-12-24, for our own seat and for
computer players: the yields and Combat Strength in the game's own breakdowns, and the
units as they arrived
([Seen in the real game](CIV6_HOTSEAT_HANDICAP.md#seen-in-the-real-game-2026-12-24)).

## On the site

The Elo table's Scale of Cheating column shows a row's level in stars, a
star a step (operator 2026-12-10: "lets use stars to denote cheat level"):
none at Prince, ★★★★ at Deity. Lv 9 (★★★★★) and Lv 10 (★★★★★★) each keep a
row above Mods. Neither is rated yet: no game has been played against them.

Checking **Cheating** lists the players with bonuses and opens a check for each
level, Lv 4 (Prince) to Lv 8 (Deity) (operator 2026-12-30; docs/ELO.md, "The
scoreboard: non-cheating first, cheating on a check").

Under **CIVVIS self-play** the six CIVVIS strategies of the table are rated
with the bonuses of Lv 5 to Lv 8 too, from tables they play against each other
(docs/ELO.md, "The strategies with an AI's bonuses"). Under **Firaxis play** a
strategy gets such a row once it has played real Hot Seat games with
`--agent-cheat-level`; none has.

## AI mods on the scale

An AI mod that changes only how the rivals think keeps the game's own difficulty
step (`0` at Prince to `4` at Deity). An AI mod that adds AI-only discounts,
yields, free units or combat mechanics of its own carries those extra steps in
`elo_page.MOD_CHEAT_LEVELS`, so a mod that cheats even at Prince stands under
**Cheating** rather than **Non-cheating** on the scoreboard. Hovering over the
Scale of Cheating stars cell on the ELO tables explains the audited rules
changes for every rated mod (`elo_page.MOD_CHEAT_NOTES`).

See [AI_CHEAT_AUDIT.md](AI_CHEAT_AUDIT.md) for the complete line-by-line
human-rules audits of RHAI v5.227 Beta (`rhai-5-227`) and CIVVIS (`CivvisControl`
and `CIVVIS AI fix`).

### How a mod's steps are counted (2026-12-24)

Operator, 2026-12-24: "please reevaluate the cheat level of rhai. maybe it
should just be 4 star for lv 8, if there are no additoinal cheats used beyond
the standard edity cheats." There are more, at every level from Prince, in both
versions. The rule for how many stars they add:

- Apply the mod's files, at its default settings, to a copy of the shipped
  database, and list what only an AI player gets. A row that no player can ever
  meet (it asks for an era before Medieval and a Future civic) steers the AI's
  choices and is not a bonus. A rule changed for every player is not one either.
- Price that in Gold a turn, other yields at 2 Gold (the game's own
  `GOLD_EQUIVALENT_OTHER_YIELDS`), for the mod's rivals in our real games.
- Divide by what one difficulty step is worth to the same rivals on the same
  turn, and round to a whole step. A mod with any such bonus gets at least one.

| Rivals, turns 75 to 150 | Army | Upkeep saved, Gold a turn | Steps, low to high | Middle |
| --- | ---: | ---: | ---: | ---: |
| RHAI v3.2.8, Prince | 9–12 | 8–23 | 0.2–0.9 | 0.5–0.6 |
| RHAI v3.2.8, Deity | 24–26 | 32–90 | 0.3–1.6 | 0.7–1.1 |
| RHAI v5.222, Prince | 16–18 | 14–37 | 0.3–1.2 | 0.7–0.8 |
| RHAI v5.222, Deity | 26–28 | 34–86 | 0.4–2.2 | 0.9–1.4 |

So both are one step. v5 stood at two until this count; two is only the high end
of its last row, at turn 150.

A step's worth is taken off the rivals' yields before their difficulty bonus, so
these figures rest on that bonus. They were first worked out with none at Prince
and +80% Gold at Deity, and are redone here with the +20% and +100% real games
pay (see the level table). Each rose by 9% to 17%, and both versions
stay at one step.

This is an estimate, from real games of 2026-12, up to 22 a version at Prince and
12 at Deity. Our logs show only the rival units our seat could see (a twentieth
to a quarter), so upkeep is the seen units' saving times 70% to all of the army.
Nobody logged what RHAI paid for a unit: v3 is taken to spend 10% to 40% of its
Gold on upgrades, v5 30% to 80% on units and upgrades, and at the high end a
tenth more for replacements. The extra Amenities run from nothing
to half the cities one band happier. Left out, for want of a price: strategic
resources, siege units that move and shoot, spies, Tourism, and the Settlers and
Builders from Immortal up; and, on the other side, a difficulty step's Combat
Strength, XP and starting units.

### Real Strategy v2.3.1 (`real-strategy`) — +0 steps (`0–4` stars)

No AI-only rules changes or cheats: changes AI preference lists (`AiLists`,
`AiFavoredItems`, `PseudoYields`), `Units.PseudoYieldType` for the Norwegian
Longship, and Lua strategy / Great Work activation under normal base rules.

### AI+ (2019-03-15) (`ai-plus`) — +0 steps (`0–4` stars)

No AI-only yield, unit or combat bonuses beyond Firaxis difficulty. Changes AI
tactics/behavior trees (`core.xml`) and shared diplomacy/warmonger parameters
for all players (`diplomacy.xml`: `DIPLOMACY_WARMONGER_POINT_PERCENT_DECAY=130`,
`STANDARD_DIPLOMACY_PEACE` max +12, lower war/peace transition thresholds).

### RHAI v3.2.8 (`rhai`) — +1 step (`1–5` stars)

Audited against the pinned Workshop files (`RH_AI.modinfo`, default single-player
Gathering Storm settings from `core/Other/Parameter_Setup.sql`:
`RH_AI_SETTINGS=1` / `LOWER_DIPLO_OFFSET`, `RH_AI_CONFIG_STARTING_UNITS=0`,
`RH_AI_CONFIG_EARLY_AGG=0`; impossible valuation-dummy `RequirementSets`
excluded):

| Difficulty | Vanilla step | Assigned cheat level | Stars | Audited RHAI v3.2.8 AI-only bonuses on top of Firaxis |
| --- | ---: | ---: | --- | --- |
| Lv 4 Prince | 0 | 1 | ★ | Always-on mod base (+1 step): each Luxury serves 1 more city (`LAI_Main3.sql`); extra strategics from each source (+1/t Horses, Iron, Coal, Oil, Aluminum, Uranium and +2/t Niter from Turn 1, stacking again at Mil Eng / Industrialization / Chemistry / Combined Arms / Nuclear Fusion, plus +12 Aluminum and +4 Uranium at Future Tech); -1/-2/-4 unit maintenance; 35% gold and 35% resource upgrade discounts and -20% strategic unit cost; free permanent Rationalism at Ideology; +30% Aqueduct/Spaceport and +40% Canal production; +10 captured-city Loyalty and +1 Builder movement; AI-only policy/belief city yield boosts (+2 Gold Colonization/Veterancy, before the Medieval era +1/+4 Science Natural Philosophy and +8 Production Craftsmen, +2 Science Future Counter Culture, duplicate first Envoy on Fascism/Oligarchy, +3–7 Faith on Defender of the Faith / Just War / Holy Order / worship beliefs, +3 Gold on tier-3 Ideologies); Gandhi AI +15×difficulty Production/city at Scientific Theory; 2 free Anti-Air Guns per Spaceport (`MajorStartingUnits`, `AiOnly=1`); free capital AA Gun / Mobile SAM at Advanced Ballistics / Guidance Systems / Nanotechnology (plus shared diplomacy and fuel-penalty tweaks) |
| Lv 5 King | 1 | 2 | ★★ | Base mod cheats (+1 step) plus Classical +2 Oil a source (+10 stockpile cap) and +1 extra AA Gun per Spaceport |
| Lv 6 Emperor | 2 | 3 | ★★★ | Base mod cheats (+1 step) plus Classical +1–2 a source all strategics (+20 cap) and +4 extra AA Guns per Spaceport |
| Lv 7 Immortal | 3 | 4 | ★★★★ | Base mod cheats (+1 step) plus a 2nd extra city per Luxury at Economics, Classical +3–7 a source all strategics (+70 cap), 2 free tech Builders (Mil Eng & Industrialization), and +1 free Supply Convoy per Spaceport |
| Lv 8 Deity | 4 | 5 | ★★★★★ | Immortal mod tier (+1 step) plus extra Apprenticeship free Builder, +7 extra AA Guns & +2 Supply Convoys per Spaceport, and free AA Gun / Mobile SAM on late buildings and Space projects |

### RHAI v5.222 Beta (`rhai-5`) — +1 step (`1–5` stars)

Audited against the pinned Workshop files (`RHAI_V5_Beta.modinfo`, default
single-player Gathering Storm settings from `core/GameSetup/RH_Parameter_Setup.sql`:
`RH_AI_CONFIG_MP_COMPAT=0`, `RH_AI_CONFIG_LATE_STRATEGICS=1`,
`RH_AI_CONFIG_SIEGE_MOVE_SHOOT=1`; default-off difficulty modes such as
`RH_AI_CONFIG_STARTING_UNITS=0` remain inactive, and stripped SQL blocks such as
`RH_FreeAntiAir_Strip.sql` and impossible valuation-dummy `RequirementSets` such
as `RH_POLV_AUX_REQ_S` are excluded):

| Difficulty | Vanilla step | Assigned cheat level | Stars | Audited RHAI v5 AI-only bonuses on top of Firaxis |
| --- | ---: | ---: | --- | --- |
| Lv 4 Prince | 0 | 1 | ★ | Always-on mod base (+1 step): `RH_m023.lua` unit gold discounts (50% cost on first 2 Settlers, 65% after; 65–80% Builders; 30% off all bought units Medieval–Industrial and 50% off Modern+, stacking with 94–97% off AA/SAM and 90–95% off Nuclear Subs, 75% off the next unit for each one lost (12 at most, for 30 turns at Standard speed) and the price back for a bought unit lost within 10, anytime Faith-buying of Settlers/Builders without Monumentality, 70% hidden gold vault, instant remote tile improvements and buildings); -1 to -4 unit maintenance; 45% permanent gold / 35% resource upgrade discount plus +50%/+50% with military production cards (up to 95%/85% off); -20% strategic unit cost; ~25–40% Corps/Army production discounts and +30–100% Aqueduct/Spaceport/Canal/Nuclear production; each Luxury serves 1 more city; extra strategic resources from each source; Siege Move-and-Shoot (`MODIFIER_PLAYER_UNIT_ADJUST_MOVE_AND_ATTACK`); +1–3 spy op levels, +2 spy escape, and +1 Diplomatic Visibility (+3 Combat Strength) only over a civilization where it has a Spy with Linguist or Disguise; free permanent Rationalism at Ideology; auto-themed museums/wonders; +10 captured-city Loyalty and +1 Builder movement; 0%-interest credit-buying of Encampment/Barracks/Armory (`RH_m019.lua`); free Settler on Monumentality |
| Lv 5 King | 1 | 2 | ★★ | Base mod cheats (+1 step) plus +8% Tourism (`HIGH_DIFFICULTY_SLIGHT_TOURISM`) and Classical +2 Oil a source (+10 cap) |
| Lv 6 Emperor | 2 | 3 | ★★★ | Base mod cheats (+1 step) plus +16% Tourism, Classical +1–2 a source all strategics (+20 cap), early building-triggered Builders (Library/Shrine/Amphitheater/Barracks/Stable pre-Construction), 2 free tech Builders, and +2 Military Engineer charges |
| Lv 7 Immortal | 3 | 4 | ★★★★ | Base mod cheats plus Immortal tier (+1 step): free Settlers on Government Plaza / Gov Plaza buildings / Diplomatic Quarter / Consulate / Chancery and free Builders on Industrial Zone / Commercial Hub / Harbor buildings (draining only unvaulted gold while `RH_m023.lua` skims up to 70% into `RH_VAULT_G`), a 2nd extra city per Luxury at Economics, +34% Tourism (+24% + 10% at Cultural Hegemony), Classical +3–7 a source all strategics (+70 cap), and +1 free Supply Convoy per Spaceport |
| Lv 8 Deity | 4 | 5 | ★★★★★ | Immortal mod tier (+1 step) plus +42% Tourism, extra Apprenticeship free Builder, and +2 free Supply Convoys per Spaceport |

### RHAI with no bonuses (`rhai-fair`, `rhai-5-fair`) — +0 steps (`0–4` stars)

Operator, 2026-12-24: "yes non cheating RHAI should be on the table." Both
versions, made on each host from the author's pinned files
(`tools/civ6_control/rival_fair.py`; `rival_mods.py fetch rhai-5-fair`):

- Every row that pays only an AI player is pointed at a requirement nobody meets:
  112 `Modifiers` rows of v3, 167 of v5. AI-only penalties go with them. The
  free Anti-Air Guns and Supply Convoys at a Spaceport are dropped.
- v5's "Multiplayer Mode" is fixed at "Safe: + AI planning", of which the author
  says "Nothing acts directly on units or cities". The scripts above it move
  Gold, units and buildings for the AI, the Settler discount among them. They
  also do its scripted buying and settling, which the author calls "The biggest
  gain of any step". So this is v5 as a planner: it loses more than its bonuses.
- What the mods change for every player stays (above, and below for v5), and so
  does what only narrows the AI's choices.

`tools/rival_mod_audit.py` applies a mod to a copy of the game's database at every
speed and lists what only an AI player gets: 112 rows for v3, 159 for v5 at its
default setting, none for either build. A game says which it played by the
build's own mod ID.

**Rules it changes for every player, ours too (read 2026-12-24).** The table
above is what RHAI hands its AI players. Its data files also rewrite rows of the
shipped rules that apply to all seats, so a live game against `rhai-5` is not a
game under the shipped rules. Found by applying the pinned Workshop files, with
default settings, to a copy of the shipped database and comparing every table:

| Rule | Shipped | RHAI v5.222 |
| --- | --- | --- |
| Trade Policy resolution, option A: 4 Gold a route | paid to the city the route arrives at | paid to the city that sent it |
| `DIPLOMACY_WAR_MIN_TURNS`, `DIPLOMACY_PEACE_MIN_TURNS` | 10, 10 | 15, 15 |
| `COMBAT_STRENGTH_REDUCTION_INSUFFICIENT_FUEL` | 20 | 15 |
| War weariness lost at peace: on signing, then each turn | 2000, 200 | 2200, 220 |
| Grievances for a civilization's last city: major, city-state (percent) | 200, 100 | 220, 135 |
| Grievances for razing (percent); points for a liberation | 200; 32 | 280; 96 |
| City-state Production for military units, for Walls | +200%, +200% | +350%, +500% |
| Ibn Khaldun, happy and ecstatic cities (percent) | 2, 4 | 4, 8 |
| A friendship that runs out, or an alliance that is left, leaves the pair | Friendly | Neutral |
| City-states at the Classical era | nothing | Ancient Walls, free |

It also raises most of what leaders hold against each other (agenda and
diplomacy penalties) by about a half. The other new rows do nothing for us: they
ask for an AI player, add to a yield only the AI reads, or set a marker for the
mod's scripts. Farms on Hills and a few more placements move from a table to a
modifier, which human players still have.

RHAI v3.2.8 doubles Ibn Khaldun too. Happy and ecstatic cities that had his bonus
read 14% and 28% in the six logged games with it, and 12% and 24% in the five
without RHAI.

Two of these were checked against the logs. The Trade Policy payment: in games
without `rhai-5` the receiving city's Gold shows 4 a route and the sender's does
not move; in games with it the receiver shows nothing and the sender's route
gains and loses exactly 4 as the resolution starts and ends (13 games between
them). The war minimum: the engine still made peace at turn 88 of a war begun at
75, so the parameter alone does not say when peace is open
(`CivvisTrade.aiPeaceLocked`).

So take a rule, or the size of one, from games without `rhai-5`: the engine keeps
the shipped values. Fifteen of the twenty December games replayed for
[the divergence scoreboard](fidelity/SCOREBOARD.md) had it; the scoreboard's
newest three did not.

**In the native simulator (2026-12-17).** `gene_screen --rivals … --rival-mod
rhai-5` seats every rival chair under part of this audit, as runtime player
attachments (`data/modifiers.json`: `rhai5`, `rhai5_maintenance_2`,
`rhai5_maintenance_4`, `rhai5_strategics*`; `rival_mod_bundles` and
`rival_mod_handicap_bundles` in `src/bin/gene_screen.rs`), and
lets those chairs test their Gold reserve against the discounted quote rather
than the list price, so a discount buys more rather than only costing less:

| Modelled | As |
| --- | --- |
| Settler and Builder Gold discounts | 65% and 70% off (the audit's 50%-then-65% and 65–80%, flattened) |
| Bought-unit discounts | 30% off Medieval–Industrial and 50% off Modern+ military units (by the unit's tech or civic era), 90% off Nuclear Submarines, 95% off AA guns and Mobile SAMs |
| Upgrade discounts | 45% Gold, 35% strategic resource |
| Unit maintenance | -1 Gold a unit, -2 from Gunpowder, -4 from Replaceable Parts (the audit gives -1/-2/-4 without the steps: these are assumed) |
| Strategic unit cost | -20% |
| Corps/Army | 30% off (the audit's ~25–40%) |
| Siege Move-and-Shoot | every siege unit the chair owns |
| Extra strategics from each source worked (2026-12-26) | Per resource, as the mod's files give them (`core/Main/RH_LAI_Main2.sql`, `AI_BONUS_STRATEGICS_*`; `core/Other/RH_Strategics.sql`). Always: 1 more a turn of Horses, Iron, Coal, Oil, Aluminum and Uranium, 2 of Niter. With a technology: Horses and Iron 1 more at Military Engineering and again at Industrialization; Niter 2 at Industrialization and at Chemistry; Coal 1 at Chemistry and 2 at Combined Arms; Oil the same; Aluminum 1 and 1; Uranium 2 at Nuclear Fusion. From the Classical era by handicap: King 2 Oil; Emperor 1 Horses, Iron, Coal and Aluminum, 2 Niter, Oil and Uranium; Immortal and Deity 2 Horses, Iron and Coal, 3 Oil, 5 Niter and Uranium, 6 Aluminum; each tier with those below it. A Deity chair's Iron mine pays 3 a turn before the Classical era and 6 in it, where the game's pays 2 |
| Stockpile cap | 10, 10 and 50 more of each Strategic resource held from the Classical era, at King, Emperor and Immortal or Deity, each with those below it |

The Classical era is read off the chair itself: it holds a Classical technology
or civic. The mod asks `REQUIREMENT_PLAYER_ERA_AT_LEAST`, and a runtime
attachment can require a technology or a civic, not an era. The mod's
`RH_CLASSICAL_STOCKPILE`, for every player, names no amount and is left out.
The 12 Aluminum and 4 Uranium a turn the mod hands a seat that holds Future
Tech (`core/Main/RH_LAI_Main4.sql`) are not modelled.

Not modelled yet: the extra Luxury Amenity,
Tourism, Faith-bought Settlers and Builders, free Settlers and Builders from
buildings, the gold vault, credit-buying, instant remote improvements, spies,
Diplomatic Visibility, captured Loyalty, Builder movement, free Rationalism
and the production bonuses. Nor is RHAI's behaviour (its AI preference lists
and behaviour trees): the chairs still play our deployment genome.

**The rules alone change nothing; RHAI's war does.** Deity, 6p Continents,
one measured seat on the deployment genome (`--target-mix science,religion`)
against five `firaxis-faithful` chairs (`--handicap rivals --rival-chairs 5
--rival-pace --rival-late-science 75 --rival-space-floor 62
--rival-victory-pace 175`), 48 games each, seeds 59200000+, 2026-12-17:

| Chairs | Our wins | Eliminated | Rivals win |
| --- | ---: | ---: | --- |
| Firaxis calibration (`--rival-rung -2`) | 27 (56%) | 0 | Science t163 |
| + `--rival-mod rhai-5` | 27 (56%) | 0 | Science t164 |
| + `--rival-host-tactics --rival-war-pace 400` | 24 (50%) | 7 (15%) | Science t168 |
| + `--rival-war-pace 1500` | 21 (44%) | 14 (29%) | Science t163 |
| **+ `--rival-war-pace 1500`, no `--rival-rung` (+2 steps)** | **4 (8%)** | **16 (33%)** | **Science t144** |
| Live RHAI v5.222, Lv 6–8 (12-15/16) | 0 of 10 | 7 of 20 at Lv 4–8 | Science, median t178 |

The last setting is the RHAI v5 Deity field the training screen plays: the
Firaxis-calibrated field (yields two rungs down) raised by two steps, what the
Scale gave RHAI v5 until 2026-12-24 (one now; the field keeps two, the setting it
was compared with live games at), warring at fifteen times the live-fitted hazard with the
host's tactics, as live RHAI does (it took our capital in 10 of 20 games and
accepted 9% of our peace offers, against Firaxis's 28%).

### `--rival-mod rhai-5-live`: rivals that fight as hard as the live ones

For whole games use the profile `rhai-5-live-whole` ([`docs/DEITY_GENE_SCREEN.md`](DEITY_GENE_SCREEN.md)):
the field below is fitted to turn 120, and its rivals finish some 40 turns early.

**Use this field for anything about survival** (2026-12-22). The one above opens
as many wars as live RHAI and matches it to about turn 60, but its armies do not
hurt: by turn 100 our seat had lost a quarter of the cities it loses live. A
change that saves cities reads as nothing there, because few are ever in danger.

`rhai-5-live` is `rhai-5` plus how RHAI v5 fights. It needs `--handicap rivals`,
`--rival-host-tactics` and `--rival-war-pace 560` (560 plays the fitted odds as
they stand; another number scales them from there):

| Part | Set from |
| --- | --- |
| Army: a chair short of the live army upgrades, buys and trains soldiers; one with the live number of soldiers trains no more and drops its weakest (`rival_army`). Since 2026-12-26, Deity at Online speed among four players or more: it trains the kind it is most short of by the live mix, 12% siege, 22% shooters and the rest the front line (one its city cannot train yet gives way to the next), and drops the weakest of the kind it has most too many of | the live rivals' mean army and soldiers by turn: 47 games at Deity, 39 at Prince, a straight line between; the mix from the rivals' land soldiers in our seat's sight from turn 40 to turn 60, 44 games |
| The army's technologies (since 2026-12-26, the same games): a chair is handed each of fourteen technologies, with what it lacks on the way, on the turn a draw off the live shares names: Bronze Working, Iron Working, Horseback Riding, Engineering, Machinery, Apprenticeship, Military Engineering, Military Tactics, Stirrups, Gunpowder, Metal Casting, Military Science, Ballistics, Replaceable Parts (`rival_arms`) | the share of the rivals our seat had met that hold each one on eleven turns from 30 to 150: 46 games, 82 rivals on turn 50, 138 on turn 100 |
| The soldiers our seat kills (since 2026-12-26, the same games): a chair is short the soldiers the measured seats killed, and 8% of what it is short comes back a turn. It wants the live army and is held to the live number of soldiers, both less the share it is short, and never under two fifths of either. The number matters as much as the army: a chair's own play trains soldiers all game and the pace drops the weakest over the number. The kills are the engine's own count of a seat's soldiers lost to each major (`CombatLedger::units_lost_to_seat`; `rival_army::Losses`, `tools/rhai_refill.py`) | a live rival's army over the live curve before, at the end of and ten turns after ten turns in which our seat killed its soldiers, against the rivals it killed none of: 46 games; 18% and 8% under after six or more (12 such decades), 7% and 9% under after three to five (31) |
| The same with two players (since 2026-12-27, Prince to Deity): 5% of what a chair is short comes back a turn, and it never wants under half. The live curves of a duel (`DUEL_ARMY`, `DUEL_SOLDIERS`) are means over rivals that had lost soldiers to our seat, so a chair that has lost none keeps more than they say: both are divided by the share those rivals had kept (`DUEL_KEPT`, 0.58 to 1). A chair more than 5% over the army it wants drops its weakest: the number alone left it too strong, since what our seat kills is its front line | `tools/rhai_refill.py --duels`: 64 duels against v5. After six or more kills in ten turns a rival stands under those that lost none by 12% at their end, 8% ten turns on and not at all twenty turns on from Emperor up (52 decades); at Prince and King by 35%, 40% and 29% (32) |
| Ships (since 2026-12-26, the same games): a share of a chair's fighters is ships: none before turn 15, 9% by turn 25, 15% by 45, 18% by 55, 20% by 65, 28% by 75 and 31% from turn 85. The siege, shooters and front line share what is left as before. A chair trains the strongest ship its city can when ships are what it is most short of, and a chair whose cities can train none trains soldiers; over the number, it drops ships like any other kind it has too many of. The army and the number of fighters a chair is held to do not change, so its land army is smaller by the ships' share (`rival_army::LIVE_SHIPS`, `tools/rhai_fleet.py`) | the ships among a live rival's military units in our seat's sight, each unit once a game in each ten turns: 46 games, 31 to 44 of them with a rival's unit in sight in each ten turns from turn 20 |
| Cities (since 2026-12-26, Deity at Online speed among four players or more): a chair behind the live city count of twelve turns ahead trains a Settler, one at a time and only while a landmass of its own has a site, and the pace walks the Settlers of a chair that is behind to the nearest such site out of a raider's reach (`rival_cities`) | the mean cities of a live rival by turn: 46 games, 138 rivals at turn 100 |
| Cities of a duel's rival (since 2026-12-27, Prince to Deity at Online speed): the same pace on a curve for each level (`DUEL_CITIES`). Left to its own plan the chair stopped at ten cities | the mean cities of the one rival by turn, `tools/rhai_rival_size.py --duels`: 64 duels against v5. At turn 100 and 150: Prince 9.0 and 10.9, King 9.4 and 12.1, Emperor 14.2 and 18.6, Immortal 14.6 and 19.4, Deity 16.3 and 21.9 |
| Yields a citizen in a duel (since 2026-12-27, King to Deity): what the six-player curves say, times 1.25 on Production at turn 125, 1.4 at turn 150 and 1.32 from turn 175, and times 0.7 to 0.8 on Culture from turn 60 (`rival_yield_curve`'s `RHAI_IN_A_DUEL`); to turn 100 Production is the same | the median over 57 duels against v5, a level's own curve taken as one |
| The filmed match, six players at Emperor and Quick speed (since 2026-12-27): its own army, soldiers and cities by turn (`rival_army`'s `FILMED_ARMY` and `FILMED_SOLDIERS`, `rival_cities`' `FILMED_CITIES`), and a chair misses its dead as at Deity. A chair plans for no more cities than its curve says, and from turn 100 it is asked for 15% more than the films, because the land fills up. The three rivals of a game are drawn as a strong, a middling and a weak one, 1.4, 1.0 and 0.6 of the mean from turn 100 (`FILMED_SHARES`). Until then such a game read the Online tables by raw turn: on turns 50, 100, 150 and 225 a chair's army was 376, 810, 1,362 and 1,481, filmed 244, 553, 1,294 and 2,409 | the rivals our three seats had met in Games 1 to 5 of Series 3, against v5.222: 10 on turn 50, 14 on turns 100 to 150, 11 on turn 200 and 4 on turn 240 |
| Eras (since 2026-12-26, the same games): from 15 turns before the countdown to the next era may begin, as many chairs as the countdown still lacks, the nearest ones, study the quickest way to a technology or civic of that era; each game draws once for every era whether it comes on time (`rival_eras`) | the same 46 games: the Medieval era on time in 42 of 45, the Renaissance in 40 of 40, the Industrial in 22 of 34, the Modern in 31 of 31, the Atomic in 21 of 22 |
| Land assaults on our cities (`RHAI_RATES`) | 35 live games; an assault starts at ×0.2 of the rate read there and goes on at 0.9 |
| Assaults from the sea (since 2026-12-26): a chair's ships are governed as its land units are, at the same rates (`HostRates::ships`) | 49 live games: a ship with a city of ours in reach struck it at least as often as a land unit of its kind. Melee: 9% when it must move and 31% when it need not, against 8% and 24%. Ranged: 7% and 46%, against 4% and 25%. So the land rates are on the low side for a ranged ship that need not move |
| Advance on our cities | x1.6: 2.1 soldiers a rival within 3 tiles on a war turn, live 2.06 |
| War odds a turn (`rhai_logit`, since 2026-12-26): a city of the rival's that our seat has seen within 15 tiles of one of ours x3.1, none seen x1.4; four of its soldiers in our sight within 4 tiles of our cities x7.8, the chair's own count divided by three (`RHAI_SOLDIERS_SEEN`); raw turns 76 to 150 x0.45. No line at 7 tiles, and no roll inside a peace treaty | 47 live games, 145 wars in 8,603 rival-turns in which the rival could declare; `python3 tools/rhai_war_fit.py` fits it again from the ledger |
| Joint wars: 8% to join a war just opened on us (`JOINS`), and odds x1.6 while another major is at war with us (`RHAI_ALSO`) | 160 live chances to join, 13 taken; the same 145 wars |
| Wars between the chairs (`RHAI_PAIR_WAR`, `RHAI_PAIR_PEACE`) | 307 such wars in 43 live games |
| Wars to take a city-state within 6 tiles: 3% a turn from turn 45 (`RHAI_TAKES_A_CITY_STATE`) | 65 live games: 16% of those we met by turn 40 are a rival's at turn 100, 33% at 150 |
| +3 Combat Strength | RHAI's extra level of Diplomatic Visibility; read again 2026-12-24, RHAI has it only through a Spy with Linguist or Disguise, so this is more than the rule gives |
| Genome: a frozen list (`rhai_live_chairs.txt`) | the published defaults of 2026-12-22 |

The list is frozen because live RHAI stays as it is when our defaults move. The
chairs of the other faithful fields play the defaults of the day, so those
fields get harder or easier with each publication: the 91 defaults that moved on
2026-12-22 took our seat's survival to turn 100 from 75% to 63%, with nothing
changed in our own play (240 paired games). Compare two arms only on one build.

Deity, 6p Continents, the live seat's genome, against live 6-player Deity games
of 12-20..22 against RHAI v5.222:

| By turn 100 | Live (33-35 games) | `rhai-5` (120) | `rhai-5-live`, tuned maps (120) | `rhai-5-live`, fresh maps (120) |
| --- | ---: | ---: | ---: | ---: |
| Wars on our seat | 1.91 | 1.86 | 1.88 | 2.02 |
| Cities lost | 2.03 | 0.54 | 1.92 | 1.77 |
| Seat alive at turn 80 | 79% | 99% | 75% | 80% |
| Seat alive at turn 100 | 64% | 97% | 61% | 62% |
| Rival army at turn 50 | 637 | 356 | 668 | 666 |

Seeds 905531000+ (tuned) and 905541000+ (fresh). The live sample is small: its
64% is good to about 8 points either way. These games had a war rate of 1200 and
chairs without Scouts; the field was refitted two days later.

**Refitted 2026-12-24: the chairs' war rate is level, at 800.** At 1200 the chairs
also carried the Deity opening's extra odds of war up to turn 45. Live RHAI has no
opening rush, so its chairs no longer carry one. The rush was always too strong
here, and got worse as the chairs met our seat sooner: on the same 47 maps, 64% of
seats were at war by turn 45 on the build of the day before, 72% on this one
without the chairs' Scouts (#9017), and 89% with them. What else moved between the
two builds was not traced.

| | Live (36 games) | 1200 with the rush (52) | **800, level (64)** | **800, fresh maps (100)** |
| --- | ---: | ---: | ---: | ---: |
| Rivals met by turn 30 / 60 / 100 | 1.0 / 2.2 / 3.7 | 1.0 / 2.1 / 3.4 | 1.1 / 2.1 / 3.6 | 0.8 / 1.9 / 3.8 |
| Wars per 100 rival-turns met and at peace, t1-30 / 31-60 / 61-90 | 1.6 / 2.1 / 1.6 | 6.5 / 5.0 / 2.0 | 1.4 / 2.5 / 1.8 | 2.8 / 2.5 / 1.9 |
| At war by turn 45 | 42% | 88% | 44% | 42% |
| Wars on our seat by turn 100 | 1.97 | 2.85 | 2.25 | 2.19 |
| Median first war | t47 | t31 | t47 | t48 |
| Seat alive at turn 80 / 100 | 83% / 67% | 69% / 40% | 73% / 56% | 77% / 59% |

The live column is the 36 games of 12-20..23 whose log starts at turn 1. The first
two simulated columns share their maps (947100000+), which were hard ones: the
build of the day before kept 51% of seats alive to turn 100 on 47 of them, and 66%
on the 128 maps of #9045. The fresh maps are 948000000+, with the live list of
12-24. What is still off there: our seat meets a quarter fewer rivals by turn 30
than live, and those it meets declare a little sooner.

A result on this field from a build of 2026-12-24 before this refit was judged on
the third column. Older builds are nearer the live record.
`tools/deity_gene_screen.py` now prints its baseline beside these live numbers and
says when they part. `rhai-5-moods` was read again too, on the hard maps: at war by
turn 45 in 30% of games, first war at a median turn 54, 1.64 wars and 61% alive by
turn 100. `--rival-mod rhai-5`, at 1500, still has the rush and has not been read
again since the Scouts.

**Refitted again 2026-12-24: the chairs befriend our seat as rarely as live RHAI,
and the war rate is 525.** They had used the friendship rate of Firaxis' own AI.
In the same 36 live games RHAI struck its first friendship with us in none of 349
rival-turns to turn 30 and in 23 of 5,256 after, under a third of that rate
(`RHAI_WARM_HAZARD`). A friend declares no war, so with fewer friends the rate of
800 gave more wars, and it came down.

| By turn 100 | Live (36 games) | Firaxis friendships, 800 | RHAI friendships, 800 | 675 | **525** | **525, new maps** |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Turns at peace spent as friends, t31-60 / 61-90 | 3% / 9% | 17% / 27% | 6% / 10% | 6% / 11% | 7% / 11% | 6% / 7% |
| Wars on our seat | 1.97 | 1.97 | 2.33 | 2.21 | 2.09 | 2.33 |
| At war by turn 45 | 42% | 43% | 44% | 42% | 39% | 46% |
| Seat alive | 67% | 54% | 52% | 49% | 53% | 53% |
| Rivals within 7 tiles of our cities that went to war with us | 84% of 61 | - | - | - | 88% of 120 | 88% of 122 |
| The other rivals we met | 12% of 90 | - | - | - | 26% of 267 | 34% of 244 |

100 maps a column, the first four on 948000000+ and the last on 952000000+, all on
one build of `main` (414e082c3c). That build is a little harder on our seat than
the one of the table above: 59% were alive there on the first 100 maps, 54% here.

**Refitted 2026-12-26: the chairs open wars by the distance live RHAI keeps.**
They had rolled the shape of Firaxis' own AI, where a city within 7 tiles is
worth odds x3.6 over one at 8. Live RHAI v5 opens 2.43 wars per 100 rival-turns
within 7 tiles, 2.54 at 8 to 10, 1.50 at 11 to 15 and 0.41 beyond (47 games, 145
wars), and from raw turn 76 to 150 half as many as before it. A rule that kept
our cities eight tiles from a rival's won simulated games by the old line alone.
The chairs now roll a fit of those games (`docs/gene_screens/rival_war_pace.md`
has the terms and the table), on the turns a rival can declare. The pace stays
560.

| 96 maps to turn 150 (942000000+) | Live, 47 games | Before (600 maps) | **Now** |
| --- | ---: | ---: | ---: |
| Wars per 100 chair-turns at peace, turns 1-30 / 31-60 / 61-90 | 1.68 / 2.47 / 1.39 | 1.39 / 2.11 / 1.57 | **1.71 / 2.27 / 1.26** |
| turns 91-120 / 121-150 | 0.95 / 0.87 | 1.15 / 1.17 | **0.76 / 0.80** |
| Wars opened on our seat by turn 100 | 1.76 | 2.21 | **1.95** |
| At war by turn 45 | 37% | 45% | 46% |

What it does not get right: the simulated seat meets its rivals sooner (1.28 by
turn 30 against 1.00 live), so more seats are at war early at the same odds a
turn. And a chair keeps three soldiers in our sight near our cities for each one
a live rival keeps; the odds count them three to one, the armies still stand
there.

**At Prince (2026-12-24) add `--rival-live-yields`, and `--no-host-join` for a Hot
Seat table.** Until then the chairs kept the Deity army at every level. The army, the
number of soldiers and the yields of `--rival-live-yields` now have a Prince reading
each, all from 39 filmed six-player Online Hot Seat games of 12-17 to 12-24 (three
CIVVIS seats each). Median RHAI seat at turn 50 / 100 / 150, three CIVVIS seats
against three chairs, 40 maps (495000000+), all victories on:

| At Prince | Army | Science | Technologies |
| --- | ---: | ---: | ---: |
| Filmed (52 / 70 / 60 rivals) | 204 / 558 / 914 | 16 / 51 / 95 | 11 / 28 / 41 |
| Before, an older build | 512 / 1,349 / 1,802 | 10 / 81 / 222 | 10 / 26 / 44 |
| **Now, with `--rival-live-yields`** | 196 / 491 / 869 | 21 / 60 / 101 | 12 / 27 / 41 |

The Deity army also held the chairs' Science down: without `--rival-live-yields` the
Prince army alone gave them 142 at turn 100.

In Hot Seat our seats vote in the World Congress without seeing the rivals' votes.
`gene_screen` moves a measured seat's vote onto the winning side unless told
`--no-host-join`. On the same 40 maps that decided how the games ended:

| Our wins | Diplomatic | Culture | Religious | Science | Median last turn |
| --- | ---: | ---: | ---: | ---: | ---: |
| Votes moved | 31 | 5 | 4 | 0 | 160 |
| **`--no-host-join`** | 3 | 24 | 10 | 3 | 173 |
| Filmed (19 of 23 games that ended) | 0 | 5 | 10 | 4 | 175 |

**Add `--no-measured-pacts` too (2026-12-25).** Our seats at a Hot Seat table were
never declared friends or allies of each other: not on one turn of seven filmed games
(12-24 and 12-25). Native seats are, most of the game, and a friend cannot declare
war, so the Holy War a neighbour starts to kill our Missionaries on film was all but
missing here. The same 150 tables (7300000+; one Prince Religion, Culture or
Science seat drawn for each of our three chairs):

| Tables won by | Us | Religious | Culture | Science | Mean last turn |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pacts between our seats | 136 | 58 | 43 | 35 | 179 |
| **`--no-measured-pacts`** | 135 | 43 | 49 | 43 | 187 |

**And `--assigned-lanes-stay` (2026-12-25).** A filmed seat plays the victory its
strategy names to the end: `mirrored_board` keeps `adaptive_early_victory.rs` and
`science_leaves_for_culture.rs` off a live board. A native Prince seat assigned Religion
or Science leaves for Culture when that race looks better, so the screen measured
another Religion and another Science seat than the one on film. The same 150 tables
(8100000+, `--no-measured-pacts` in both rows), by the lane the winner was dealt and the
victory it won by:

| Tables | Us | Religion seat, Religious | Religion seat, Culture | Science seat, Science | Science seat, Culture | Culture seat, Culture |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Seats may leave | 132 | 11 | 30 | 22 | 18 | 42 |
| **`--assigned-lanes-stay`** | 123 | 27 | 0 | 41 | 0 | 39 |

Leaving wins no fewer tables; it is the filmed strategies that may not. Of the 35 of
these tables with one seat of each lane, as in the films, ours won 33 with the option:
12 by the Culture seat, 12 by the Science seat, 9 by the Religion seat.

**The option covers Domination too (#10008).** A native Domination seat at peace that
holds no city a major founded leaves conquest at turn 75, at Prince for Culture; a filmed
one leaves at turn 119, for Science (`stalled_conquest_takes_science.rs`). In 240 tables
without the option (540000000+) 56 of the 64 wins by Domination seats were Culture wins.
With it such a seat keeps the live clock and the live lane.

⚠ Still off at Prince: the chairs won none of the 40 games, RHAI 4 of the 23. The war
rates, `JOINS` and the +3 Combat Strength are Deity's at every level.

**Still off: too many wars from rivals who live far away.** Live, a rival opens its
first war on us 3.1 times in 100 turns once one of its cities stands within 7 tiles
of ours, and 1.0 times before that. The chairs do so 4.0 and 1.7 times, and fewer of
them become neighbors (1.2 a game, live 1.7). Each screen row now carries the turn
a chair became one (`rival_contacts`, `near`). Survival is 1.5 standard errors
under live on both map sets, so read a rule's difference between two arms here,
not the level.

**Refitted a third time 2026-12-24: armies of the live size, wars with each other,
city-states taken, and a war rate of 560.** The field killed our seat too often
after turn 100: 17% lived to turn 150, against 48% of 47 live games. Two causes were
found. Wars on us came too often and several at a time. And the chairs had the
technologies of live rivals, but nothing ever retired a soldier, so by turn 80 each
had 40 where a live rival has 28, with old Warriors and Archers among them.

| | Live (47 games) | Before, at 525 (100) | **Now, fresh maps (200)** |
| --- | ---: | ---: | ---: |
| A rival's soldiers / their strength, turn 80 | 28 / 1,081 | 40 / 1,181 | 27 / 1,012 |
| Soldiers in sight within 3 tiles of our cities, per rival at war with us, t60-79 / 80-99 / 100-119 / 120-150 | 1.9 / 2.8 / 2.6 / 2.8 | 4.6 / 4.3 / 4.1 / 3.6 | 3.2 / 2.9 / 2.3 / 2.0 |
| Wars per 100 rival-turns met and at peace, t31-60 / 61-90 / 91-120 / 121-150 | 2.0 / 1.5 / 0.9 / 0.9 | 2.2 / 2.1 / 1.4 / 1.3 | 1.9 / 1.6 / 1.1 / 1.3 |
| Cities we lost per 100 war turns with a rival, t1-59 / 60-119 / 120-150 | 4.4 / 3.5 / 6.0 | 5.2 / 7.2 / 12.5 | 3.6 / 5.5 / 8.5 |
| Turns a met rival is at war with another major, t31-60 / 61-90 / 91-120 / 121-150 | 21% / 36% / 50% / 59% | 0% | 24% / 45% / 66% / 77% |
| City-states we met by turn 40 that a rival holds at turn 100 / 150 | 16% / 33% | 0% / 4% | 8% / 23% |
| Seat alive at turn 100 / 150 | 70% / 48% | 56% / 17% | **79% / 39%** |

The old column is seeds 905652000+ (its armies counted on 30 of them), the new one
905653000+, both to turn 250 with the live seat's genome. The 47 live games are mixed: the 12 with the Diplomatic
victory on, as in both simulated columns, kept 84% / 66% alive and won 8, and the
new column wins 22%.

**It missed one of the three marks set before the games.** Alive at turn 100 was to
be 57% to 77%, and is 79%. Turn 150 (36% to 60%) and the war starts from turn 31 to
150 (within 20% of live, 15% over) passed. So the field is a little gentle to turn 100
and still too hard after it: past turn 60 our seat loses about half again as many
cities per war turn as live, though from turn 80 no more soldiers stand near them.

What did not matter, 100 maps an arm: assault odds of ×2.5, ×1.6 or ×1.0 (×1.6 was
nearest live), a war footing of 30, 15, 10 or 6 turns, and wars between the chairs.
Those wars and the city-states are in because live rivals fight them, not because they
spare our seat: live, a rival at war with us and with others took our cities as often
(2.4 per 100 war turns) as one at war with us alone (2.6).

**A survival result on this field from before this refit was judged against too many
soldiers and too many wars.** A rule that failed there on survival alone may be worth another
test.

**Attacks that start rarely and go on (2026-12-24, after the refit above).** What was still
too hard after turn 60 was how often the chairs struck. A live rival starts an attack on a
city rarely and then keeps at it: a city struck on one turn is struck again on the next two
times in three. `assault_factor` multiplied that rate as well as the rate of a first strike,
so nearly every turn in reach became an assault. Now it touches the first strike alone. Also,
a chair with the live number of soldiers trained no more, even when they were old and weak;
now it trains better ones until it has the live strength too.

| Per rival at war with us | Live (34 games) | Before (200 maps) | **Now, the same maps** |
| --- | ---: | ---: | ---: |
| Blows on our cities per war turn, t1-59 / 60-79 / 80-99 / 100-119 / 120-150 | .31 / .35 / .40 / .45 / .49 | .67 / .83 / .82 / .70 / .66 | .40 / .49 / .39 / .44 / .48 |
| A city struck is struck again next turn, t1-59 / 60-99 / 100-150 | 68% / 65% / 67% | 67% / 73% / 69% | 64% / 59% / 54% |
| Cities we lost per 100 war turns, t1-59 / 60-119 / 120-150 | 4.4 / 3.5 / 6.0 | 4.1 / 5.9 / 8.1 | 2.6 / 3.3 / 6.5 |
| Its army's strength at turn 50 / 60 / 70 | 665 / 839 / 1,003 | 568 / 753 / 901 | 620 / 811 / 964 |
| Wars per 100 rival-turns met and at peace, t31-60 / 61-90 / 91-120 / 121-150 | 2.0 / 1.5 / 0.9 / 0.9 | 1.9 / 1.5 / 1.2 / 1.0 | 2.1 / 1.5 / 1.2 / 1.1 |
| Seat alive at turn 100 / 150 | see below | 78% / 39% | 90% / 62% |

Seeds 905656000-199, to turn 250, with the live seat's genome; the settings were chosen on 40
other maps. All four marks set before the games passed: nearer live than before over all these
rates, cities lost after turn 60 within 35% of live, strength at turns 50 to 70 within 8%, war
starts within 20%.

**Survival was reported, not fitted.** Of the 47 live games 70% and 48% were alive at turns 100
and 150, but most of them were played by older versions of our seat; the 12 with the Diplomatic
victory on, as here, kept 84% and 66%.

**Still off: early losses.** Before turn 60 the chairs take 2.6 cities per 100 war turns, live
rivals 4.4 (14 cities in 34 games). They strike no less often, but 53% of the live blows fell on
cities without walls, against 41% here.


The chairs hold about half as many cities as live rivals from turn 50,
make over half again as much Science and win too late. **Ships account for
too few of their attacks on cities**, still so after the change of 2026-12-26
below. Use this field with care when judging coastal settlements, fleets or
garrisons.

Count each attack by another major on one of our city centers, including
repeat shots. Through turn 100 the 35 live games had 12.9 attacks per game
by land and air combined. The two simulator samples had 25.9 and 31.8. All three
samples used six players, Small Continents and Online speed at Deity.

| Sample | Naval attacks / all attacks through turn 100 | Games with one by turn 100 | Naval attacks / all attacks over the game |
| --- | ---: | ---: | ---: |
| Live RHAI v5, Dec 20–22 | 122 / 574 | 17 / 35 | 434 / 1,226 |
| Religion, Diplomacy off, seeds 87427000–29 | 19 / 796 | 2 / 30 | 19 / 1,187 |
| Science, Diplomacy and Religion off, seeds 87362000–29 | 23 / 978 | 5 / 30 | 44 / 1,665 |

The two simulator samples use different maps and victory settings. Their
counts describe the field and do not estimate the effect of a target.
The full-game totals also depend on when a game ends.

In the measured seat's `chair_tactics`, sum both elements of each
`naval share of city strikes` pair across games before dividing. The first
counts attacks by sea units and the second counts attacks with a known
domain. The keys ending in `through turn 60` and `through turn 100` include
the named turn. Check `city strikes with known domain` for coverage. A unit
created and lost within one turn can leave only its ID in the log. The
older land-unit measures still use their own visibility and war filters.

**Since 2026-12-26 the chairs keep ships and attack with them.** The rows `Ships` and
`Assaults from the sea` of the table above are the fix, on with `rhai-5-live`. 96 maps
(seeds 961000000 to 961000095), the Diplomatic seat as deployed, on `dc2a33eae8`:

| | Live | Before | **Now** |
| --- | ---: | ---: | ---: |
| A ship's share of the attacks on our city centers, through turn 60 / 100 | 19% / 24% | 2% / 2% | 5% / 9% |
| Ships among a rival's fighters, turn 50 / 70 / 100 (live: those our seat saw) | 18% / 28% / 31% | 4% / 5% / 9% | 9% / 15% / 22% |
| Rivals that own no ship, turn 60 / 100 | | 28% / 20% | 5% / 2% |
| Cities our seat lost a game, turns 1-60 / 61-100 | 0.52 / 1.00 | 0.26 / 1.08 | 0.35 / 1.02 |

Our seat won 55 of the 96 with it and 50 without (z +1.0). **Ships still make under half
of the live share of the attacks.** A city that can train no ship trains a soldier, and
nothing makes a chair build on the coast.

**Since 2026-12-26 the chairs settle at the live pace, and the world's eras turn on the live clock.**
A live RHAI v5 rival at Deity holds 8.3 cities at turn 50, 12.2 at turn 100 and
13.5 at turn 150 (46 six-player games, 138 rivals at turn 100). The chairs held
7.8, 9.6 and 10.7. What a citizen makes already matches
(`--rival-live-yields`), so every total ran that much short. And the world's eras
began three or four turns late. The chairs research by what a technology is worth
to them and live RHAI goes deep: on turn 41, when the countdown to the Medieval
era may begin, 78% of live rivals held a Medieval technology or civic and 39% of
the chairs. The World Congress first sits the turn the Medieval era begins, and
the vote for a Diplomatic Victory opens with the Modern era, so both came late
too: live, our seat wins its Diplomatic victories at the Congress of turn 152
(5 of 7 wins), and against the chairs 12 of its 91 wins came then.

The two rows `Cities` and `Eras` of the table above are the fix. Both are on with
`rhai-5-live` at Deity and Online speed among four players or more, with no flag,
and both make the chair pay: the Settler costs its city the Production and a
citizen, and a chair studies every step on its way to the next era.
`rhai-5-live-whole`, 200 maps (seeds 942000000+), one build of `8b76fdd595` with the
two off and on:

| 200 maps, whole games | Live, 46 games | Before | **Now** |
| --- | ---: | ---: | ---: |
| Cities a rival, turn 50 / 100 / 150 | 8.3 / 12.2 / 13.5 | 7.8 / 9.6 / 10.7 | **7.8 / 10.2 / 11.9** |
| Citizens, turn 50 / 100 / 150 | 34 / 90 / 125 | 33 / 78 / 116 | **34 / 77 / 120** |
| Science, turn 50 / 100 / 150 | 51 / 159 / 273 | 47 / 140 / 265 | **48 / 139 / 275** |
| Culture, turn 50 / 100 / 150 | 38 / 151 / 306 | 37 / 129 / 264 | **37 / 128 / 273** |
| Technologies, turn 50 / 100 / 150 | 17.5 / 40.3 / 59.7 | 17.1 / 37.5 / 56.6 | **16.4 / 37.4 / 56.9** |
| Civics, turn 50 / 100 / 150 | 12.5 / 28.6 / 43.2 | 13.0 / 26.2 / 42.6 | **13.1 / 26.4 / 43.2** |
| Wonders, turn 50 / 100 / 150 | 1.1 / 4.5 / 6.4 | 0.1 / 2.2 / 7.2 | **0.1 / 2.0 / 6.6** |
| The Medieval / Renaissance / Industrial / Modern / Atomic era begins (median turn) | 51 / 71 / 91 / 111 / 131 | 54 / 75 / 95 / 116 / 136 | **51 / 71 / 91 / 111 / 131** |
| and as early as the rules allow, in games | 42 of 45 / 40 of 40 / 22 of 34 / 31 of 31 / 21 of 22 | 20 of 200 / 126 of 200 / 168 of 200 / 131 of 198 / 141 of 196 | **190 of 200 / 199 of 200 / 161 of 200 / 190 of 200 / 185 of 197** |
| Medieval era by turn 51 (the first Congress on 52) | 42 of 45 | 20 of 200 | **190 of 200** |
| Modern era by turn 111 (leader vote in the fourth Congress) | 21 of 31 | 9 of 198 | **144 of 200** |
| Our seat wins, of 200 | | 91 | **105** |
| Our wins by turn 133 / on 134 to 153 (the Congress of turn 152) / 154 to 160 / later | 0 / 5 / 1 / 1 of 7 | 0 / 16 / 41 / 34 | **5 / 62 / 5 / 33** |
| Rivals' Science wins | | 95, mean turn 172 | **77, mean turn 169** |
| Our seat alive at turn 100 / 150 | | 176 / 143 | **175 / 128** |

Our seat wins 91 of the 200 before and 105 now: only before on 25 maps and only
now on 39, which chance alone gives one time in twelve. When it wins moves beyond
doubt: 56 of its 105 wins come at the Congress of turn 152, where 12 of 91 did.
200 more games of the commit before the last fixes, played on GitHub's runners,
agree: 7.8, 10.1 and 11.9 cities, the Medieval era on time in 190 of 200, the
Modern era by turn 111 in 135 of 200, and 52 of our seat's 100 wins on turn 152
or 153.

`python3 tools/rhai_rival_size.py --rows FILE` prints the live columns and any
batch played with `--trace`, turn by turn. Rows carry `world_era_turns`, the raw
turn each era after the first began. Whole-game results from before this change
are on another calendar: do not pool them with later ones.

The Industrial era is the one live games are often late for (22 of 34 on time),
so each game draws whether its chairs head for it. Where they do it comes on time
in 96% of games, and where they are left alone in 58%: 80% in all.
The Modern era then comes on time in 95% (live 31 of 31), and by turn 111,
which puts the vote for a leader in the fourth Congress, in 72% (live 21 of
31).

What it does not get right:

- **The chairs are still a city and a half short at turn 100** (10.7 against
  12.2). The map is not the reason: a simulated map holds a mean 1,054 land tiles
  without mountains, and the two live maps our seat saw whole 876 and 1,076. Live
  rivals have the land full by turn 100 and the chairs by turn 150. Two things
  hold a chair. The pace starts one Settler at a time. And a Settler left to the
  chair can stand about: it shelters, changes its site or waits, as our own
  seat's do, and half the chairs had one out for forty turns or more beyond its
  twelfth. Since #10752 the pace walks the Settlers of a chair that is short to
  the nearest open site of its landmasses and founds there, as live RHAI packs
  its cities (of 758 rival cities our seat saw by turn 150, 78% stand four tiles
  from the nearest). A Settler a raider can reach stays the chair's own, which
  knows how to save it: walked without that rule a chair lost 1.1 Settlers a game
  to the barbarians where it loses 0.1. `rhai-5-live-whole`, the same 200 maps
  on #10695's build (`8b76fdd595`) and on this one's (`7d42865e03`), which differ
  by the walk alone:

  | 200 maps, whole games | Live, 46 games | The Settler left to the chair | **Walked by the pace** |
  | --- | ---: | ---: | ---: |
  | Cities a rival, turn 50 / 100 / 150 | 8.3 / 12.2 / 13.5 | 7.8 / 10.2 / 11.9 | **8.3 / 10.7 / 12.6** |
  | Citizens, turn 50 / 100 / 150 | 34 / 90 / 125 | 34 / 77 / 120 | **34 / 79 / 122** |
  | Production, turn 50 / 100 / 150 | 132 / 499 / 821 | 126 / 398 / 797 | **129 / 404 / 811** |
  | Settlers a rival: trained / never founded / lost | | 10.7 / 0.71 / 0.38 | **11.1 / 0.48 / 0.43** |
  | Our seat wins, of 200 | | 105 | **89** |
  | Rivals' Science wins | | 77, mean turn 169 | **96, mean turn 169** |

  Our seat won only without the walk on 42 maps and only with it on 26, which
  chance alone gives one time in twenty: larger rivals are harder to beat. What
  is left: a chair still has a Settler out for over twenty turns once a game, the
  one-at-a-time pace falls behind live from turn 60 to 100, and a tenth of the
  live rivals' cities our seat saw stand off their capital's landmass, where the
  pace sends no Settler.
- **Wonders came late to the chairs and piled up in one; since #10772 they
  come on time.** A live rival holds 1.1 wonders at turn 50 and 4.5 at turn 100,
  a chair held 0.1 and 2.0, and the chair with the most held three fifths of the
  rivals' wonders where the live leader holds 36%. Our seat met no race for a
  wonder before turn 80. Where the chairs follow the live city count they now
  follow the live wonder count too (`rival_wonders::live_wonders_of_six`), and a
  chair leaves a wonder another chair has under way to it. It pays the full
  price. `rhai-5-live-whole`, the same 200 maps on one build with the pace off
  and on:

  | 200 maps, whole games | Live, 46 games | Before | **With the wonder pace** |
  | --- | ---: | ---: | ---: |
  | Wonders a rival, turn 50 / 100 / 150 | 1.1 / 4.5 / 6.4 | 0.1 / 2.0 / 6.7 | **1.0 / 3.9 / 7.8** |
  | The rival with the most holds, of the rivals' wonders at turn 150 | 36% | 64% | **45%** |
  | Production a rival, turn 50 / 100 / 150 | 132 / 499 / 821 | 129 / 404 / 811 | **129 / 401 / 780** |
  | Cities a rival, turn 50 / 100 / 150 | 8.3 / 12.2 / 13.5 | 8.3 / 10.7 / 12.6 | **8.2 / 10.7 / 12.5** |
  | Our seat's wonders, turn 100 / 150 | | 0.3 / 0.7 | **0.2 / 0.5** |
  | Our seat wins, of 200 | | 89 | **77** |
  | Rivals' Science wins | | 96, mean turn 169 | **107, mean turn 167** |
  | Processor seconds a game | | 10.4 | **10.8** |

  Our seat won only without the pace on 38 maps and only with it on 26. By turn
  150 the chairs hold a wonder more than live rivals: the pace stops at the live
  count and a chair's own play builds on. The army's pace may still put a wonder
  aside for a soldier. A review's fix after these games keeps such a wonder its
  chair's: no other chair starts it and the chair goes back to it. That fix is
  not in the table. With it, on the same 200 maps (#10786's games), a rival holds
  1.0 / 4.0 / 8.0 wonders at turn 50 / 100 / 150 and the rival with the most 45%.
- **Faith.** A chair makes 44 Faith a turn at turn 100 where a live rival makes
  84. Its Tourism was a third of live (29 a turn at turn 100 against 79) until
  #10744, and with `--rival-live-yields` is now 63 (`docs/GENE_SCREEN.md`,
  "RHAI's Culture race").
- **Larger chairs launch sooner, and the profile's price for a space project
  rose with them.** With the Settler pace alone the rivals' Science wins came at
  a mean turn 168.6, and with the walk and the wonder pace at 167, where the
  profile's pass mark is 169 to 179 and live rivals win at 174.
  `rhai-5-live-whole` therefore passes `--rival-victory-pace 700` since #10793
  (480 before, and 620 for an hour in #10786). The same 200 maps at each price:

  | 200 maps, whole games | Live | 480 | 620 | **700** |
  | --- | ---: | ---: | ---: | ---: |
  | Rivals' Science wins, mean turn | 174 (29 games) | 167.2 (107) | 170.5 (84) | **173.1 (75)** |
  | Rivals' Diplomatic wins, of 200 games | | 14 | 15 | **16** |
  | Our seat wins, of 200 | | 77 | 97 | **104** |

  Our seat won only at 620 on 3 maps and only at 700 on 10. A hundred points
  of price move the mean by about three turns here, where they moved it five
  when the pace was first fitted: a launch that comes later is more often a game
  our seat has won first, and then it leaves the mean. These games were
  played before the rivals drew the live Tourism and before the profile's seat
  played as a live seat (#10744).
- **Each rival pays its own price for each space project, and the middle one is
  280** (2026-12-27, `src/game/rival_space_prices.rs`). The 174 above was the
  wrong mark: against RHAI v5.222 the ladder holds ten Science wins of a rival at
  six players, at a mean turn 166, and twelve against RHAI v3.2.8 at turn 177. And
  a fit to the mean win hid how late every launch was. Now the profile is held to
  the median turn of the first rival at each stage (games that end first counted
  as unfinished), in 39 live six-player Deity games against v5.222:

  | First rival, median turn | Live (95%) | 700 for all | **280 in the middle** | 220 |
  | --- | ---: | ---: | ---: | ---: |
  | Satellite | 121 (116-129) | 134 | **128** | 126 |
  | Moon | 130 (124-136) | 148 | **137** | 134 |
  | Mars | 146 (138-151) | 160 | **146** | 142 |
  | Exoplanet ship | 155 (148-161) | 172 | **156** | 152 |
  | Science win | 177 (165-197) | 184 | **167** | 166 |
  | Ship gone by turn 150 | 32% | 4% | **30%** | 45% |
  | Won by turn 150 / 160 / 170 | 7 / 19 / 40% | 1 / 3 / 17% | **5 / 25 / 62%** | 11 / 30 / 65% |
  | Our seat wins | | 59% | **48%** | 53% |

  The columns 700 and 280 are the same 300 maps (984000000+), played after the
  price was chosen on 150 others, where 220, 280, 350 and 450 were tried; the 220
  column is those 150, on which 280 won 57% and 700 won 64%. To turn 100 the games
  are the same games. A chair's prices for two projects have nothing to do with
  each other, as live: a rival quick from satellite to Moon is not the quicker from
  Mars to the ship (correlation .16). A laser station costs twice the middle
  price, and half of the ships then arrive within 12 or 13 turns, live 14. What is
  left: the satellite and the Moon still come 7 turns late, and a lower price moves
  the satellite by two turns at most, so something else holds it.

### `--rival-mod rhai-5-sieges`: rivals that take cities as at the ten-player table

**Use this field for a rule about an army, walls or losing cities at the table of
Series 4 and 5** (2026-12-30: ten players, a Large Pangaea, Online, BBG, five of
our seats against five of RHAI's). `rhai-5-live` was fitted on six-player games. In
200 seats of ours from the logged ten-player Hot Seat games we lost cities at two
to three times its rate. `rhai-5-sieges` is `rhai-5-live` with four factors raised
until the losses agreed (`RHAI_SIEGE_RATES` in `src/host_tactics.rs`): an assault
starts five times as often, a unit in one strikes 1.6 times as often, soldiers close
in 1.7 times as often, and a chair at war keeps twice the share of siege guns.

| For each 100 turns a seat was at war | Turns 1-99 | 100-129 | 130 on |
| --- | ---: | ---: | ---: |
| Cities lost: logged | 3.4 | 3.3 | 3.9 |
| `rhai-5-live` | 1.2 | 2.1 | 2.4 |
| **`rhai-5-sieges`** | **3.3** | **3.4** | **5.5** |
| Sieges begun: logged | 6.4 | 7.2 | 9.2 |
| `rhai-5-live` | 3.8 | 4.5 | 5.0 |
| **`rhai-5-sieges`** | **6.3** | **6.4** | **7.9** |

What still differs: a simulated seat is at war about twice as much before turn 100
(0.56 of its turns, logged 0.29), so it loses more cities in a whole game, and from
turn 130 a war costs it more than live. Our seats win half as often as on
`rhai-5-live` (5% of seats against 10%), so never compare a rate of wins between the
two. It takes the flags of `rhai-5-live`.

### `--rival-mod rhai-5-moods`: rivals whose wars follow what they think of us

**Use this field for a rule about friendship, delegations or deterrence, not for
early defence** (2026-12-23). Its first war comes too late; `rhai-5-live` times
that better. In the two fields above a denouncement moves a rival's war odds by
x1.27, no rival ever denounces our seat, and friendships are dealt by turn
whatever our seat does. `rhai-5-moods` is `rhai-5-live` with those three
replaced. It takes the same flags, but `--rival-war-pace 100`: 100 is the live
rate here.

| Part | Set from (six-player RHAI v5 games of 2026-12-20..22) |
| --- | --- |
| Opinion: a drawn part, plus Delegation +3, Embassy +5, Open Borders +3, friendship +8 | the live opinion by turns since contact; its shape at contact from 227 contacts |
| Contact: 31% to turn 30, then 69%, leave our seat time for a Delegation and an ask (`WINDOW`) | our Delegation stood within three turns of 17 of 54 contacts, then 119 of 173 |
| States: Neutral, Friendly, Unfriendly, Denounced, friend (`next_mood`) | the live chance per turn of each change, by opinion |
| Answer to our friendship ask, by state and turn (`accepts`) | 170 answers; no Neutral rival said yes before turn 46 (0 of 20) |
| War odds: a denouncer x2.2 an Unfriendly rival, a friend none (`turn_chance`) | 116 first declarations in 10,214 rival-turns, Emperor to Deity |
| Joint wars: Unfriendly 10.7%, Denounced 17%, a friend never (`joins`) | rivals that declared on the turn another did |

Each rival writes its state where the live bridge does
(`Player::observed_diplomatic_state`), and the seat's planning view carries it.
The friendship, delegation, garrison and wall rules that wait for that reading
run here; on every other simulated board they are idle.

Deity, 6p Continents, the live seat's genome, 100 fresh maps (seeds 906200000+)
an arm, against 34 live Deity games, 27 of which the fit used:

| | Live | `rhai-5-live` | `rhai-5-moods` |
| --- | ---: | ---: | ---: |
| Wars per 100 rival-turns met and at peace, t1-30 / 31-60 / 61-100 | 2.0 / 2.2 / 1.4 | 14.5 / 3.6 / 2.3 | 1.9 / 1.9 / 1.2 |
| Denounced over Unfriendly, to turn 100 (95% range) | 2.2 (1.3-3.8) | none denounce | 1.7 (1.2-2.5) |
| Wars opened by a declared friend, to turn 100 | 0 of 233 | 0 | 2 of 3,534 |
| Wars on our seat by turn 100 | 1.97 | 2.39 | 1.57 |
| Median first war | t47 | t44 | t64 |
| Cities lost by turn 100 | 1.85 | 1.53 | 1.54 |
| Seat alive at turn 100 | 67% | 69% | 73% |
| Eliminated in the end | 59% | 78% | 63% |

Against only the live games held back from the fit:

| | Live Deity (7) | Live Emperor+ (16) | `rhai-5-live` | `rhai-5-moods` |
| --- | ---: | ---: | ---: | ---: |
| At war by turn 45 | 71% | 56% | 53% | 20% |
| At war by turn 60 | 86% | 75% | 63% | 45% |
| Median first war | t36 | t41 | t44 | t64 |
| Wars on our seat by turn 100 | 2.29 | 1.81 | 2.39 | 1.57 |
| Cities lost by turn 100 | 2.29 | 1.69 | 1.53 | 1.54 |

The seven Deity games are among the 16. The first three rows put `rhai-5-moods`
outside the 95% range of both live groups, and `rhai-5-live` inside it; the last
two rows separate neither field from live.

`friendship-asks-the-neutral` on and off, the same 40 maps: friends within three
turns of 37 of 151 contacts and 7 of 142 (25% and 5%). Live with it on: 14 of 72
(19%); off: 4% in the games fitted, 11% in those held back.

Still off:

- The first war comes 17 turns late against all 34 games and 24 to 28 against
  those held back, and there are fewer by turn 100. Our seat meets about half as
  many rivals before turn 30 as it does live, and more of them befriend it.
- Too many friends: 22% of rival-turns in t31-60 and 37% in t61-100. The live
  games where our seat asks Neutral rivals had 4% and 20% (18 games).
- The chairs stand closer when they declare: 5 or more fighters in sight of one
  of our cities at 41% of starts, live 13%. RHAI's gathering for ten turns near
  one city is not modelled; the soldiers a chair has near us stand for it.
- No Gold gifts, first impressions by leader, agendas or grievances. A drawn
  opinion stands for them, so conduct that angers RHAI does not anger a chair.
- Whether RHAI itself would answer a new rule this way is not shown here. Only a
  live game shows that.

### `--rival-mod rhai-5-table`: the pacts and wars of the ten-player films

**Use this field for a rule about friendship, alliances or opinion at a table of
ten** (2027-01-01), with the Series 5 recipe and `--rival-war-pace 100`.
`rhai-5-sieges`, the field of the other ten-player tests, deals friendships by turn
whatever our seats do, signs almost no alliance and never denounces after turn 100.
`rhai-5-moods` was counted in six-player games against older builds. This field is
`rhai-5-sieges` with the moods of `rhai-5-moods`, every chance in them counted again
in the 18 filmed Series 5 games of 2026-12-28 to 2027-01-01 (`TableFit`: 90 seats of
ours, five RHAI 5.227 a game, Emperor, Online speed).

| Share of a RHAI rival's turns toward our seat, percent, and its chance of war a turn | t1-30, film / field | t31-60 | t61-100 | t101+ |
| --- | ---: | ---: | ---: | ---: |
| Neutral | 29 / 37 | 18 / 22 | 8 / 10 | 5 / 7 |
| Friendly | 0 / 1 | 2 / 1 | 3 / 2 | 7 / 2 |
| Unfriendly | 64 / 49 | 49 / 43 | 31 / 31 | 22 / 24 |
| Denounced | 4 / 4 | 9 / 14 | 21 / 21 | 30 / 25 |
| Declared friend | 3 / 10 | 22 / 20 | 21 / 20 | 22 / 28 |
| Ally | 0 / 0 | 0 / 0 | 16 / 17 | 14 / 14 |
| Its wars on one seat of ours | 0.14 / 0.12 | 0.73 / 0.79 | 1.60 / 1.84 | 2.86 / 2.38 |
| War a turn from Unfriendly | 1.1 / 0.5 | 1.7 / 1.4 | 1.3 / 1.7 | 2.1 / 2.6 |
| War a turn from Denounced | 6.5 / 4.2 | 3.4 / 2.6 | 3.2 / 3.0 | 3.8 / 3.3 |
| War a turn from a friend or an ally | 0 / 0 | 0.2 / 0.1 | 0.2 / 0.1 | 0.2 / 0.2 |

48 maps (seeds 7597200 to 7597247, 240 seats), 5.1 wars a seat against 5.3 on film; a
CIVVIS seat won 46% of the games, 8 of 17 in the series. The film's column is what the
field was counted from, so this shows that the parts fit together, not that they
foretell the next game.

What it takes over from the films:

- The answers of RHAI: a Friendly rival signs a friendship 78% of the time, a Neutral
  one 20% (43% if it fights another person), one that just made peace with us 80%, and
  a friend signs an alliance 78%. After a no the asks of the next 5 turns (Friendly) or
  10 go unheard, as the live bridge holds them back.
- A friendship that lapsed protects nobody: the rival is as warm as its opinion then.
- With `--no-measured-pacts` the seats know that no ask reaches another person
  (`AdvancedAi::set_unheard_friendships`).

What it leaves out: RHAI's dislike of another late government (up to -129 points from
turn 108 on), agendas, grievances, and gifts. The late wars stand for them
(`TableFit::late_wars`).

### `--rival-lanes` and `--rival-no-era-boosts`: rivals that also win on Culture

**Use this field to test victory timing and rival openings** (2026-12-23).

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-pace --rival-host-tactics --rival-mod rhai-5 --rival-war-pace 1500 \
  --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 \
  --rival-rung -1 --rival-no-era-boosts \
  --rival-lanes culture:40,science:50,own-choice:10
```

**No rival gets free boosts any more** (2026-12-23). Until then the engine gave
every AI above Prince 1 to 4 free Eurekas and as many Inspirations at each new
era. That is a base game rule that both expansions remove. The rows are gone
from `data/difficulties.json` and `data/cheat_scale.json`, so every field below
plays as if `--rival-no-era-boosts` were given: the switch is still there and has
nothing left to take away. **A King or higher result from an older build that did
not pass it is not comparable with a newer one**, in any field: `oldguard`,
`rhai-5`, `rhai-5-live`, `rhai-5-moods` or all seats alike. That covers the
`oldguard` and `rhai-5` columns below and the tables above. Prince games are the
same as before.

**Keep passing the flag with `--handicap rivals`.** A file records the flag, not
the data it was played on. So a new file without it would merge with an old file
whose rivals had the boosts, and is refused beside an old file played with the
flag, which it matches.

Live RHAI v5 wins about as often on Culture as on Science. The fields above win
on Science nine times in ten, for two reasons:

- **Few chairs try.** About one chair in ten draws Culture (`LIVE_IMMORTAL_LANES`,
  fitted before RHAI v5). `--rival-lanes` states the mix. It needs `--rivals
  firaxis-faithful` and refuses a victory the lobby has closed.
- **The bar was too high.** The free boosts fell on techs and civics of any era,
  and an Inspiration credits 40% of its civic's cost to the Culture that home
  tourists are counted from. The chairs held two to three times the live rivals'
  home tourists for the Culture they earned, and a Culture victory has to pass the
  largest of those. They are the base game's
  `HIGH_DIFFICULTY_FREE_{TECH,CIVIC}_BOOSTS`, and the expansions delete both
  attachments (`DLC/Expansion2/Data/Expansion1_Leaders.xml:136`). RHAI does not
  restore them.

**Check the first turn.** The row's `rival_target` records the draw. Compare
it with `victory_portfolio.trace[0].primary` to see what the chair actually
played. A Culture draw from `--rival-lanes` now skips the automatic Deity
switch to Science. The measured player, `own-choice` and fields without
`--rival-lanes` keep their ordinary decisions. A rival can still change
course in response to the board.

**Earlier calibration (#8684).** In the 60 fresh games below, 39 Deity
rivals drew Culture. All 39 opened on Science. On Emperor and Immortal all
74 Culture draws opened on Culture. Those two difficulties accounted for
all 20 Culture wins among the 35 Culture or Science finishes with our seat
alive. On Deity all 20 games ended in Science, six with our seat alive.
Use the earlier build to reproduce these historical comparisons. Check
the finish mix by difficulty when using a newer build.

On the same 48 maps the rivals won on Culture 5 times with neither switch, 8
without the boosts, 13 with the lanes (45:45:10) and 18 with both.
`--rival-rung -1` then sets the date: without it both victories come about ten
turns early.

Six players, a Religion seat on the live rule list, Emperor, Immortal and Deity
in equal parts, against live Emperor+ games of 12-15..22. Rival wins are counted
while our seat lives, since a live game ends with it:

| | Live, all (81 games) | Live, not fitted to (32) | `oldguard` (60) | `rhai-5` (150) | This field, tuned maps (60) | This field, fresh maps (60) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rival win turn, quartiles | 149 / 160 / 175 | 154 / 166 / 176 | 194 / 206 / 224 | 144 / 155 / 168 | 153 / 163 / 182 | 154 / 162 / 175 |
| Culture among Culture and Science wins | 14 of 28 | 4 of 8 | 0 of 9 | 12 of 77 | 17 of 38 | 20 of 35 |
| Rivals' mean Science at turn 100 | 129 | 127 | 87 | 159 | 122 | 121 |
| Rivals' mean Culture at turn 100 | 129 | 121 | 91 | 148 | 133 | 129 |
| Most home tourists at turn 150 | 328 | 320 | 237 | 373 | 287 | 267 |
| Most techs at turn 150 | 66 | 67 | 53 | 68 | 63 | 62 |
| Our seat wins | 4 (5%) | 2 (6%) | 46 (77%) | 0 | 0 | 0 |
| Our seat eliminated | 57% | 66% | 7% | 48% | 37% | 42% |

Tuned on seeds 77100000+ and 84100000+, confirmed on 84200000+. "Not fitted to"
is the live games of 12-22 and of before 12-20: the targets were set on those of
12-20..21, but the later ones had been looked at when the rung was picked, so the
fresh maps are the stricter test.

**What it is not for.**

- **Survival, armies and wars.** Our seat dies too late: 9% of seats are gone by
  turn 125, live 37%. Use `rhai-5-live` with the same two switches and no
  `--rival-rung`: 47% gone by turn 125, rivals winning at 155 / 164 / 174, on
  Culture 30 times in 93. The war pace of 1500 also opens too many wars on a
  Deity seat before turn 60 (1.35 a game, live 0.88); 500 leaves the rivals' win
  turns where they are, but then only 22% of seats are eliminated.
- **The Statue of Liberty, and Diplomatic win rates,** unless you add
  `--rival-statue 70:90-138`, or `100:89-116` at Deity with the Diplomatic
  victory on (next section). Without it a faithful chair never
  builds the Statue (`rivals_leave_the_statue`, fitted to the Firaxis AI). Live
  RHAI finished it in 21 of 37 Immortal and Deity games.
- **How rivals answer our diplomacy.** The chairs play our strategy, not RHAI's.
- **Win rates on a Religion seat.** It won 0 of 120 here and 1 of 30 live, so a
  win count cannot tell two rules apart.

The other two lanes, 48 games each with every victory on: a Science seat won 11,
all Diplomatic (live 2 of 17, both Diplomatic; 2 of 48 on `rhai-5-live` with the
two switches), and a Diplomatic seat 8. To compare two rules, score our techs as a
share of the leading rival's at turn 125, 0 for a seat already eliminated: 100
paired maps show a 5-point difference four times in five. Wins need about 600.

The chairs also hold about eight cities at turn 125 where live rivals hold
thirteen. Like the other fields but `rhai-5-live`, this one plays the defaults of
the day, so check the turns again after a publication moves many of them.

Neither switch changes a game that does not name it: 6 games on a build of the
base commit gave the same 36 rows. The standing tournament passes neither, and
its Prince games never granted era boosts.

#### `--rival-statue`: rivals that also build the Statue of Liberty

**Add this to test anything about the Statue or a Diplomatic victory**
(2026-12-23).

```
  --rival-statue 70:90-138
```

In 70% of games the chairs may build the Statue from a turn drawn evenly from 90
to 138. In the rest they leave it to our seat, as they do without the flag. The
turn is the same for every chair of a game. From then on each chair decides for
itself, and the first of them finishes about 9 turns later (quartiles 7 and 13).
The setting is `PCT:FROM-TO`, works with `--rivals firaxis-faithful` or
`oldguard` under `--handicap rivals`, and leaves the chairs' answers to Aid
Requests alone.

A chair that is free from the start finishes far too early (median t101 in 20
games), because it plays our own Statue rules. The drawn turn is what sets the
date.

Share of games in which a rival has finished it. A game stops counting when it
ends, when our seat is eliminated or when our seat finishes the Statue first.
Six players, Immortal and Deity, games that reach turn 100:

| By turn | Live RHAI v5 (42 games) | `70:90-138` (160 maps) | `85:90-138` (160 maps) |
| --- | ---: | ---: | ---: |
| 110 | 10% | 15% | 17% |
| 120 | 24% | 30% | 35% |
| 130 | 46% | 44% | 53% |
| 140 | 64% | 66% | 79% |
| 150 | 70% | 76% | 90% |

**The 70 has not been checked on games it was not fitted to.** `85:90-138` was
fitted first, to 22 live games of 12-20, and tested on the 20 others (12-16, 12-21
and 12-22). It was inside their 95% range at turns 120, 130 and 140 and outside at
150: 90% against a live 50%, whose range ends at 84%. The share was then refitted
to all 42 games. The draw is one number per seed, so a lower share is a subset of
the same games, and both columns come from one set of 160. The live column is good to about 17 points either way at turn 130.
Compare it with new live games before you lean on the share.

**With the Diplomatic victory on at Deity, use `100:89-116`** (2026-12-24). The 42
games above mix games with that victory on and off, and RHAI v5 goes for the
Statue much earlier when it is on:

| RHAI v5, live | Games | Statue finished by a rival |
| --- | ---: | --- |
| Deity, every victory on | 10 | all 10, turns 98 to 125, median 107 |
| Immortal, every victory on | 6 | 3, turns 125 to 137; the other three ended by turn 121 |

Our seat finished it in none of them. With `100:89-116` on `rhai-5-live` chairs a
rival finished it in all of 30 simulated games, turns 98 to 124, median 111. Both
ends were fitted to those ten games, so check them against new ones.

- **Fitted at Immortal and Deity only.** Live RHAI is later at lower levels: the
  median finish is t134 at Emperor (9 of 14 games), t157 at King (9 of 12) and
  t177 at Prince (8 of 11). The same setting there builds it too early.
- **Not for the stock AI.** No rival built it in 73 live Deity games against the
  Firaxis AI. Leave the flag off with `oldguard` unless you mean RHAI.
- **Fitted on the RHAI-lanes field above.** The first chair has both the Harbor
  and Civil Engineering at a median turn 84, before most draws, so the draw sets
  the date. In a field with weaker chairs, print `statue_built_turn` on the
  `rival` rows and check the dates again.
- **A Statue that lands on the turn that ends the game** leaves
  `statue_built_turn` empty. Read `statue_of_liberty` (`ours` or `rival`) as well.

#### The Mahabodhi Temple: the chairs race for it at the live pace, with no flag

**Add nothing to test a rule about the Mahabodhi Temple** (2026-12-26). The wonder
is two of the twenty Diplomatic points and our seat has to race for it. The
chairs of `rhai-5-live-whole` build it when live RHAI does, on their own.

Share of games in which a rival has finished it. Our own build and the end of
the game leave the count without being a finish:

| By turn | Live RHAI, Deity (14 offers) | Simulated (200 games) | Simulated, our seat founded a religion (41) |
| --- | ---: | ---: | ---: |
| 80 | 0% | 15% | 19% |
| 90 | 14% | 26% | 26% |
| 100 | 14% | 39% | 41% |
| 110 | 51% | 47% | 49% |
| 120 | 63% | 61% | 71% |
| 130 | 63% | 70% | 71% |

- **Live:** six-player Deity games against RHAI v5 and the RHAI of early
  December. The wonder was offered to our seat in 14. We built it in 6 (turns 85
  to 122), a rival finished it first in 7 (turns 82, 82, 101, 106, 106, 116 and
  173), and one offer was open when the log ended.
- **Simulated:** 200 whole games on the profile, main of 2026-12-26 11:00 PST,
  seeds 942000000 to 199, the live rule list. A rival built it in 167 (median
  turn 107, quartiles 88 and 125), our seat in 17 (median turn 78), nobody in
  16. Where our seat founded a religion it won 17 of 40 races. Live it won 6 of 13.
- **The two curves do not differ by more than chance** (log-rank: the simulated
  rivals are 1.2 standard errors sooner, 1.3 where our seat founded). Fourteen
  offers hold the live curve to about fifteen points.
- **The live curve starts late.** A log sees the race only from the turn our seat
  may build the wonder (median turn 87). A rival that finished before then never
  shows as an offer. So some of what the simulated rivals have by turn 100 is
  hidden live, and the gap there says little.

`python3 tools/mahabodhi_race.py --rows FILE` prints this table for any batch
and says whether its rivals are sooner or later than live. The rows carry
`mahabodhi_temple` (`ours`, `rival` or `minor`: who built it) and
`mahabodhi_built_turn` (the same on every row of a game).

⚠ **Ask the real board, never a seat's view.** A view hides a wonder in a city
the seat has not seen, so `Game::wonder_built` called from inside a rule says
"unbuilt" of a wonder a far rival holds. On 2026-12-26 "the simulated rivals
leave the Mahabodhi alone until turn 130" was read that way, a race flag
(`--rival-mahabodhi`) was built to give them the live pace, and its first games
showed rivals with the wonder by turn 100 in 62% of games. The flag was dropped.
A paired test of a Mahabodhi rule on this profile already has the race in it.

#### `--rival-contests-diplomacy`: rivals that fight a Diplomatic win

**Add this to test anything about a Diplomatic victory against the CIVVIS
opponents** (2026-12-23). Since #9035 the live opponents do three things, and
with the flag the chairs do them too:

- **World Leader.** Every chair behind the leader votes to take two points from
  it, in every session, with 2 votes to turn 120 (Online), 4 to turn 140 and 7
  after. Live, five rivals cast 10, 19 and 37 votes at t111, t131 and t151.
- **The Statue of Liberty.** Once another major holds eight points, and more
  than the chair does, the chair may build it.
- **Aid Requests.** From twelve points it answers every one.

On 48 paired Russia maps (Deity, Religion target, every victory on) our seat won
28 games without the flag, all Diplomatic, and 3 with it, all Religious. A rival
held the Statue in 47 of the 48.

**Its limits.** The votes are fitted to one live Deity game
(`civvis-20261224T030320Z`). That seat reached 19 points and lost to a rival's
launch at t155; the simulated one ends on 13 at the median, so the field may be
harsher than the live one. Read the flag again when more games are in.

#### `--seat-cheat-level N`: our seat with bonuses of its own

**Add `--seat-cheat-level 4` to a Deity field to play our seat with the bonuses
its rivals get** (2026-12-24). It takes a place on this page's scale, 1 to 6, and
pays every measured seat that level's yields, starting units, Combat Strength and
experience, as `--cheat-level` does in the real game. The rivals and their
calibration do not change, so the same seeds without the flag are the other half
of a paired test. It needs `--handicap rivals`, and the header records it.

Use it to ask how much of a result is the rivals' bonuses and how much is our
play. `--handicap all` cannot answer that: the calibrated rivals need a seat
outside the handicap, so `rhai-5-live` refuses it.

#### `--rival-apostle-attacks HEALTHY:HURT`: rivals that fight our preachers as live ones do

**Add `--rival-apostle-attacks 50:100` to test anything about a Religion seat's
Missionaries and Apostles** (2026-12-24). The two numbers are the share of its
chances, in percent, a rival Apostle or Inquisitor takes to attack a religious
unit of our seat: one with 70 or more hit points, then a hurt one. Without the
flag a chair takes every chance, which is more often than live rivals do against
a healthy unit.

It was fitted to 11 live Deity games of a Russia seat aiming at Religion
(2026-12-23 and 24), from turn 70 on. Each row is one of our Missionaries or
Apostles that ended its turn with a rival Apostle or Inquisitor within five tiles:

| | attacked, live | attacked, `50:100` | killed, live | killed, `50:100` |
|---|---|---|---|---|
| healthy, rival adjacent | 12% | 14% | 0.8% | 1.4% |
| healthy, none adjacent | 1.7% | 2.3% | 0.3% | 0.2% |
| hurt, any | 10% | 25% | 6.2% | 6.1% |

At `50:75` a hurt unit is killed in 4.2% of its turns.

**Its limits.** The hurt share is fitted to deaths, not to attacks: a chair still
attacks hurt units more often than a live rival does, mostly from two or more
tiles away, and kills with fewer of the attacks. The live hurt row is 679 turns.
The flag sets how often a rival fights, not where it walks, and changes nothing
between two rivals. Read it again when the live opponents change.

#### A second check for the size of Deity rival economies

The field above still gives rivals too few cities after #8813. To check
whether a conclusion about the economy holds against larger empires, run
the same maps again with these rival options. Omit `--rival-pace`, lower
the yield bonus one more level and draw one Culture rival on average.

```
gene_screen --rivals firaxis-faithful --handicap rivals --rival-chairs 5 \
  --rival-host-tactics --rival-mod rhai-5 --rival-war-pace 1500 \
  --rival-late-science 75 --rival-space-floor 62 --rival-victory-pace 175 \
  --rival-rung -2 --rival-no-era-boosts \
  --rival-lanes culture:20,science:70,own-choice:10
```

At `601bb87877` I checked the combination on 120 initial maps, then kept
it fixed for 120 separate maps. Each row below uses 60 of the separate maps
and compares the field above with this second check. The reference is 35
Online Deity games against RHAI v5 from December 20–22, 2026.

| Target | Mean rival cities at 100 | Economy error | Rival finish turn | Culture finishes | CPU time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Live, known rivals | 12.46 | — | 158 | 4/11 | — |
| Science | 6.79 → 9.51 | 23.77% → 7.62% | 146.5 → 154 | 26/38 → 20/38 | +9.9% |
| Religion | 6.73 → 9.61 | 24.61% → 7.82% | 152 → 151 | 23/39 → 20/36 | +8.9% |

For cities, population, Production, Science and Culture, average living
rivals within each game, then average games. Economy error is the mean of
the ten absolute percentage differences from the live means at turns 50 and
100. The live side had known rivals in 33 and 24 games respectively. The
simulation sees every living opponent. CPU deltas are geometric means of
paired ratios on a shared machine.

Finish dates are medians for rival wins while CIVVIS was alive. The
aggregate date hides early Culture wins. Their medians in the second field
were 130 and 135.5, versus 148.5 in just four live games. CIVVIS won no
games in either field here. Use this comparison for economy sensitivity.
Keep `rhai-5-live` for survival.

To reproduce the separate maps, use 30 games per block, the Continents
script on a Small map (74 × 46), six players, nine city-states, Online,
Deity, a 250-turn limit and `--deployment-genome --trace`. Read each
`--live-genome` from the named run's `summary.json`. Set `--target-mix`
to the indicated target. Use the `trace` snapshots on the `rival` rows for
the economy and the single measured `game` row for each result.

| Target | Run | Start seeds | Victories |
| --- | --- | --- | --- |
| `science` | `civvis-t12-20261220T151253Z` | 88545000, 88547000 | `domination,science,culture,score` |
| `religion` | `civvis-t12-20261222T154244Z` | 88546000, 88548000 | `domination,science,culture,religious,score` |
