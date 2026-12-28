# BBG Expanded in private Premier practice

The [Premier draft](CPL_DRAFT.md) allows 89 leaders of 57 civilizations.
The extra twelve leaders include five alternatives for existing civilizations.
A leader type is part of the seat identity. For example, Olympias and
Alexander can lead Macedon on opposing teams. A save and reload must preserve
both types and capitals.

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
