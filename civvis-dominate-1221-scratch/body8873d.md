## Ownership claim

- Machine ID: `mbp-m5-max-128`
- Agent/session ID: `claude-dominate-1221`
- Task: build times follow the host
- Claimed paths: `data/civs.json`, `data/dedications.json`, `docs/ELO_REPINS.md`, `docs/FIDELITY.md`, `src/bin/civvis_orders.rs`, `src/bin/civvis_orders/build_audit.rs`, `src/bin/civvis_orders/preview_audit.rs`, `src/game.rs`, `src/game/city/district_sites.rs`, `src/game/combat.rs`, `src/game/leader_production.rs`, `src/game/leader_production/tests.rs`, `src/main.rs`, `src/rules.rs`, `src/rules/tests.rs`, `src/validate.rs`
- Coordinated with: #7361, #7366, #7539, #8063, #8688, #8853, #8864, #8869
- Related issue/request: operator request

## What changed

**A new audit, `civvis_orders --audit-builds`,** replays a logged game and compares our production multipliers with the work that really landed in each city's build, and with the build times the host's menu names. Landed work decides: the menu leaves some bonuses out (Merchant Republic's +15% on districts lands and is not in it).

**Bonuses that were made up or belong to someone else are gone.** Ottomans, Mongolia and Macedon trained every unit 15-20% faster, Germany built districts 20% faster, Phoenicia trained Settlers 50% faster, Hungary built everything 15% faster, and every Japanese leader had Hojo's doubled districts. None of that lands in a real game.

**The game's own are in** (`src/game/leader_production.rs`): Ottoman siege units, Nubian archers and districts, Hardrada's ships, Georgian walls, French wonders, Hungarian districts across a river, Spanish districts abroad, Dido's Government Plaza city, Egyptian river districts, Dutch Flood Barriers, and Germany's extra district in every city.

**Two golden age Dedications.** To Arms! pays +15% on military and support units, not +25% on military units and +50% experience (those are the Dramatic Ages card's). Heartbeat of Steam's +10% on Industrial and later wonders was described and never applied.

Over 60 logged games, landed work agrees in 17,780 of 23,334 city turns (16,902 before) and the menu in 658,898 of 768,750 rows (615,997 before).

**Live number.** Prices what our cities and rivals build, live and simulated. No gene: the rules are the game's. The frozen anchor moves: Egypt, one of its seats, builds river districts faster, and the two Dedications reach any seat (re-pinned as v76).

## Validation

- [x] Branch started from current `origin/main`
- [x] Ownership/overlap is coordinated above
- [x] Latest `origin/main` merged, or left to `ship` (which merges it or keeps a fresh gate run)
- [x] `git diff --check origin/main...`
- [x] `CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked`: before `main` was merged in, 10,246 passed and two failed, the pins this change moves (ruleset hash, frozen anchor). The anchor was measured again on the merged code and both are re-pinned. The merged head has the hosted gate's full suite, developer tools and clippy; this computer is running real games and was not given a second full run.
- [x] Relevant focused tests: seven new, one for each class of build, both Dedications, Germany's capacity and the audit's reading of a menu row
- [ ] Soak: `civvis soak --games 12 --players 6 --turns 200` with the menu, Amenity and Loyalty cache audits on, queued behind the other simulations on this computer; this stays a draft until it passes
- [x] No unrelated formatting, generated output, or runtime artifacts

## Notes for integration

Simulated games of these civilizations are not comparable across this. Not in the logs, so on the shipped database's word: Dido, Hojo, Hungary's river, Spain, Egypt's districts, Flood Barriers and Nubia's Pyramid. Squash merge only.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
