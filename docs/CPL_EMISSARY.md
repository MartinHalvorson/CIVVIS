# Fire Is Born in Premier practice

Only the drafted Spearthrower Owl of Teotihuacan on the Premier leader
pool can appoint Fire Is Born. The governor takes one title and establishes
in three turns. He can serve at home or in a met, revealed city-state at
peace with the player. Amani remains available, with her own return rule.
A player can post one Governor per city. Different delegations can receive
the two Governors' Envoys at the same time.

When the usual strategy would send Amani, the AI considers Fire Is Born
first. Both bring two Envoys. Amani takes longer to establish. The AI
can send the second Governor to a different city-state.

| Title | Requirement | Effect after establishment |
| --- | --- | --- |
| Arrival of Strangers | Appointment | Two temporary Envoys in a city-state and +5 Strength for your units fighting in the post's territory. A domestic posting gives the usual 8 Loyalty. |
| Waka Outpost | Appointment | One extra Envoy per arrival at a city-state connected by trade. Your cities within 15 tiles get +25% Production for Commercial Hubs and Harbors. |
| Petén Expedition | Appointment | +5 garrison Strength for the host city. |
| Fall of Jaguar Paw | Waka Outpost | Your cities within 15 tiles get +25% Production for City Center, Commercial Hub and Harbor buildings. |
| Assault on Uaxactun | Petén Expedition | Your levied units within 10 tiles get +5 Strength. |
| Overseer of Kings | Either second-tier promotion | +2 Diplomatic Favor per eligible city-state to its Suzerain. |

The rules follow the active attachments in the resolved gameplay database.
Expedition's inner defense row pays **5** despite the text saying 10.
The Favor attachment covers all cities and then selects all players who
satisfy `PLAYER_IS_SUZERAIN`. The simulation therefore lets a rival
Suzerain receive Favor too. This interpretation still needs confirmation
in a running game. The obsolete conquest, luxury and spy grants have no
active attachment. The two Austrian grants require Maria Theresa.

## Verification

Use a privately resolved Premier gameplay database. The checks open it
read-only and follow promotion prerequisites, modifier attachments and
distance requirements.

```sh
CIVVIS_CPL_DATABASE=/path/to/DebugGameplay.sqlite python3 -m unittest tools/test_civ6_cpl_emissary.py
python3 tools/harness_share.py --only src/game/governor_posts src/ai/advanced/policies/fire_is_born_tests.rs
```
