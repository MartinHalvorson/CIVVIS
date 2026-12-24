## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: wonders plazas and prizes
- Claimed paths: `data/buildings.json`, `data/civs.json`, `data/improvements.json`, `data/wonders.json`, `docs/ELO_REPINS.md`, `docs/FIDELITY.md`, `src/ai/advanced/domination_modernization.rs`, `src/ai/advanced/near_rival_deterrence.rs`, `src/ai/advanced/solvency.rs`, `src/game.rs`, `src/game/actions.rs`, `src/game/actions/combat.rs`, `src/game/barbarians.rs`, `src/game/boosts.rs`, `src/game/city/leader_yields.rs`, `src/game/city/leader_yields/tests.rs`, `src/game/city_capture.rs`, `src/game/city_states.rs`, `src/game/combat.rs`, `src/game/completion.rs`, `src/game/district_building_wonder_runtime_tests.rs`, `src/game/great_people.rs`, `src/game/leader_grants.rs`, `src/game/leader_grants/tests.rs`, `src/game/leader_learning.rs`, `src/game/leader_learning/tests.rs`, `src/game/leader_reach.rs`, `src/game/leader_reach/tests.rs`, `src/game/leader_spoils.rs`, `src/game/leader_spoils/tests.rs`, `src/game/loyalty.rs`, `src/game/loyalty/captured_and_governed.rs`, `src/game/loyalty/captured_and_governed/tests.rs`, `src/game/religion.rs`, `src/game/trade_routes.rs`, `src/game/trade_routes/leader_routes.rs`, `src/game/trade_routes/leader_routes/tests.rs`, `src/game/trade_routes/nihithaw.rs`, `src/game/trade_routes/nihithaw/tests.rs`, `src/game/turn.rs`, `src/game/units.rs`, `src/game/visibility.rs`, `src/main.rs`, `src/rules/tests.rs`
- Coordinated with: #7336, #7366, #8900, #8980, #8982, #8984, #9129, #9145, #9146, #9149, #9177, #9197, #9198
- Related issue/request: operator request

## What changed

Shipped rows the engine did not have, from the audit left on #9137:

- **China:** a finished Wonder brings a random Eureka and Inspiration of its era.
- **Phoenicia:** the Eureka of Writing from the start, and coastal cities it founded on its capital's continent are always loyal. **Dido:** a Trade Route for the Government Plaza and one for each building in it.
- **Sweden:** a Great Scientist point from each University, a Great Engineer point from each Factory, and 50 Favor at Standard speed for a Great Person.
- **Byzantium:** a Great Prophet point from each Holy Site.
- **Lincoln:** 3 Loyalty in a city with an Industrial Zone, and a melee unit with the district and with each building in it.

**Buildings and Wonders**, from comparing every building, Wonder, unit promotion and city-state row in the database the game loads:

- **Statue of Liberty:** no Settlers. Gathering Storm deletes that row, and six logged games that finished it gained none. We gave two.
- **Stonehenge:** also an Apostle, once the player can earn no Great Prophet and there is a religion for it. The rule fits all 13 logged games that finished Stonehenge.
- **Chancery:** no spy defense; only the Consulate has it.
- **Fort, Great Wall, Alhambra, Mont St. Michel:** two turns of fortification at once, and 6 Defense Strength on Mont St. Michel.

All are rule repairs, so none has a switch. The leader rules and the forts follow the shipped rows and the in-game text; no logged game shows them. `docs/FIDELITY.md` lists what is still not modelled.

Eleven new tests. The seven for leaders each check a leader or civilization that must not have the rule.

The replay anchor moves by one rule: a Wonder China finishes brings a random Eureka and Inspiration of its era, and one of the anchor's seats plays China. With that rule alone switched off, the anchor measures the old pair (16,249 decisions; 16,270 with it). No file under `src/ai` changes. `docs/ELO_REPINS.md`, v82.

## Validation

- [ ] Branch started from current `origin/main`
- [ ] Ownership/overlap is coordinated above
- [ ] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [ ] `git diff --check origin/main...`
- [ ] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`
- [ ] Relevant focused tests
- [ ] Soak run for engine changes, or reason it is not applicable
- [ ] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Squash merge only. Delete the branch after merge. Built on #9177 and lands after it; until then the diff and the claimed paths include that PR's files.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
