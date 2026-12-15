# The scale of cheating, 0 to 6

Civilization VI makes its own AI harder by handing it bonuses, not by making
it play better. The scale of cheating counts those bonuses in the game's own
steps over Prince, where it hands the AI nothing: King is 1 and Deity is 4.

Operator, 2026-12-08: "add a lv 5 and lv 6 on the cheat scale (so what a lv 9
ai and a lv 10 ai would cheat at). make sure we can model firaxis ai cheating
in civvis. we should be able to add this capability to any of the ais."

So the scale runs two steps past Deity, and any AI can be put anywhere on it:
a CIVVIS strategy, the simulator's stand-in for the Firaxis AI, a person's
seat, and in the real game a CIVVIS seat or a row Civ VI's own AI plays.

## What each level hands an AI

| Level | Name | Science, Culture, Faith | Production, Gold | Unit XP | Combat Strength | Free Eurekas and Inspirations each era | Extra Warriors | Builders | Extra Settlers |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | Lv 4 Prince | none | none | none | 0 | 0 | 0 | 0 | 0 |
| 1 | Lv 5 King | +8% | +20% | +10% | 0 | 1 | 1 | 1 | 0 |
| 2 | Lv 6 Emperor | +16% | +40% | +20% | +1 | 2 | 2 | 1 | 1 |
| 3 | Lv 7 Immortal | +24% | +60% | +30% | +2 | 3 | 3 | 2 | 1 |
| 4 | Lv 8 Deity | +32% | +80% | +40% | +4 | 4 | 4 | 2 | 2 |
| 5 | Lv 9 | +40% | +100% | +50% | +5 | 5 | 5 | 3 | 2 |
| 6 | Lv 10 | +48% | +120% | +60% | +6 | 6 | 6 | 3 | 3 |

Levels 0 to 4 are the game's own rungs, audited row by row against the
shipped database ([FIDELITY.md](FIDELITY.md), "The difficulty ladder, table by
table"). Food is never handicapped.

Levels 5 and 6 are not in the game: it ships no difficulty past Deity. They
are the same shipped amounts carried one and two steps on:

- The yields, XP and era boosts are `LinearScaleFromDefaultHandicap` in the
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
units, era boosts), whatever the game's difficulty gives the other seats and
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

The real-game side is covered by offline tests of the modifier amounts and
the script's logic. Neither flag's effect has yet been measured in a live
game, so check the harness's read-back line and an early yield or combat
preview before relying on a Lv 9 or Lv 10 table.

## On the site

The Elo table's Scale of Cheating column shows a row's level in stars, a
star a step (operator 2026-12-10: "lets use stars to denote cheat level"):
none at Prince, ★★★★ at Deity. Lv 9 (★★★★★) and Lv 10 (★★★★★★) each keep a
row above Mods. Neither is rated yet: no game has been played against them.

## AI mods on the scale

An AI mod that changes only how the rivals think keeps the game's own difficulty
step (`0` at Prince to `4` at Deity). An AI mod that adds AI-only discounts,
yields, free units or combat mechanics of its own carries those extra steps in
`elo_page.MOD_CHEAT_LEVELS`, so a mod that cheats even at Prince stands under
**Cheating** rather than **Non-cheating** on the scoreboard.

### RHAI v5.222 Beta (`rhai-5`)

Audited against the pinned Workshop files (`RHAI_V5_Beta.modinfo`, default
single-player Gathering Storm settings from `core/GameSetup/RH_Parameter_Setup.sql`:
`RH_AI_CONFIG_MP_COMPAT=0`, `RH_AI_CONFIG_LATE_STRATEGICS=1`,
`RH_AI_CONFIG_SIEGE_MOVE_SHOOT=1`; default-off difficulty modes such as
`RH_AI_CONFIG_STARTING_UNITS=0` remain inactive, and stripped SQL blocks such as
`RH_FreeAntiAir_Strip.sql` and impossible valuation-dummy `RequirementSets` such
as `RH_POLV_AUX_REQ_S` are excluded):

| Difficulty | Vanilla step | Assigned cheat level | Stars | Audited RHAI v5 AI-only bonuses on top of Firaxis |
| --- | ---: | ---: | --- | --- |
| Lv 4 Prince | 0 | 1 | ★ | Always-on mod base (+1 step): `RH_m023.lua` unit gold discounts (50% cost on first 2 Settlers, 65% after; 65–80% Builders; 30% off all bought units Medieval–Industrial and 50% off Modern+, stacking with 94–97% off AA/SAM and 90–95% off Nuclear Subs, plus anytime Faith-buying of Settlers/Builders without Monumentality); -1 to -4 unit maintenance; 45% permanent gold / 35% resource upgrade discount plus +50%/+50% with military production cards; ~25–40% Corps/Army production discounts and +30–100% Aqueduct/Spaceport/Canal/Nuclear production; +1 extra Amenity per Luxury; free per-city strategic resources; Siege Move-and-Shoot (`MODIFIER_PLAYER_UNIT_ADJUST_MOVE_AND_ATTACK`); +1–3 spy op levels, +2 spy escape and +1 permanent Diplomatic Visibility (+3 Combat Strength); free permanent Rationalism at Ideology; auto-themed museums/wonders; +10 captured-city Loyalty; 0%-interest credit-buying of Encampment/Barracks/Armory (`RH_m019.lua`); free Settler on Monumentality |
| Lv 5 King | 1 | 2 | ★★ | Base mod cheats (+1 step) plus +8% Tourism (`HIGH_DIFFICULTY_SLIGHT_TOURISM`) and Classical +2 Oil/city (+10 cap) |
| Lv 6 Emperor | 2 | 3 | ★★★ | Base mod cheats (+1 step) plus +16% Tourism, Classical +1–2/city all strategics (+20 cap), early building-triggered Builders (Library/Shrine/Amphitheater/Barracks/Stable pre-Construction), 2 free tech Builders, and +2 Military Engineer charges |
| Lv 7 Immortal | 3 | 5 | ★★★★★ | Base mod cheats plus major Immortal tier (+2 steps): free Settlers on Government Plaza / Gov Plaza buildings / Diplomatic Quarter / Consulate / Chancery and free Builders on Industrial Zone / Commercial Hub / Harbor buildings (draining only unvaulted gold while `RH_m023.lua` skims up to 70% into `RH_VAULT_G`), 2nd extra Amenity per Luxury at Economics, +34% Tourism (+24% + 10% at Cultural Hegemony), Classical +3–7/city all strategics (+70 cap), and +1 free Supply Convoy per Spaceport |
| Lv 8 Deity | 4 | 6 | ★★★★★★ | Immortal mod tier (+2 steps) plus +42% Tourism, extra Apprenticeship free Builder, and +2 free Supply Convoys per Spaceport |
