# BBG Expanded units in CPL practice

Select the [Premier leader](CPL_EXPANDED.md) in the `cpl_practice` ruleset.
The extra units are available through the usual starting, production,
purchase and upgrade rules. Their stats and requirements come from the
[practice overlay](../mods/cpl-practice/units.json).

| Seat | Unit | Replaces | Unlock | Distinguishing effects |
| --- | --- | --- | --- | --- |
| Taino | Macana | Warrior | Start | Recon promotions, melee bonus against anti-cavalry, +5 against stronger units, 50% of the defeated unit's strength as Faith |
| Stanislaw II | Uhlan | Cavalry | Metal Casting, 10 Horses | +50% flanking |
| Teotihuacan | Ehuatl Wearer | Swordsman | Political Philosophy | 3 sight, no Iron requirement |
| Thule | Dogsled Hunter | Scout | Start | One Hunter's House charge |
| Austria | Grenzer | Ranger | Rifling | +5 within three tiles of friendly territory |
| Austria | Great Diplomat | — | Special grant | Civilian, ignores terrain costs, retreats on capture, unavailable for training |
| Theodoric | Militōnd | Swordsman | Iron Working, 10 Iron | Starts promotable, +5 in melee when the defender occupies a district |
| Goths | Gadrauht | Pikeman | Military Tactics | Starts promotable, 50% of a kill's strength as Culture |
| Swahili | Jahazi | — | Sailing | Two Fishing Boat charges, +1 movement for embarked units within two tiles |
| Tibet | Rta Pa | — | Astronomy, 10 Horses | Ignores enemy zones of control and can move after attacking |

A Gadrauht needs a city of at least two people. The creation modifier uses
the same threshold as the Janissary. Without a Temple a city of three or
more loses one person when it produces or sells a Gadrauht.

Fishing Boats built by a Jahazi earn Swahili owners two extra Gold. The
plot remembers the builder through capture, pillage, repair and saves.
Building ordinary Fishing Boats again clears that bonus.

The five returning civilizations retain their own units. Olympias has
Hypaspists and ordinary Horsemen, while Alexander has Hetairoi. Both
Polish leaders have Winged Hussars. Only Stanislaw II gets Uhlans.
All three variants of the Galley advance through the Cog at Buttress,
then to the Caravel. Both Phoenician leaders get the 39-strength Bireme.

## Verify the overlay

Use the resolved gameplay database of a private game with the
[league stack](CPL_MATCHES.md). No game files are needed to use the simulator.

```sh
export CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite
python3 tools/civ6_cpl_units.py "$CIVVIS_CPL_DATABASE"
python3 -m unittest tools/test_civ6_cpl_units.py
python3 tools/harness_share.py --only src/game/cpl_units
```

The projection walks both leader and civilization traits for all twelve
picks. It checks active ability links before importing an effect. The old
Teotihuacan envoy callback is disabled and the Rta Pa's hill modifier is
unattached in this host. Neither supplies an extra ability. Review any
new rows before regenerating the overlay with `--write`.
