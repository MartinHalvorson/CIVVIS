# Single Player planner in CIVVIS AI fix

For a player with version 13, subscribe to [CIVVIS AI fix](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201),
let Steam finish, then open **Single Player → Create Game**. Leave **Choose AI**
on **CIVVIS - civvis.ai lineup** or choose a named strategy. Keep rivals set to
**Computer**. After a rival plays, look for **CIVVIS active** under
**Reports → Global → CIVVIS AI fix**. The optional desktop app can speed up
planning in Gathering Storm. Leave it closed to use only the mod.

## What is shared

* The site and the live decision worker use [the deployment roster](../src/strategies.rs).
  The roster includes the adaptive plans, industrial opening and five victory
  specialists. Calibration opponents stay outside the picker.
* [The native worker](../src/bin/civvis_orders/embedded.rs) can receive the
  same board events through a memory buffer. A release build compiles this
  entry point to WebAssembly, initializes its immutable rules and translates
  it to ordinary Lua 5.1. The game gets source scripts. The Wasm module,
  native executable and compiler stay on the build machine.
* Each AI seat owns its state. Code and the initial data are shared.
  The controller yields to the UI during computation. A board update after
  earlier orders can trigger a new decision in the same turn. The same
  game-facing dispatcher handles orders in both modes.
* Civ VI supplies observations, validates orders and owns the final game
  state. Compare the same seat, strategy and sequence of observed events.
  Different game rules, hidden information, movement rejections and timing
  can all change what happens next. Matching planned orders alone cannot
  prove an order was executed or predict the winner of a game.

This controller is for **Single Player**. Multiplayer keeps the existing
Workshop priorities and Civ VI control of individual moves. If the planner
cannot load, loses the turn or exceeds its limits, the mod returns control
to Civ VI. **CIVVIS stopped** reports the reason. Reload to try again.
A live companion present at load takes precedence. Closing it during play
does not transfer its private decision history into the built-in planner.

## Building a release

Use a pinned checkout with Python, Node.js, Cargo, the Rust
`wasm32-unknown-unknown` target and `lua5.1` on the build host. Run from
the repository root. Leave room in `target/` for both release builds.

```sh
rustup target add wasm32-unknown-unknown
python3 tools/workshop_planner.py --jobs 2 --refresh > /tmp/CivvisPlannerReport.json
python3 tools/civ6_control/workshop.py build /tmp/CivvisRelease
python3 tools/civ6_control/workshop.py verify /tmp/CivvisRelease
```

Keep the report outside the mod. The separate
[Workshop staging and release procedure](CIV6_WORKSHOP.md#building-and-checking-the-item)
uses the same gate for `vdf`. The build itself never uploads anything.

1. Enumerate deployed planner IDs and handles from the compiled worker. Check
   that the menu and controller can address every plan.
2. For every plan, run the recorded opening and midgame in the native process
   and the memory entry point. Compare the planner settings and every ordered
   action, including replans.
3. Load the actual generated pages in Lua 5.1. Replay identical requests and
   compare every output byte, including the genome and frame headers.
4. Cache only a completed run under `target/workshop-planner.zip`. The receipt
   identifies the sources and all generated pages by SHA-256. A changed input
   triggers a rebuild. A corrupt cache, unsupported instruction, missing
   strategy or mismatch stops the release. Use `--refresh` to regenerate.
5. Assemble the controller, picker, gameplay scripts, SQL, bonuses and planner.
   The in-game build ID covers the complete package. The upload checker
   compares the stage byte for byte against the checked release.

Run the focused regressions with the game's Lua version. The controller
integration tests also use `lupa.lua51` when installed.

```sh
python3 -m unittest discover -s tools -p 'test_workshop_planner*.py'
python3 -m unittest discover -s tools -p 'test_civ6_planner*.py'
python3 -m unittest discover -s tools -p 'test_civ6_workshop*.py'
python3 -m unittest discover -s tools -p 'test_civ6_solo_embedded.py'
```

### Changing the translator

`tools/civ6_control/planner/` turns WebAssembly into Lua 5.1, which has no
integers, no bit operators and no `goto`. Three rules keep the result fast:

* A register is one Lua local for an i32 and two for an i64. Nothing is boxed.
  The translator keeps track of how large each value can be and which low bits
  are zero, so most sums, shifts and masks need no `% 4294967296`.
* A seat's memory is one array with a number for every four bytes. An aligned
  word is read in place as `m[a/4]`. Smaller and unaligned accesses call the
  functions in `Memory.lua`.
* `Natives.lua` replaces three library searches with Lua written by hand, when
  the build kept its function names and the signatures match.

Each rule rests on an argument about values, and a wrong one shows up only for
rare numbers. `tools/test_workshop_planner.py` therefore writes random
programs, runs them in Node and as generated Lua, and compares every answer and
the memory left behind. CI runs 40 of them. After a change, run a few thousand:

```sh
python3 tools/test_workshop_planner.py 1 4000
```

`tools/test_civ6_planner_numbers.py` and `tools/test_civ6_planner_memory.py`
cover every numeric and memory instruction one by one. Together they take
a few seconds, and they find a fault long before the recorded games do.

### Checking a build in the game

The recorded frames check translation and decision output on fixed boards.
Also run a fresh in-game trial without the app. Confirm the ruleset, opened
seats, completed turns, controller status and actual host receipts. Check
a completed Single Player test with the app closed. Supply all CIVVIS
seat numbers, omitting any Firaxis opponents. For example, after six rounds
with the first three computer seats controlled by CIVVIS, run

```sh
python3 tools/workshop_game.py /tmp/CivvisRelease /path/to/Logs/Automation.log --seats 1 2 3 --turns 6
```

This checks the loaded module, every handoff and the dispatcher's counts.
A game can reject or defer an individual move even when the code matches.
Check the [site and companion artifacts](CIV6_WORKSHOP.md#compare-the-three-builds-before-publishing)
separately. A passing check on one revision says nothing about an older
copy still installed by Steam.
