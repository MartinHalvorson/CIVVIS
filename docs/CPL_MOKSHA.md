# Moksha in BBG and Premier practice

Moksha establishes in four turns. Bishop still pays Faith and increases
religious pressure. The city also gains 15% Culture.

| Promotion | Prerequisite | Effect |
| --- | --- | --- |
| Connoisseur | Bishop | One Culture per citizen and protection from foreign passive and combat pressure. |
| Citadel of God | Bishop | Two Great Prophet points from the local Holy Site and two Faith for your cities with a Holy Site within six tiles, including this city. |
| Divine Architect | Connoisseur | Buy districts with Faith at a 10% discount. Domestic routes to this city give their origin one Food and two Culture. |
| Patron Saint | Citadel of God | Science and Culture each gain 20% of the city's Faith yield. |
| Curator | Either second-tier promotion | Double Tourism from Great Works of Writing, Art and Music in this city. |

The simulator reads Patron Saint's Faith after the city's Faith modifiers,
using the same order of operations as Menelik. The engine retains the
ordinary purchase checks and honors the host's price when one is supplied.

The Governor overlay reads the actual promotion assignments. Its checks
require all six Curator object types to have the same scaling, both
pressure protections to be present and the Holy Site aura to retain its
distance and district conditions.

```sh
CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite python3 -m unittest tools/test_civ6_cpl_governor_trees.py tools/test_civ6_cpl_moksha.py
python3 tools/harness_share.py --only src/game/governor_runtime_tests
```
