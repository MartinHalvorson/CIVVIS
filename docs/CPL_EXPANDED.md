# BBG Expanded in private Premier practice

The [Premier draft](CPL_DRAFT.md) allows 89 leaders of 57 civilizations.
The extra twelve leaders include five alternatives for existing civilizations.
A leader type is part of the seat identity. For example, Olympias and
Alexander can lead Macedon on opposing teams. A save and reload must preserve
both types and capitals.

Both Macedonian leaders gain 20% Production in every city for ten turns
after a conquest. A second conquest restarts that window without stacking
another bonus. A peaceful transfer does not start it. The [private check](../tools/test_civ6_cpl_macedon.py)
runs the installed BBG handlers against test players and checks the active
modifier in the game database. The [simulator scenarios](../src/game/leader_learning/expanded_tests.rs)
cover both leaders, save and reload, and expiry. The live host remains
responsible for its own grants.

Use the exact `LEADER_...` entries from the [catalog](../crates/civvis-rules/src/premier/expanded.json)
when specifying leaders. The simulator accepts those types in `cpl_practice`
with the Civ VI roster on the Premier maps. Ordinary random fill uses the
stock pool. The separate historical roster keeps its neutral versions of
Austria, Tibet and the Swahili. There are no invented Earth start coordinates.

## Recheck an installed host

Use a completed private game with the [verified league stack](CPL_MATCHES.md).
Keep the gameplay database outside the repository.

```sh
export CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite
python3 tools/civ6_cpl_expanded.py "$CIVVIS_CPL_DATABASE"
python3 tools/civ6_cpl_bias.py "$CIVVIS_CPL_DATABASE"
python3 -m unittest tools/test_civ6_cpl_expanded.py tools/test_cpl_bias.py
```

The checks compare all leader and civilization IDs, capitals, trait assignments
and start preferences. A missing trait or a different roster stops generation.
Inspect all changes in a new host version before regenerating either file
with `--write`.

## What the simulator checks

| Leader or civilization | Condition and effect covered by tests |
|---|---|
| Te' K'inich II | From Classical, combat units within six tiles of the capital have −2 strength, farther units +4. Each new Eureka heals 5 HP and awards 2 experience to eligible units. |
| Kiviuq | Recon gets +5 strength and an extra movement point on tundra and snow, including hills. Movement checks the starting tile. |
| Olympias | Each living city-state she leads as suzerain adds +2 to melee and heavy cavalry attacks on units and districts. |
| Goths | From Early Empire, founding at a new site adds a citizen to each other city within six tiles with more than one housing free. Rebuilding the host map never grants that citizen. |
| Swahili | Coastal cities gain 25% production towards districts. |

These checks cover identity and selected powers. They do not certify every
unit, structure, economic effect or scripted event. The private Firaxis
game loads the actual gameplay mods. Use its records when verifying an
Expanded interaction.

## Economic rules in private practice

The [economy tests](../src/game/league_expanded/economy/tests.rs) exercise
the rules below. To check the active modifiers against a private game,
set `CIVVIS_CPL_DATABASE` as above and run
`python3 -m unittest tools/test_civ6_cpl_economy.py`.

| Leader | What the simulator applies |
|---|---|
| Anacaona | Two additional writing slots per Arena. Gold rises 5%, 10% or 15% at a surplus of 3, 5 or 8 Amenities. |
| Olympias | A city with Basilikoi Paides and a Holy Site gains 0.5 Science per citizen. Finishing the second grants an Envoy in either construction order. |
| Stanislaw II | Improved plots and visible strategic resources beside an Encampment gain 1 Food. Barracks or Stable add Culture, Armory adds Science and Military Academy adds Production. Each yield applies once. |
| Ahiram | Each improved local luxury plot in the origin city adds 2 Gold and 0.5 Production to an international route. |
| Spearthrower Owl | Each type of city-state under his suzerainty adds yields to domestic and international routes, tripled at two or more of that type. The first Pochteca Enclave earns one Governor Title. |
| Maria Theresa | An established governor earns one Influence per turn. A matching district in the capital gives a noncapital district 1 Housing for the eleven types in the host database. |
| Al-Hasan | Each Harbor adjacent to a completed wonder adds one route. Unimproved Reefs produce 1 extra Production after Sailing. |
| Trisong Detsen | Mountains gain yields from districts within two tiles. Established governors give 5% Faith per title, including appointment. |
| Vercingetorix | Mines grant 1 Culture from Bronze Working. Ambiorix keeps the border expansion from building a Mine. |

Tests check the active rows and simulator calculations separately. The local
luxury count uses the simulator's improved-resource inventory. The database
does not establish how the host counts duplicate deposits or an unimproved
resource under a city. Compare private turn records before treating those
cases as verified. In existing BBG-only games the base league mod removes
mine Culture from Gaul and the Expanded leader is unavailable.
