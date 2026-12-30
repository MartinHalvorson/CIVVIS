# Computer control for Civilization VI

> **Want to play against CIVVIS AI in Civilization VI?** You do not need any
> command below — subscribe to the free **CIVVIS AI fix** Steam Workshop mod
> ([Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/) or
> [CIV6_WORKSHOP.md](CIV6_WORKSHOP.md)): normal Civ VI rules (no modded units
> or balance changes), fast deterministic AI (not an LLM) running 100% offline
> inside Single Player, proven beating Lv 8 Deity with zero AI bonuses. This
> document covers the automated benchmark harness (`tools/civ6_play.py`) that
> lets CIVVIS play the human seat in Civ VI for testing and Elo measurement.

In the [autoplay trials](GROUNDING.md), Firaxis played every seat. Those
games let CIVVIS compare rules and outcomes across engines. To test a CIVVIS
strategy, the controller plays the human seat in a Single Player game.

## Choosing a difficulty

`--difficulty` sets the game difficulty. Computer opponents receive the
AI bonuses for that level. The controller keeps the normal human difficulty
adjustments by default. The ranked ladder counts wins from Settler to Deity
under those conditions.

For a new game outside the ranked ladder, use `--civvis-difficulty` to
replace the human adjustments with AI bonuses from **1 (Settler)** through
**8 (Deity)**. In this example the controller and its Firaxis rivals all
receive Deity bonuses.

```sh
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY --civvis-difficulty 8
```

In a mixed game, `--ai-fix-difficulty` sets the CIVVIS AI fix opponents'
level independently. Here the controller plays at Emperor, CIVVIS opponents
at King and Firaxis opponents at Deity.

```sh
python3 tools/civ6_play.py --civvis-decides --difficulty DIFFICULTY_DEITY \
    --civvis-difficulty 6 --rival-mods civvis-ai-fix --ai-fix-lineup split --ai-fix-difficulty 5
```

See [Single Player AI bonuses](CIV6_HOTSEAT_HANDICAP.md#in-a-single-player-game)
for the effects at each level and how saves retain them.

### Continue a saved game

Pass `--load-save` with the same map settings, opponents and bonus flags
used to start that game. The controller checks the human seat before
issuing orders. If you omit its bonus flag on a save that needs one,
the controller stops and prints the flag to use. If the save used
ordinary human rules, leave both `--civvis-difficulty` and `--cheat-level`
off. Reload the original save after correcting the command.

The save keeps its level if you request another one. The run reports
the difference and remains outside the ranked ladder. For a diagnostic
replay with `civ6_civvis_climb.py`, repeat the original `--cheat-level`.
The current bonus policy applies only to new games.

## What this build gives you, measured

Everything below was established on this install (1.0.12.54, macOS, Gathering
Storm), not read from documentation. Several of them contradict the obvious
guess, and each one produced a *working-looking* failure before it was found.

### The game binary takes arguments — but only the child does

```
Civ6.app/Contents/MacOS/Civ6_Exe          <- a stub; spawns the child and exits
Civ6.app/Contents/MacOS/Civ6_Exe_Child    <- the game
```

Running `Civ6_Exe_Child` directly, with the Steam client running and
`SteamAppId=289070` in the environment, starts the game and reaches the main
menu in about three minutes. This removes the Aspyr LaunchPad and its PLAY
button from the launch path entirely, which was the single most fragile step in
the old harness: the launcher's window position is not fixed, so a hard-coded
click lands on whatever window happens to be there.

Arguments handed to the *stub* do not reach the child, and the stub refuses to
start while a copy is running — which reads as "the launch did nothing".

Steam's own launcher may pop up "An error occurred while launching this game:
Game configuration unavailable" when it notices a process it did not start.
That popup is cosmetic; the game runs.

### The automation system has a command-line front door

`Src/App/Scripting/AppAutomation.cpp` in the shipped binary defines three
flags — `-autoscript`, `-autoparams`, `-autojson` — and reads a parameter set
named `Startup` with keys `Scripts` and `Tests`. That is the same machinery
`Assets/Base/Assets/UI/Automation/Automation_StandardTests.lua` reads through
`Automation.GetStartupParameter("RunTests")`, and its `PlayGame` test accepts
`RuleSet`, `MapScript`, `MapSize`, `Handicap`/`Difficulty`, `GameSpeed`,
`MapSeed`, `GameSeed`, `StartEra`, `MaxTurns`, `Turns` and `HumanPlayers`.

`-autojson <file>` is accepted — `Logs/Startup.log` records the command line —
and with `{"Scripts": ["Automation_StandardTests.lua"], "Tests": [...]}` the
automation log opens and closes within five seconds without running a test,
which is what `Automation_StandardTestSupport.lua` does when the `Tests` global
is absent. With `Scripts` as a semicolon-separated *string* instead, no
automation log is written at all. **The accepted shape is not yet known**; the
variants still to try are in the history of `tools/civ6_control/`. Nothing
depends on it — the mod route below does the same job — but it is the
officially supported path and worth finishing.

### FireTuner listens, and its framing is known

With `EnableTuner 1` in the **nested** user directory's `AppOptions.txt` (see
`tools/civ6_env.py` for why there are two), the game listens on 127.0.0.1 ports
4318 and 4319 (`Src/App/TunerSupport/Tuner2Listener.cpp`). Measured:

- One connection at a time per port; a second is refused.
- Messages are `<uint32 length><uint32 type><payload>`, little-endian. The
  server acknowledges every message with an empty reply of the same type, and
  emits `length=0, type=0xffffffff` as a keepalive once a client has sent
  anything.
- The listener's verbs appear in the binary next to the source path: `TREE`,
  `STRACKERS`, `START_TRACKER`, `STOP_TRACKER`, `ARTDEF`, `HELP`, `HELPT`,
  `KILLQRY`, `TABLE`, `CUSTOM_TABLE`, `CUSTOM_TABLE_SEL`, `LIST`, `LISTSEL`,
  `MLIST`, with errors `ERR:Invalid Lua State`, `ERR:Bad lua state`,
  `ERR:No Query Found`.
- **No message type executes Lua.** Types 0–255 were swept on both ports with
  four payload shapes, using a Lua statement with a logged side effect as the
  oracle; nothing ran. Either the exec type is outside that range, the payload
  is a structure rather than a string, or a handshake is required first.

This would be a useful accelerator — it would replace a three-minute restart
per question with a round trip — but it is not required, and the sweep above is
where a future attempt should resume rather than starting over.

### ★★★★★ The inbound channel EXISTS: `DB.Query` can ATTACH a database we own

⚠ THIS DOCUMENT USED TO SAY THERE WAS NO INBOUND CHANNEL, and that claim shaped the
whole architecture — a settle plan baked in at install, and a hand-written Lua
heuristic for every other decision. It is false.

From the InGame gameplay context:

```lua
DB.Query("ATTACH DATABASE '/Users/civvis/civvis-civ6-runs/orders.sqlite' AS civvis")
DB.Query("SELECT turn, payload FROM civvis.orders WHERE id = 1")
```

Measured on run `sqlprobe-20260730T103836Z` over 29 turns: ATTACH returned no error and
the SELECT returned **23 distinct payloads** tracking a nonce an outside process
rewrote every second. The value FOLLOWED the external writer — that is the check that
matters, not that the name resolves.

So CIVVIS decides per turn and this mod actuates. The stale baked settle-plan path
was removed rather than retained beside this supported route. See `tools/civ6_brain.py`,
`src/bin/civvis_orders.rs`, and `tools/civ6_civvis_status.py` for the fires-check.

**Measured DEAD on this build — do not spend time on these again:**

- `ModUserData` — nil. Does not exist; zero hits in the shipped UI either.
- `io`, `loadfile`, `dofile` — nil. The sandbox claim is real.
- `UIManager` — exists, but only `SetClipboardString`. There is no getter, so the
  clipboard is useless inbound.
- `Options.GetAppOption` / `GetUserOption`, `GameConfiguration.GetValue`,
  `UserConfiguration.GetValue` — all nil for a custom key, even with a `[Civvis]`
  section written into `AppOptions.txt`/`UserOptions.txt` on disk.

`tools/civ6_control/probe_channel.py` is the harness that found it: it writes a
CHANGING nonce into every candidate sink, and the mod emits what each candidate
answers. Existence is not a channel.

⚠⚠ **The outbound leg drops its last line.** `Automation.Log` does not terminate its
record — the log's final byte was `}` — and `watch.py` holds the unterminated tail as
`partial`, so the most recent event is never delivered until the next one flushes it.
Harmless while the mod only reports; fatal once it WAITS, because the last line written
before the wait is the `state` export the brain must answer. Two runs deadlocked on
turn 2 with the game spinning at 139% CPU. Fixed at the source with
`Automation.Log(line .. "\n")`.

⚠ And do not busy-wait on the channel from inside the mod:
`GameCoreEventPublishComplete` fires thousands of times per turn, so a `DB.Query` per
tick starves the very log flush the brain depends on. Poll every ~30 ticks, and count
the wait in POLLS rather than ticks.

### The mod is the control channel

Two Lua contexts, installed by `tools/civ6_control/install.py`:

| context | file | job |
|---|---|---|
| FrontEnd | `CivvisControlSetup.lua` | write the exact game settings into `GameConfiguration`/`MapConfiguration` and call `Network.HostGame` |
| InGame | `CivvisControlAgent.lua` | hold the seat: issue every order, answer every prompt, end every turn |

Both are installed into the **install's `DLC` tree**. `Mods.sqlite` is an
mtime index of that tree, so it is dropped on install or the new folder is not
noticed.

**One user `Mods` folder is scanned on macOS, and a person's game installs
there.** Three folders are named `Mods` under the game's user tree. Measured
2026-12-04 (Civ VI 1.0.12.54, one probe mod in each, the game started to its
main menu; `Modding.log` and `Mods.sqlite` of each launch are kept in
`~/civvis-civ6-runs/hotseat/app-live/mods-probe-20261204T0643Z` and
`mods-probe2-20261204T0701Z`):

| folder (under `~/Library/Application Support/Sid Meier's Civilization VI/`) | scanned |
|---|---|
| `Mods` (the legacy root's) | no |
| `Firaxis Games/Sid Meier's Civilization VI/Mods` (the live options directory, `civ6_env.mods_dir()`) | no |
| `Sid Meier's Civilization VI/Mods` (the documents directory, beside `Saves` and `HallofFame.sqlite`; the game made it) | **yes**: `Loading Mod - …/Mods/CivvisModsProbe2/CivvisModsProbe2.modinfo` |

In that folder a mod with `EnabledByDefault` was a target mod at the main menu
and its FrontEnd action ran with nothing pressed; rewritten (a new name, one
more file) it was reloaded by the next launch with `Mods.sqlite` left in place
(`Deleted 1 mods. Discovered 1 mods.`). The earlier statement here, that no
user `Mods` directory is scanned, rested on the first two folders. A mod in
either is still never discovered, and still nothing logs why.

So `install.install_dir(config)` puts the mod of a game a person plays
(`RequireHarness`: `civ6_hotseat.py --manual-lobby`, the hot seat window) in
the documents directory's folder (`civ6_env.scanned_user_mods_dir()`): nothing
inside `Civ6.app` is written, so macOS has no App Management permission to
ask a player for and the game's signature stays valid, and the index is not
dropped, so which of the player's own mods are on survives a CIVVIS game. An
unattended run still installs into the `DLC` tree. An install removes a copy
left at the other location first (one mod id in two scanned folders is two
mods), and `uninstall` removes both. `CIV6_USER_MODS=` (empty) in the
environment sends a person's game back to the `DLC` tree; a path there names
another folder. Windows is unchanged and unmeasured.

**A Mac where Civilization VI has never been started is no exception.** It has
no documents directory yet, and the installer makes the folder itself. Measured
2026-12-04 with the game started against an empty scratch home (`HOME` and
`CFFIXED_USER_HOME` set to it, Steam's folder linked in; the real user tree's
log was not written): with nothing there, the first start made
`HallofFame.sqlite`, `Mods` and `ModUserData` in the documents directory; with
only `Mods/<mod>` made beforehand, that first start logged `Loading Mod` for
it, listed it as a target mod, ran its FrontEnd action and made the rest of the
directory around it (`fresh-home-20261204T1025Z`). The scratch home is also how
to see a first-ever start without touching anyone's saves.

**What a first-ever start does stop on is the game's own start screen.**
`FrontEnd/IntroScreen.lua` shows the copyright notice with a Continue button
and goes on by itself only when `Options.GetUserOption("Interface",
"CopyrightAccept")` equals `UI.GetAppVersion()`; pressing Continue writes that
version to `UserOptions.txt` at once. So the game waits there on its first
start ever and on the first start after an update of the game, and nothing of
ours runs before the main menu behind it. A whole quick game through the
window against a scratch home (`fresh-quick-20261204T1047Z`, nobody pressing
anything) installed in the documents `Mods` folder, loaded the mod, and then
sat on that screen for five minutes while the window said "Set up your game"
and listed the menu's steps. Only the player presses that button; the harness
does not, and must not, accept it for them. The window now reads the record
(`civvis_play_app.start_screen_owed`) and says "Press Continue in Civilization
VI" for as long as no version is on record, starts its wait for the Hot Seat
page only once one is, and adds the same advice as a hint when a page is 35 s
late.

An older version on record stops the game too: the first start after an update
of the game. On macOS the window knows that as well. The install states the
game's own version in `Civ6.app/Contents/AspyrAssets/global/String/App.json`
(`App.WinProductVersion` and `App.WinProductVersionStr`), and the two joined by
a space are exactly what the game writes on Continue (`1.0.12.54 (951533)`,
both, 2026-12-04). So `game_version` reads it and a different version on record
is a start screen owed, said as "After an update of the game, Civilization VI
stops on its own start screen." That belief lasts 150 s without a word from the
game (`START_SCREEN_TRUST_S`): were the join ever not what a build writes, the
window must not ask for a Continue for ever over a main menu. Windows has no
such file, so there the hint serves, and the by-hand steps a silent game ends
on now begin with it.

Played 2026-12-04, three quick games through CI's bundle started in its own
name (`open -n`, so no terminal's App Management stands behind it; tccd logged
that this copy matched no grant): `own-usermods-20261204T0745Z`, `…T0806Z`,
`…T0811Z`. Each installed in a second with no permission screen and reached
turn 8; `Civ6.app/Contents/Assets/DLC` held nothing of ours and `codesign -v
Civ6.app` passed at every sample, the game running included. The third began
with the index the second had left, and its inode never changed.

`Civ6_Exe` is not the game: asked for `steam://rungameid/289070`, Steam started
only that launcher stub on this Mac and no `Civ6_Exe_Child` followed, so a
probe that starts the game that way reads the previous launch's `Modding.log`
(the first probe did). `launcher.launch` starts `Civ6_Exe_Child` itself.

The run's settings are **prepended** to each script rather than `include`d: a
file listed under `<Files>` in a `.modinfo` is not on the include path unless an
`ImportFiles` action puts it there, so the include fails silently and every
setting falls back to its default — for a difficulty ladder, a run that reports
Settler and plays Prince.

### Out is `Automation.log`, and only that

This build writes no `Lua.log`, so `print` from a mod goes nowhere.
`Automation.Log` is the channel that survives, and it lands in the nested user
directory's `Logs/Automation.log`. Both contexts write one JSON object per
event there, prefixed `CIVVISJSON`; `tools/civ6_control/watch.py` tails it.

The file is empty while the game sits at the main menu, which makes a FrontEnd
context that never loaded and one that loaded and threw indistinguishable —
both are a game at the menu with an empty log. So the setup context writes its
outcome into `GameConfiguration` under `CIVVIS_SETUP` and hosts the game
*whether or not* configuring succeeded; the agent reads that value back on its
first turn. Three outcomes, all distinguishable: no game at all (the context
never ran), a game marked `ok` (it ran and configured), a game carrying an
error (it ran, failed to configure, and hosted anyway).

### One run at a time, and the game must stay in front

Two constraints on *running* this, both found by a run that looked broken and
was not:

- **The installation is a single writer resource, and nothing enforced it.**
  Two sessions ran the ladder against this install at once. The second one's
  mod install landed between the first one's turns, so the first was reading
  events from a mod it had not installed, under a run tag it had never used;
  its games exited without warning because the other harness stopped them. It
  reads exactly like a flaky game. `tools/civ6_control/gamelock.py` now holds a
  lock for the duration of a run and refuses to start rather than interleave.
  A lock whose holder is no longer running is treated as stale and taken over.
- **macOS throttles a background application to almost no frames.** The turn
  loop runs off game-core events, which are tied to frames, so a browser taking
  focus stops the game dead -- a run sat on turn 15 for ten minutes with
  nothing wrong in any log. `civ6_play.py` raises the game window every few
  seconds for the whole run.

### Local input has no package-manager dependency

The few controls that cannot be sent through the game's own bridge use
`tools/civ6_control/macos_input.py`. It uses `cliclick` when an operator has it,
but a normal macOS Command Line Tools installation is enough: on first use it
builds a tiny cached CoreGraphics helper in the temporary directory. The helper
uses Quartz points, matching the window bounds read by System Events, rather
than Retina screenshot pixels.

`python3 tools/civ6_preflight.py` compiles that helper without clicking and
reports the selected backend. A host without either `cliclick` or `swiftc` fails
there, before a lobby-setting click can leave a run in an unknown configuration.

Verified lobby navigation also needs Pillow (`python3 -m pip install --user
Pillow`): the setup driver detects the variable-height Single Player menu from a
screenshot and will not substitute a guessed Create Game row when image support
is absent.

### The controller shares the game's frame budget

Every pass this makes runs *instead of* the game advancing, and
`Events.GameCoreEventPublishComplete` fires many times per frame. Acting on all
of them, with a settle-site search that reads a 15x15 block of plots and a
policy pass that walks the whole policy table per open slot, took a turn from
about three seconds to over ten minutes. Measured at turn 20 of one game: 2,720
event batches arrived and the controller acted on 170.

So: the tick is throttled, each expensive pass has a per-turn budget, and
settle sites are found once per settler per turn and remembered. The turn
record carries `ticks_taken/ticks_seen` so this stays measurable rather than
becoming folklore.

Moves are checked for a route before they are issued. Ordering a unit to a plot
it cannot reach does not fail -- the engine accepts it and prints its no-path
sentinel, `Distance: 2147483647`, once per attempt, forever. A settler aiming
across water and an army aiming at a capital on another continent both do it.

## How the controller plays

The turn loop is built around the game's own **end-turn blockers** rather than
a checklist of things a player might want to do. Civilization VI already knows
every decision it is waiting on and publishes it through
`NotificationManager.GetFirstEndTurnBlocking`. The loop is:

1. On a new turn, run one decision pass — research, civic, city production,
   unit orders.
2. Ask what is blocking. If something is, answer that specific blocker and ask
   again.
3. When nothing is blocking, `UI.RequestAction(ActionTypes.ACTION_ENDTURN)`.

### Unit orders are sequenced per unit (2026-08-19)

`UnitManager.RequestOperation` returns before the unit has moved, so a list
like `MOVE_TO a; RANGE_ATTACK t` applied in one callback aims the shot from
where the unit *stood*. The bridge answered that for two weeks by sending a
unit's walk and deferring every later order to the next turn — which turned
every planned move-then-strike into a move (7 melee attacks against 1,546
`MOVE_TO` in 188 turns of war on run `civvis-20260803T005930Z`).

The mod now keeps a **per-unit order queue** (`CivvisQueue`). `applyOrders`
issues the first order for each unit at once and queues the rest; a queued
order is issued once the earlier one has settled — the unit stands where the
move was aimed, or has no movement left, or the host's own `UnitMoveComplete`
/ `UnitOperationDeactivated` fired for it, or a grace period ran out — and
every one still passes `CanStartOperation`. Refusals are named:
`queue_no_moves`, `queue_stalled`, `queue_prior_refused`, `unit_gone:<id>`,
`queue_turn_over`. `settleTurn` holds the turn while a queue is pending,
bounded by `OrderQueueMaxTicks`; a wedged operation costs decision quality,
never progress. ⚠ Until 2026-08-21 it did not hold the turn on the tick the
opening orders went out — that tick returned true and the caller requested
`ACTION_ENDTURN` at once, so the queue (and any replan frame) lived only
while the host refused the request; the apply tick now returns false and the
next tick drains, frames, and releases (`step_turn_actions_test.lua`). The
queue also *watches* each unit's opening walk (`CivvisQueue.watch`, a
rows-less entry that settles like any queued order and issues nothing), so
the frame decision waits for the walk to land. A
settler's refused `FOUND_CITY` is retried behind its walk, and a `FOUND_CITY`
row now carries its site: the mod founds only with the settler standing on
it, and names a miss `found_off_site` (a found on the hex one step short of
the site is legal far more often than not, and that is where the settler
stands when the found runs first).
The `seat` event advertises `order_queue`, and `civvis_orders` sends a unit's
whole sequence only when it does. `orders` gains `queued` and
`unmentioned_held`; a per-turn `orders_queue` event carries `applied`,
`refused`, `refusals`, `strikes_planned`, `strikes_landed` and `waited`.
`--no-order-queue` restores the one-order-per-unit rule for an A/B.

Two related rules: every unit CIVVIS does not mention is held rather than
delegated to a host-selected route, and `UNITOPERATION_PILLAGE` is resolved
so `Action::Pillage` crosses. See `docs/LIVE_TACTICS.md`.

### A move is this turn's leg (2026-08-19)

`UNITOPERATION_MOVE_TO` takes a destination and the host paths to it across
as many turns as it needs — and walks the unit along the rest at the start of
the next turn, before `beginTurn` exports. The board then planned movement
the unit no longer had. The mod (`CivvisBoard`) now sends every `MOVE_TO` as
the furthest plot on the host's own path (`GetMoveToPathEx`) that the unit
reaches this turn, refuses by name a move whose first step is already next
turn (`move_no_moves_this_turn`), never caps a melee ATTACK, and cancels
combat units' queued paths at turn start (`UNITCOMMAND_CANCEL`;
`queued_paths` reports the count). Units export `queued_dest` and
`embarked`; tiles export `rt` (route type) and `rp` (pillaged). The `seat`
event advertises `moves_at_turn_start`, and only then does the mirror trust
the export's `moves`. `--no-cap-moves-to-reach` / `--no-cancel-queued-paths`
restore the old rules for an A/B. See `docs/LIVE_TACTICS.md` §6.

### A mid-turn combat frame, off by default (2026-08-19)

With `CombatFrames ≥ 1` (`--combat-frames`), once the opening orders and
their per-unit queue have settled on a turn that issued a strike, the mod
exports the board again stamped `frame: 1` and waits for the brain to answer
the same turn on it — its own short poll budget (`CombatFramePolls`), no
stale answer, no fallback: past the budget `combat_frame_timeout` and the
turn ends as before. The order channel gained a `frame` column (rows of frame
N sit at seq 10000·N; one `ready` row per turn names the newest frame; a
database from before the column is migrated in place); the mod's readers
select by frame and read a column-less channel as frame 0. On a frame no
extra unmentioned-unit disposition is issued and no `turn` record is written. Units
export `attacks_remaining`. Default **off** until one live run has been read
(`docs/LIVE_TACTICS.md` §8).

### The tactical ledger (2026-08-19)

The mod writes the combat record the host already knows (`CivvisLedger`):
`strike` before every ATTACK / RANGE_ATTACK with the host's own preview
(`CombatManager.SimulateAttackInto`, the shipped UnitPanel's combat preview);
`combat` at `CombatVisEnd` with attacker, defender, hit points read back at
Begin and End, damage both ways, kills, the `UnitDamageChanged` deltas seen
while the combat was open, and the strike's preview joined on; `unit_lost`
for our units leaving the map (last known kind, treasury, and a `cause` when it
is no loss: `great_person_activation`, `spy_travel`, `upgraded`,
`joined_formation`; a founding Settler has none); `city_occupation`
when a city changes hands. Hostile and rival units carry the host's unit id.
`tools/civ6_tactics_ledger.py <run-dir>` turns a run into the arrival,
combat, roster and hover ledger; see `docs/LIVE_TACTICS.md` §5.

### Production and envoy handoffs are host-timed

The Rust bridge still sends ordinary `produce` orders immediately. When the
exported queue is expected to finish during that turn, it also sends a
non-mutating `produce_next` lease. The InGame agent records that lease without
touching the queue, emits `build_hint`, and consumes it only when the host
raises its production blocker. The bridge carries the lease across a fresh
planning board, so a slow host frame cannot release the still-running item as
foreign production. `production_next_hints`, `production_next_consumed`, and
`production_next_expired` in the order note make the handoff auditable; leases
are kept out of the host applied-rate denominator until an actual `build` event.

Envoy orders remain one-token CIVVIS orders and are confirmed by the next host
frame rather than by the issuing callback. When the optional envoy lane is
enabled, the mod emits `envoy` for the request and `envoy_reconcile` with the
fresh `GetTokensToGive()` readback on the following turn. The lower-bound field
accounts for envoys earned between frames, so a changed purse is not silently
called a refusal.

This is smaller than enumerating decisions ourselves and it cannot silently
skip a decision type this build has and the code does not know about: an
unrecognised blocker is reported by name. A blocker that survives
`MaxBlockedAttempts` is dismissed through `NotificationManager.Dismiss` and
logged as forfeited — a far better trade than a run that stops dead, because a
stopped run reports nothing at all.

⚠⚠ **That 40-attempt forfeit is not reachable on a wedged turn, and step 3 is
refused on one.** Both halves were measured by run `civvis-20260807T190903Z`
turn 39 (issue #1374), which sat 900 s on `ENDTURN_BLOCKING_UNITS` and died to
the outside watchdog:

- A board waiting on input publishes almost no game-core events, and
  `onGameCoreTick` keeps 1 in 16 of the ones it does. `attempts` never passed
  **1** in fifteen minutes against a bound of 40. Any escalation that counts to
  a large number is wall-clock unreachable exactly when it is needed.
- The shipped `ActionPanel.DoEndTurn` never requests `ACTION_ENDTURN` while
  `ENDTURN_BLOCKING_UNITS`, `ENDTURN_BLOCKING_UNIT_NEEDS_ORDERS` or
  `ENDTURN_BLOCKING_STACKED_UNITS` is active — it calls
  `UI.SelectNextReadyUnit()` and waits for a human. Step 3 above is therefore
  issued into a wall on those three. The only form that gets past them is the
  one Firaxis reserves for SHIFT+ENTER and calls "Unsupported":
  `UI.RequestAction(ActionTypes.ACTION_ENDTURN, { REASON = "UserForced" })`.

So a **soft** blocker still current on the sighting after its own answer is
forfeited immediately rather than at 40: the still-ready units are parked with
`orderIdle` (skip/fortify/alert/sleep — position-preserving, never the legacy
`orderFor` pass), the notification is dismissed, and for those three the turn is
forced. Under `CivvisDecides` the trigger is the second sighting, because the
`civvis_complete` answer changes nothing by construction and waiting longer buys
no information. The retry is bounded at `MaxSoftBlockerForfeits` per blocker per
turn; once it is spent, a `wedged` event names the prompt, so a killed attempt
says what stopped it instead of reading as a slow machine.

### The announcement screens close themselves

End-turn blockers are not the only thing that stops a turn. Civilization VI
also stops for its own **announcements** — a wonder finishing, an era ending
with its era score, a technology completing, a Eureka — and those are not
blockers at all. Each is a full-screen UI context that takes the popup lock,
and `ExclusivePopupManager:Lock` calls `UI.ReferenceCurrentEvent()`, which
holds an engine event until the player proceeds. With this controller in the
seat there is no player to proceed. The announcement stays up over the map,
which costs twice: the run stops, and whoever is watching the game loses the
thing they were watching.

`CivvisControlAutoClose.lua` gives each of those screens a stopwatch instead of
a person. The screen opens, stays up for `AnnouncementSeconds` (2 by default —
long enough to read, short enough not to sit through), and then ends exactly
the way its own close button ends it. Nothing about the announcement changes:
what it says, when it fires, what it locks. Only who finishes it.

`WonderBuiltPopup` is the animation-aware exception. Its stock header and quote
alpha/slide tracks are allowed to finish before the shim calls the native
`OnClose()` path, which hides the modal, drains queued wonders, restores the
selection/lens state, and unlocks the popup manager. A one-second floor keeps
the climb's short generic announcement clock from cutting off the reveal. If a
future UI build cannot expose the animation state, an eight-second fallback
prevents an unreadable modal from covering the map indefinitely; the close event
records whether that fallback was used.

Diplomacy conversations and trade offers are treated as blockers rather than
readable announcements. They use `DialogueSeconds` (0.25 by default, capped at
2 seconds), wait for their opening fade to become actionable, then answer or
close through the shipped handler. A guarded macOS backstop polls a covered
game window every 250 ms for the rare screen the Lua context cannot dismiss.

Three things about how it is wired are worth keeping:

- **One file serves every screen.** Each `ReplaceUIScript` in
  `CivvisControl.modinfo` points a context at the same replacement. The
  replacement asks the context for its own name with `ContextPtr:GetID()`,
  `include`s the shipped script of that name, and adds the stopwatch on top. No
  shipped code is copied, so nothing here goes stale when the game updates —
  and a `LuaReplace` file must also be named in an `ImportFiles` action or it
  is not in the virtual file system at all, which is the same trap that
  silently emptied the settings prelude.
- **`ContextPtr:SetUpdate` *does* tick here**, unlike the script-only context
  below. These are shipped popup contexts with controls and a layout, which is
  the difference; the delta it is handed is in seconds, the same clock the
  shipped `IntroScreen.lua` counts its legally-required logo delay on.
- **Screens that ask something are deliberately not on the list**: a
  dedication, a great person, a promotion. Closing a question answers it, and
  those answers belong to the blocker loop. The one screen on the boundary is
  the era review, which both reports the era score and leads into the
  dedication choice — it is *continued* rather than closed, because its Close
  button skips the dedication and its Continue button raises it.

**This is not a cosmetic problem, and it was measured rather than reasoned
about.** Ladder run `lad-4` stopped at turn 16 on 2026-07-29 and stayed stopped
for seventeen minutes. It did not look like a hang: the process was running at
about a third of a core, and the machine was loaded enough that "it is only
slow" was the obvious explanation. What ruled that out was the log directory —
every *game* log froze at the same second while `FiraxisLive.log` kept being
written, which is a game core that has stopped, not a game core that is
behind. The screen on top of the map was `NaturalDisasterPopup`: **NATURAL
DISASTER OCCURRING — MAJOR FLOOD**, waiting for a click that was never coming.
One Escape into the window closed it and the run moved again within seconds,
which is the whole causal claim tested end to end. The next run, `lad-5`, was
stopped on the same screen at turn 12 twenty minutes later, so this is not a
freak: on Gathering Storm it is the ordinary way an unattended run dies, and it
dies looking like a slow machine.

That screen also settled a question worth writing down. Gathering Storm's
`NaturalDisasterPopup` is already replaced by `GranColombia_Maya` on the
criterion `RuleSetInUse RULESET_EXPANSION_2`, which is true of every run here,
so pointing a second `ReplaceUIScript` at the same context is a race. The
replacement it declares is fourteen lines, and it opens with
`include("NaturalDisasterPopup")` — Firaxis using exactly the pattern above,
which is the best evidence available that the pattern is right.

**The race is real, and the later mod wins it.** The first attempt chained
through their file and hoped the race did not matter. It did: a verification
game on 2026-07-29 armed eight screens and not that one, with no
`autoclose_unarmed` line to go with it — the replacement had simply never been
loaded, because `GranColombia_Maya` sorts after `CivvisControl`. The fix is a
`<References>` entry naming that mod, which is soft (it orders the load when
the mod is present and is ignored when it is not) and is the same tag
`GranColombia_Maya` itself uses to sit after Expansion2. Loading last also
means the chained include picks up their comet-strike label rather than
discarding it.

**One more screen is a different shape.** Not every stopper is a popup
context: `PopupDialogInGame` sends every generic dialog through
`LuaEvents.OnRaisePopupInGame` to the `InGamePopup` context, which calls
`UIManager:PushModal` and whose input handler eats all input ("popups are
blocking!"). One context renders every generic dialog in the game, so
`InGamePopup` alone arms per *dialog* rather than per context: the open is
wrapped, the options are read, and the stopwatch runs only for a dialog that
may be ended. The wrapper has to be re-registered with `LuaEvents` rather than
merely assigned, because the shipped `Initialize` already handed the event its
own function; if that swap cannot be made, the dialog is never armed and the
screen behaves exactly as it ships. Closing goes through the shipped Escape
handler rather than a bare close, so the button's own callback runs.

**Which dialogs may be ended, and how that is known.** Two shapes, and the
answer is read off the data the dialog carries rather than guessed:

- **One button.** An acknowledgement — **UNIT CAPTURED**. Nothing is asked, so
  nothing is answered by ending it.
- **Any button tagged `_CMD_CANCEL`.** `PopupDialogInGame:AddCancelButton`
  writes `PopupDialog.COMMAND_CANCEL` into its option, and the shipped
  `InGamePopup.InputHandler` maps Escape to
  `ActivateCommand(COMMAND_CANCEL)` first and `COMMAND_DEFAULT` second. A
  dialog carrying a CANCEL has an explicit decline path written by its own
  author, and Escape runs that author's cancel callback — `nil` in every
  shipped caller, which is what dismissing without consequence means.

A dialog with two buttons and no CANCEL is a forced choice and is left exactly
as it ships. `tools/civ6_control/mod/dialog_escape_test.lua` pins all three
cases against option lists in the shape the shipped callers build.

⚠⚠ **The rule used to be the button count alone, and the reason it gave named a
screen that lives somewhere else.** It cited **raze or keep this city** as the
two-button danger. Raze/keep is `RazeCity.lua` with its own `RazeCity.xml`,
queued through `UIManager:QueuePopup` and holding its own input handler; it
never reaches `PopupDialogInGame`, so nothing here could touch it either way.
Meanwhile every shipped Ok/Cancel and Yes/No dialog — the ones written to be
declined — was refused by the count and sat over the map until the desktop
backstop or the 900-second watchdog. Every `PopupDialogInGame:new` caller with
a CANCEL is a confirmation of an action a person just took in a panel
(`UnitPanel`'s delete, `WorldInput`'s WMD launch, `GovernmentScreen`'s anarchy
switch, `GovernorAssignmentChooser`'s replacement,
`StrategicView_MapPlacement`'s pin), and this controller takes none of them
through a panel — it issues the operations directly. A confirmation reaching an
unattended seat is a dialog nothing was waiting on.

⚠ **And Escape is not a universal exit.** A leader conversation that asks a
question ignores every in-Lua rung and ignores Escape too — measured,
`cliclick kp:esc` left Gorgo's embassy request exactly where it was. A question
needs an answer, and there is nothing for a dismiss to do; that is what
`popup_clear.py`'s held click on the dialogue button is for. The rule above is
about generic dialogs, not about every screen.

⚠ **`screen:"InGamePopup"` names nothing on its own**, because one context
renders them all. The `autoclose` event carries a `buttons` field with the
dialog's command strings joined by `+`, so which generic dialogs actually reach
an unattended run is a census rather than an argument from shipped source —
which is how the old rule came to protect against a screen in another file.

A run's `Automation.log` says which screens armed (`autoclose_armed`, one line
per screen as the game loads) and every screen it has since closed
(`autoclose`, with how long it was up). The failure that has to be loud is
`autoclose_unarmed`: a replacement whose `include` did not land leaves the
context with no shipped code, and that does not look like a broken mod — the
announcement simply never appears, and the run reads as a quiet game rather
than a game missing a screen.

Measured on the verification run (`autoclose-verify`, 2026-07-29):
`TechCivicCompletedPopup` closed itself after 2.01s, 2.17s and 2.58s and
`BoostUnlockedPopup` after 2.20s and 2.23s, each `ended:true`, with the game
playing on through all of them. The overshoot past 2.00 is one frame at the
frame rate a loaded machine was managing, not drift.

### Two things about the in-game context that fail silently

- **`ContextPtr:SetUpdate` does not tick in a script-only in-game context.**
  The first controller drove its turn loop from a per-frame update, exactly as
  the shipped `MainMenu.lua` does. The result was a game that founded its
  capital, set its research, and then sat on turn 1 forever having emitted one
  turn record and no errors. The loop now runs from
  `Events.GameCoreEventPublishComplete` and friends, which also fixes a second
  problem: orders resolve over several frames, so a single pass at the bottom
  of the turn could not end a turn even if the update did fire.
- **`UnitOperationTypes` is not the list of unit operations.** It is a
  convenience table and it is incomplete: on this build it has no `SKIP_TURN`
  or `SLEEP`, while the database defines both.
  Reading a missing name off the enum yields `nil`, the guarded call refuses
  the order, and a unit that could have been told to skip blocks the end of the
  turn instead. Operations and commands are looked up through
  `GameInfo.UnitOperations` / `GameInfo.UnitCommands` and their resolution is
  reported at startup.

### A person's hotseat game plays like single player

`tools/civ6_hotseat.py` seats a person at seat 0 and CIVVIS everywhere else.
Two things, both only in an install for a game a person plays
(`HotseatCover`, `HotseatAutoStart`; `--no-cover` and `--keep-handover` turn
them off, and no other install carries them):

- **A cover over every turn that is not theirs** (`CivvisHotseatCover.lua`, an
  `AddUserInterfaces` context of its own). It is a popup, and popups are drawn
  in priority order (Loaders/PopupPriorityLoader_Base.lua:11-15). It takes the
  `PausePanel` slot, Utmost+2, which a hotseat game never fills
  (Panels/PausePanel.lua:77/:86): over the shipped hotseat backdrop (+1) and
  every screen a CIVVIS seat raises (High or lower, or not a popup at all,
  like the leader screens), under the hand-over (+3), the end screen (+4) and
  the game menu (+5), which Esc on the cover opens through the hand-over's own
  route (`LuaEvents.PlayerChange_OpenInGameOptionsMenu`). It goes up on the
  person's `LocalPlayerTurnEnd`, so it is up long before a CIVVIS seat's
  hand-over is pressed. Over it the hand-over shows only its menu button: the
  closer hides its dialog on the first frame and its "please wait" line, as
  PlayerChange.lua hides them itself (:61/:194, :172), and presses it on the
  shipped path.
- **The person's hand-over pressed for them** (`CivvisHotseatScreen.autoStart`
  in `CivvisControlAutoClose.lua`). The cover lifts on that press, which the
  shipped screen announces (`LuaEvents.PlayerChange_Close`, PlayerChange.lua:59),
  after the camera and zoom go back where the person ended their last turn
  and another seat's selection is dropped. As their turn begins (still under
  the cover) two things a CIVVIS turn leaves are cleared: the status lines on
  screen (Panels/StatusMessagePanel.lua drops gossip at a seat's end of turn,
  :317-320, but keeps combat and other plain lines their full 7 s, :10/:254,
  and rollover gossip has no end of turn after it), which are hidden; and an
  emergency screen (XP2 WorldCrisisPopup.lua, raised for whoever is local,
  :43-45, queued at :221, not a screen the closer serves) queued since the
  person's turn ended, which is taken off the queue: it opened on their turn
  with the CIVVIS seat's view, and its OK accepted the emergency for them
  (:287-292). Their own emergencies still open from their notification (:404).
  One `hotseat_left_behind` record says what went. ⚠ Tests only
  (`hotseat_cover_test.lua` 10).

⚠ **A popup queued under a higher one is held hidden, and a hidden context
does not tick.** That is why the shipped hotseat background asks for
`AlwaysVisibleInQueue` (HotSeatBackground.lua:27), and it is why a cover
alone would stop the game: an announcement holding the engine's event lock
(`ExclusivePopupManager:Lock`, PopupManager.lua:52-61) under it would never be
closed. So in a cover game every screen the closer serves (but the hand-over
and the end screens) queues itself `AlwaysVisibleInQueue` on a CIVVIS seat's
turn (`CivvisCoverQueue`, a `UIManager` proxy in that shim; `--no-cover-queue`
turns it off for diagnosis). Two of those screens ask before they queue
(`UI.CanShowPopup`: HistoricMoments.lua:163, BoostUnlockedPopup.lua:257) and,
told no, keep the announcement in a list of their own until `Events.UIIdle`.
Under the cover the answer was no for the whole of a CIVVIS seat's turn, so the
announcement waited there and opened on the person's next turn: live 2026-11-27
(`hotseat-20261128T031456Z`), five seats' first Historic Moments came one after
another at the start of the person's turn 2, each drawn as the person's own
empty timeline. On a CIVVIS seat's turn in a cover game those two screens are
now told yes (`CivvisCoverQueue.installAsk`, a `UI` that answers that one
question and reads every other name through), so they queue themselves and are
closed under the cover like the rest. ⚠ Tests only so far
(`hotseat_cover_queue_test.lua` 2b). The cover's own clock is the backstop: a seat's
hand-over pause still standing 1.5 s in is pressed by event
(`LuaEvents.CivvisHotseatStartTurn`), which reaches a hidden context. A seat
quiet for 90 s, a CIVVIS seat's turn standing 240 s however its controller
beats (`HotseatCoverLongSeconds`, `yield_long`: a controller past its forfeit
ladder still stamps every pass, so `quiet` never grows on that wedge; the seat
watch below forces such a turn at 180 s and two retries fit before 240), 180 s
with no seat active, or the person's own turn waiting 10 s makes the cover
stand aside for that turn (`hotseat_cover`, reason `yield_*`, the lift record's
`seat_turn` the seconds that turn had stood), and the harness's screen rescue,
which does not read the screen while the cover is up, sees the game again.
600 CIVVIS seat turns on this Mac took 0.5-36 s. ⚠ `yield_long` is tests only.

**A seat's defeat on a CIVVIS turn keeps the cover.** Hotseat shows any human
seat's defeat to whoever's turn it is (EndGameMenu.lua:1012-1013), and the
screen's Next Player only closes it (:304-318): the CIVVIS seat's turn under it
goes on. The cover used to lift for every end screen, which left that seat's
own map, HUD and units on screen, and clickable, from Next Player to its end
of turn. Now a CIVVIS seat's defeat (`Events.PlayerDefeat`) shown on a turn
that is not a person's keeps the cover queued under the end screen (which is
above it and is read and pressed as it ships): one `hotseat_cover_kept` record,
the person's own volumes while it is up, no stall clock (the screen holds the
game until Next Player and is in plain sight), and the turn still covered after
it closes. A person's defeat, a win (`Events.TeamVictory`) or an end screen
whose defeat is not known lift the cover as before.
**And the screen does not stand there (#6076).** It holds the game's events
until it is closed (EndGameMenu.lua:1024 `UI.SetPauseEventID( eventID )`). In
the gated check game `crash-p4-fa` (2026-11-28) seat 1 was eliminated on seat
5's turn and the screen stood five minutes with nobody to press it; in a
person's game the person would have seen it over the cover and had to press
Next Player (or One More Turn, with Main Menu beside them) before CIVVIS
played on. Now, on a turn that is not a person's, a CIVVIS seat's defeat
screen is closed by its own Next Player (`OnNextPlayer` :304-318) once its
movie is over and 8 s have passed (`HotseatDefeatSeconds`;
`hotseat_defeat_closed`); a person's defeat, a person's turn and a victory are
left as they were. ⚠ Tests only (`hotseat_returned_turn_test.lua` 4b,
`hotseat_cover_test.lua` 8b). A check game makes a defeat on purpose with the
diagnostic key `HotseatDiagLoseSeat` (`HotseatDiagLoseTurn`, default 1; set by
no launcher of a person's game): first thing in that CIVVIS seat's listed turn,
while it holds no city, it deletes every unit it has (UnitPanel.lua:2735/:2757,
`UnitCommandTypes.DELETE`) and the engine eliminates it (record
`diag_lose_seat`; `stand_in_test.lua` 6e).

⚠⚠ **Measured 2026-11-27/28: a cover that lifted on the frame after Next Turn
ended two of the owner's games.** For a frame or more after
`LocalPlayerTurnEnd` the game can still read the person's turn as active and
unpaused, and the cover's "their turn is running" rule lifted it 38 ms and
18 ms after their end of turn (`hotseat-20261128T045523Z` turn 33,
`hotseat-20261128T062253Z` turn 18). With the HUD live under the pointer a
second click un-ended the turn (ActionPanel.lua:535-537,
`ACTION_UNREADYTURN`): the same turn began again 164 ms and 94 ms after its
end, the hand-over was pressed a second time by the backstop (`again:true`),
and Civ VI was gone within ten seconds both times (a SIGSEGV on record for the
first). The cover now holds from the person's end of turn until a turn-begin
event says whose turn it is; a turn that still reads theirs
`HotseatCoverLingerSeconds` (5) later, with no event, is theirs after all.

⚠⚠⚠ **The same crash came a third time with that fix and nobody at the
mouse, and the engine's own log names the un-ender** (`live-6p-20261128T0819Zg`,
the gated stand-in, turn 6; Civ VI's `net_message_debug.log` kept in
`~/civvis-civ6-runs/hotseat/findings/crash/`):

    GameCore SEND: UnitOperation: Unit=262146 ... UNITOPERATION_MOVE_TO, dest: 46, 23   (twice)
    GameCore SEND: UnitOperation: Unit=196608 ... UNITOPERATION_MOVE_TO, dest: 46, 23
    GameCore SEND: PlayerTurnComplete: ePlayer=0, eReason=0xb6fa1284
    GameCore RECV (0): PlayerTurnComplete: ePlayer=0, eReason=0xb6fa1284
    Player 0 set TurnActive 0, TurnActiveCount: 0
    Player 0 Unit 262146 has movement remaining after completing automation.  Attempting to turn active player.
    AppRequestTurnUnready: Player 0, eRequestType: 83914202
    Player 0 set TurnActive 1, TurnActiveCount: 1
    GameCore SEND: GamePaused: gamePaused=1

The ENGINE handed the turn back: one Scout took the plot, the other stopped
one plot short with movement left, and after the plain turn complete
(`0xb6fa1284` is the code of every plain end of turn; SHIFT+ENTER's
`UserForced` is `0x720b6468`) the seat was made active again, as single player
gives a turn back to a unit needing orders. In hotseat that seat's turn then
BEGINS AGAIN (`LocalPlayerTurnEnd` and `LocalPlayerTurnBegin` for the same
seat and turn, no other seat's begin between: the same frame there, 94 ms and
164 ms apart in the owner's two games), PlayerChange.lua builds its hand-over
again (BuildTurnControls :121-140, `SetPause(true)` :125, and the game really
paused), the closer took it for a retry of a press already made (2 s), the
cover's backstop pressed it at 1.5 s, and the crash report's capture time
(02:21:29.228) is 0.1 s after that press (`again:true`, relay 08:21:29.128Z).
Every turn handed back in a cover game this night crashed (3 of 3); the two in
the self-play duel `selfplay-duel-20261127T0654Z` (no cover, no
`--fast-turns`, the dialog's 2 s retry) did not. Which step is fatal was not
isolated: five check games that sent walks and an end of turn in one pass on
purpose, forced and plain (`crash-g1`..`g5-legacy`), were never handed back,
so the engine's condition is narrower than "a walk in flight". The owner's two
games cannot be pinned the same way (their net logs were overwritten by the
next launch); they have the same signature, their seat's last walks were 14
and 17 s before the end (`~/civ-record/meta/events_raw.jsonl`), and the
recording of the turn-18 game shows the pointer on the map, not on NEXT TURN.

So now, hotseat only (#6072):

- **a turn handed back is not handed over again**
  (CivvisControlAutoClose.lua `CivvisHotseatScreen.onBuild`, in place of the
  shipped `BuildTurnControls`, which PlayerChange.lua's `OnLocalPlayerTurnBegin`
  :89 calls by name): no pause, no dialog, no press; the "please wait" screen
  the end of turn raised (:93-106) is closed at once by the shipped Start Turn
  (`OnOk` :54-64), and `hotseat_turn_returned` says so. The cover lifts for a
  person's turn (`hotseat_cover` reason `person_returned`, no camera move, no
  backstop press); a CIVVIS seat's stays covered and its agent holds every
  unit with movement left before ending again (`turn_returned_units`,
  told through `ExposedMembers.CivvisTurnReturned`);
- **no hotseat end of turn goes out in the same breath as a walk**
  (`end_turn_settle_hold`: 0.15 s behind the last MOVE_TO or SWAP, 20 holds a
  turn at most): the turn-6 stand-in's walks and end went out in one pass;
- **nothing of ours requests an unready any more**: the stand-in's step and
  the seat watch both re-send a dropped turn with SHIFT+ENTER's request.
  Nothing of ours calls the action panel's `DoEndTurn` (whose first act is
  that unready, ActionPanel.lua:535-537), and after setup the harness never
  presses a key or clicks for a person's seat (its popup rescue clicks NEXT
  TURN only for a stalled CIVVIS seat, never under the cover;
  `civ6_hotseat.py` `rescue_popup`/`end_stalled_turn`). The action panel itself is not
  wrapped: the cover takes every click and key from the person's end of turn
  on (#6065), and a turn handed back is now harmless.

`HotseatReturnedTurn` (`legacy`: the old hand-over; `press`: pause kept, pressed
as a first press) is a diagnostic for crash check games only; no launcher sets
it.

**Made on purpose and seen live (#6076).** The hand-back is a person's
everyday go-to order: a unit with a QUEUED multi-turn walk finishes it when its
player ends a later turn, and one that arrives with movement left hands the
turn back. The stand-in does it on purpose in a check game
(`HotseatDiagWalkTurns`: on a listed turn one land combat unit is sent to a
plot the pathfinder reaches next turn, `UnitManager.GetMoveToPathEx` `turns`,
with a last leg shorter than its moves over open plots; the unit then gets no
order of ours; `HotseatDiagExploreTurns` sets a Scout exploring;
`HotseatDiagLinger` keeps the handed-back turn open N seconds for screenshots;
records `stand_in_diag_order`, `stand_in_diag_before_end`, `stand_in_diag_linger`).
Gated six-seat games, all with `--fast-turns`:

| run | reaction | hand-backs (engine: `Attempting to turn active player`) | result |
|---|---|---|---|
| `crash-h1-walk` | safe (#6072) | 2 (turns 4, 7) | ran to turn 16; no `GamePaused`, no `again:true` |
| `crash-h2-walk-fa` (`--fast-animations`) | safe | 3 (turns 4, 7, 13) | ran to turn 16; no `GamePaused`, no `again:true` |
| `crash-h3-explore` | safe | 2 (turns 9, 12; the exploration recipe found no Scout to start) | ran to turn 16; no `GamePaused`, no `again:true` |
| `crash-c1-legacy` | legacy (the old hand-over) | 1 (turn 4) | `GamePaused: gamePaused=1`, backstop `again:true via cover` at 10:17:45.659Z, Civ VI dead at 10:17:45.717Z: SIGSEGV on a TBB worker, the same three frames as the night's crashes |
| `crash-c2-press` | press (pause asked, pressed on the next frame) | 2 (turns 4, 7) | ran to turn 16; the pause never reached the engine (no `GamePaused`) |

So the fatal step is the second hand-over's pause reaching the engine
(`GamePaused=1`) and its release 1.5 s later by the cover's backstop; whether
the pause or that press path is the lethal half is not separated (the
self-play duel's two hand-backs, paused 2 s and pressed by the dialog with no
cover, survived). With #6072 nothing is paused. The screenshots taken during
the held-open hand-back (`crash-h2-walk-fa/evidence/handback/`) show the
person's map with the HUD, no cover, no Start Turn dialog, the unit that
arrived selected (Warrior, movement 1/2) and NEXT TURN; the stand-in's next end
went through and the next seat began. Not seen: a real person's click or key
on that turn (no person played these games).

Six ordinary gated 15-turn games on #6072 (`crash-p1-ft`..`p3-ft` with
`--fast-turns`, `crash-p4-fa`..`p6-fa` with `--fast-animations` too; p4 ended
at turn 10 on an unrelated defeat screen) had no hand-back, no `again:true`
and no crash, and held 45-62 ends a game behind a walk with no slower round.
To look for one in any run: a `hotseat_turn_returned` record, a seat's `begin`
twice for one turn, or `again:true`; and, before Civ VI restarts,
`Attempting to turn active player` in `net_message_debug.log`.

**The cover is quiet, and says about how long** (`HotseatCoverSound`,
`HotseatCoverTimer`; `--cover-sound music|silent|all`, `--no-cover-timer`).
The cover hid pixels only: a CIVVIS seat's units, fights, chimes and voice
lines were heard through it. While it is up over a turn that is not the
person's, the script turns the sound buses that carry them to 0 the way the
shipped end screen silences the music around its movie (EndGameMenu.lua:434-435
`Options.SetAudioOption("Sound", "Music Volume", 0, 0)`, restored at :452):
`music` (the default) turns down SFX, Ambience and Speech and lets the
soundtrack play on, `silent` turns down Master. The last argument 0 is never
the 1 that Options.lua:225-229 passes under "Confirm clicked: set audio
system's .ini to slider values", so nothing is saved. The volumes are the
person's again when their turn begins (before their hand-over is pressed),
while the game menu is open over the cover (its Options screen reads and can
save them), on every lift, and when the context shuts down; a bus the person
keeps at 0 is never touched. Each change is one `hotseat_cover_sound` record
with the first bus's volume before and the game's own reading after. The bar
under the seat's name counts the CIVVIS seats down, not the whole wait: the
cover times each seat's turn (its `LocalPlayerTurnBegin` to its
`LocalPlayerTurnEnd`, by `UI.GetElapsedTime()`), the moment before each, and
the stretch from the last seat's end to the person's turn (the rollover and
their hand-over), and keeps the last five of each. Time left = what is left of
the seat playing now (never less than nothing: a seat that runs over holds the
count until the next one starts) + each seat still to come + that last
stretch, each a recency-weighted mean with nothing counted above twice its
median (`CivvisHotseatCover.typical`), worked out again every frame. The line
reads "3 of 5, about 6 s", and "Any moment now" only once no seat is left; the
bar is the share of the wait gone by that reckoning, only ever forward, and
near the end as the person's turn comes back. Before any seat's turn is known
(the first seat of the first wait, a wait joined part-way) it sweeps; a seat
with none of its own yet is taken to be like the others. What the game menu
was opened over, and the end of a wait the cover stood aside in, are not
learned from. Both `hotseat_cover` records carry `at` (the UI clock, as the
seats' `end_turn_wait.ui_now`); the lift record also `waited`, `estimate` (the
count at the wait's start), `timed`, `seats`, `took` (each seat's turn,
`seat:seconds`) and `said` (the time left shown as each seat began), enough
to replay the countdown from a live game. `hotseat_cover_wait_test.lua`
replays the live game of 2026-11-27 (hotseat-20261128T031456Z) and a 118-turn
self-play through it and through the whole-wait estimate it replaced: in the
live game, mean error of the time left 0.87 s against 1.45 s at the seat
changes, 1.07 s against 1.70 s over all frames, and no "Any moment now" with
time to go (6.4 s of it before). ⚠ The countdown is tests and replay only, not
yet seen in a live game (2026-11-28). A seat that runs far over no longer holds
a count that is not true: from `HotseatCoverSlowSeconds` (10) and twice its
usual turn (any time, with none on record) the line reads "N of M, taking longer
than usual" until that seat ends, and the lift record's `slow` lists the seats
it said so of (`CivvisHotseatCover.slow`; `confirm-deals-1210Z` seat 1 played
64.4 s under "1 of 5, about 4 s", its lift record `said` 4.2 as it began; every other one of 2,963 CIVVIS seat-turns that
night was under 10 s). The bar keeps its rule. `hotseat_cover_test.lua` 9b. ⚠ Tests
only, not seen in a live game (2026-11-28).

**The person keeps their own map instead** (the see-through wait,
`HotseatSeeThrough`; asked for by the owner 2026-11-27: "continue looking at my
civ and move the map around and just have the ai take its turn in the fog"; on
by default in every person's covered game since 2026-12-03, owner: "default for
playing against civvis should be me being able to see my map during the opps
turns"; `--no-see-through` gives the dark cover).
The cover stays up exactly as above, same place in the queue, same clocks and
stand-asides, and draws one bar over the game's top bar; the rest of the screen
is the game's own map, made the person's. What the engine does, each seen in a
live game on 2026-11-28 (`~/civvis-civ6-runs/hotseat/see-through-20261128T2226Z/evidence/`):

- *Whose fog.* The map is drawn for the engine's "local observer", which is not
  the local player. A UI context can only read it; the setter is the gameplay
  side's (`PlayerManager.SetLocalObserverTo`, Debug/Map.ltp:54), offered through
  `ExposedMembers` by a gameplay script installed only with the see-through wait
  (`CivvisHotseatObserver.lua`). Fog, minimap and unit flags follow it at once.
  The engine makes the next seat the observer at every seat change (by the time
  `LocalPlayerTurnEnd` is raised) and it then holds for that seat's turn. So the
  gameplay script is told whose fog to keep (`hold`, from the start of the
  person's own turn to the end of the wait) and puts that seat back itself at
  every moment of a turn it hears, on its own side, before the UI is told of
  the seat change; the cover sets it back too, at every turn end, seat change
  and turn begin, at every other turn moment the UI hears, and on any frame
  that reads another seat. Until 2026-12-05 only the cover did, at the three
  turn events and four times a second, and what the engine drew in between
  was a CIVVIS seat's map (the owner, playing: "during not my turn i can
  sometimes see the actions of the other civs through the map").
  `AutoplayManager.SetObserveAsPlayer` does nothing outside autoplay, and the
  UI's `Game.GetLocalObserver()` answers the local player throughout.
  ⚠ Never `PlayerManager.SetLocalPlayerAndObserver` for this: one call of it
  from the gameplay side took a seat out of the hotseat rotation for the rest
  of the game (seen live 2026-12-05, st-probe-20261206e: seat 3 never played
  again after turn 11). ⚠ And never the observer changed away and back from
  the UI side to "refresh" the picture: asked between two frames, the other
  seat's map was drawn for a frame (st-bench-20261206f, turns 4 and 13).
- *Which units.* The observer decides the fog; it does not alone decide which
  units are drawn. The game shows a unit the moment the seat that is PLAYING
  comes to see it: the unit a CIVVIS seat's city finishes as its turn ends, a
  barbarian that rides up to that seat's land and attacks while the round
  turns over (the last seat is still the local player then). Nothing takes it
  off the screen until the observer changes, so with the fog held on the
  person it stood, walked and fought on their unexplored map until a seat
  change or their own next turn (st-bench-20261206h: each of the three units
  the last seat built in 20 turns, drawn from the end of its turn to the
  person's next turn; st-bench-20261206i: barbarian riders and their fights
  from turn 8, some still standing in the person's own turn). A unit that
  only moves where the playing seat already sees it is not shown again. No
  call hides a unit's model (`SimUnitSystem` has none, and the UI's
  `UI.AddTemporaryPlotVisibility` is the fog's). So the gameplay script marks
  the picture stale when another seat's unit comes into view, onto the map, or
  replaces its 3D model on a plot the held seat does not see
  (`Events.UnitVisibilityChanged`, `Events.UnitAddedToMap`, visibility-changing
  `Events.UnitMoved`, `Events.UnitTeleported`, `Events.UnitEmbarkedStateChanged`,
  `Events.UnitUpgraded`, `Events.UnitFormCorps`, `Events.UnitFormArmy`,
  `Events.UnitCaptured`, `Events.CombatVisBegin`), and at its next
  `Events.GameCoreEventPublishComplete` makes the observer the playing seat
  and the held seat again in one step (`refresh`): both changes reach the
  screen together and the unit is gone. The cover also notifies the gameplay
  side while the see-through glass is up (`waiting(true)`) so transitions where
  `Game.GetLocalPlayer()` still answers the held seat (between
  `LocalPlayerTurnEnd` and `LocalPlayerChanged`, and single-human AI/Barbarian
  rollovers) still refresh via an alive non-held fallback seat, and requests
  one end-of-wait `sweep` on `onTurnBegin()` if any unit remained pending,
  capped, or slipped. ⚠ That step makes the game tell the
  screen of every unit the playing seat sees, and those come back as units
  shown where the held seat sees nothing: taken as news, each refresh asked
  for the next, one a publish, about 90 a second (st-bench-20261206j: 8,150
  to 9,875 refreshes in each wait, the round held until the cover stood
  aside after 92 s, the camera off the person's plot on every frame; the
  owner saw it as "upper left screen flicker"). So a unit marks the picture
  stale only where it has not already marked it (`told`, by owner, id and
  plot; cleared whenever the held seat is put back by `keep`/`hold`, on every
  local-player or turn-owner change, and on `UnitMoved`/`UnitRemovedFromMap`/
  `UnitTeleported`/`UnitCaptured`; never applied to model-creation/replacement
  events), and each active seat / turn owner is given up to 24 refreshes so
  mid/late-game AI and Barbarian rollovers never starve behind the last CIVVIS
  seat's count.
  The temporary observer can synchronously list units that were never
  marked. The return to the person already refreshes these. A visibility
  report corrected by a hide before publication no longer asks for another
  redraw. New models and other units with outstanding reports still do.
  Visibility lookup fails closed if `PlayersVisibility[held]` throws on an
  existing unit.
  Seen live 2026-12-05 in one game with the refresh on in odd turns and off
  in even ones, the camera of the wait on the last CIVVIS seat's capital
  (st-bench-20261206k, 24 turns, 60 fps): off, something stood over the fog
  in 173 of 2,015 frames (8.6%), a unit for 0.1 s or longer in 5 of 12
  waits, the longest 0.72 s and on into the person's turn; on, in 27 of
  2,634 frames (1.0%): one unit for 0.17 s (it walked in while the round
  turned over, gone as the person's turn began), the rest single frames;
  4 to 12 refreshes a wait, none capped, no stall. ⚠ What is left, and what
  the refresh costs: for one frame just after a seat change the parchment's
  own drawings (a sea monster) can be drawn where the standing picture has
  none, at 7 of 36 seat changes with the refresh off and 14 of 36 with it
  on. No terrain and no unit of another seat was in any such frame. (Read
  as the fog being built anew at a change of observer, the refresh being two
  more of them; not proven. None at 57 seat changes of st-bench-20261206h,
  another map and zoom, before there was a refresh.)
- *Whose camera.* The game moves it to every unit a turn auto-selects
  (ActionPanel.lua:643-648, :661), to each seat's own place at every seat
  change, and wherever setting the observer puts it. The auto-selection is
  switched off for the wait with the game's own option (ActionPanel.lua:657,
  set the way Options.lua:245 sets it, and put back to the person's saved
  choice before their turn). Against the other two only one call held:
  `UI.LookAtPlot(x, y, zoom, 0.0, true)`, the form NaturalWonderPopup.lua:178
  uses, which puts the camera there at once. `UI.LookAtPosition` and
  `UI.FocusMap` (MinimapPanel.lua:847, :863) only ease back, and at five seat
  changes a second the map was away for 45% of the frames of a wait.
  `UI.SetLookAtTimeScale` changed nothing. So with nobody's hands on it the
  camera is held on the plot under the person's view (the view settles on that
  plot's centre as their turn ends).
- *Whose hands.* Nothing under the cover may be clicked, so the cover has no
  control over the map (a Box that consumes the mouse keeps every mouse message
  from the script's handler) and its struct input handler moves the map itself:
  the wheel and a left drag with WorldInput.lua's calls (:1454-1465, :520-578),
  the arrow keys and the screen edges by moving its own focus (`UI.PanMap`,
  :309, did nothing from this context). The hand-over, queued above the cover
  for most of a wait, passes its input on while the cover is see-through
  (PlayerChange.lua:33 consumes everything).
- *Yield icons on discovery.* When the person's resource layer shows a
  newly researched deposit, the map can still carry its old yield icons.
  `WorldViewIconsManager.lua` lines 292–305 and 362–411 update the resource
  on research. `WorldView/PlotInfo.lua` lines 525–568 wait for a separate
  plot update. In a see-through game, `CivvisHotseatView.lua` uses the
  visible icon to request one refresh of that plot after publication. It
  waits for the person's own turn, checks visibility and research again,
  then reads the same `GetYield` amounts as `PlotToolTip.lua` line 802.
  It leaves the player's show-yields preference alone. Covered by
  `hotseat_yield_icons_test.lua`.
- *What is the person's is drawn* (since 2026-12-08; owner 2026-12-07: "ensure
  we can see our own map during hotseat playtesting"). Until then the wait
  showed the land, the fog and the units, and none of the layers over them.
  The banners, flags, resource icons and map pins are built for the LOCAL
  PLAYER, which through a CIVVIS seat's turn is that seat. Now, where the
  see-through wait is installed, four shipped contexts (UnitFlagManager,
  CityBannerManager, WorldViewIconsManager, MapPinManager) run behind one
  script, `CivvisHotseatView.lua` (`ReplaceUIScript`, no LoadOrder), that loads
  the shipped one unchanged and, in that context's own globals only:
  answers `Game.GetLocalPlayer()`/`GetLocalObserver()` with the seat whose
  fog is held (`ExposedMembers.CivvisView.seat`, named by the cover with the
  hold, `publishView`); calls the shipped `LocalPlayerChanged` handlers
  ("hide everything, the engine will tell us again") only when the seat the
  layers draw changes, not at every seat change; and, while that seat is held
  over another's turn or while `ExposedMembers.CivvisCoverGlass` is already up
  (covering the `LocalPlayerTurnEnd` → `LocalPlayerChanged` gap), clamps every
  visibility event two-way to the held seat's own sight: never above it (no
  fogged rival unit flags, cities, districts, plots, improvements, or resources;
  foreign selections, wonder reveals, lens toggles, and unseen rival combatants
  in `CombatVisBegin`/`CombatVisEnd` dropped), and never below it when a
  temporary foreign observer reports `HIDDEN`/`REVEALED` for the person's own
  live units, cities, districts, or visible/revealed territory.
  A temporary observer's hide starts a fade in `UnitFlagManager.lua`.
  Own live units and already visible rival flags stay steady while the person
  still sees them (while dead, delayed-death, or removed units still hide
  immediately). The usual position and stack updates run.
  CIVVIS seats occupy Human slots, so `UnitFlagManager.lua` also dims
  their flags on spending movement. While the view is held, only the
  person's own flags show readiness that way.
  In `glassUp()`, the cover syncs the hold (`holdSync()`) before running
  `glassEnforce()` so armed layers and the minimap stay visible even if a wait
  starts with `holding == nil`, and on `LuaEvents.CivvisCoverGlass(false)`
  armed flag and banner contexts perform a lightweight mismatch-only reconcile.
  Each context reports when it is armed (`ExposedMembers.CivvisView.armed`).
  The cover keeps only armed layers on screen (`GLASS_VIEW`). If only the
  unit flags are armed in `BannerAndFlags`, it checks both children and
  verifies the city layer is hidden. A failed check hides the group. The
  minimap's picture is the engine's, drawn with the observer's fog; its panel
  sits in the HUD with the CIVVIS seat's panels, so those are hidden and
  moved below the window one by one (`GLASS_HUD`, by `GetChildren`) and the
  group itself is not. The record as the cover comes down names what stayed
  (`view_drawn`) and each context's counts (`view_counts`: built again /
  seat changes let pass / events lowered / dropped, plus the number of
  fades prevented for the unit flag context). Tests:
  `hotseat_view_test.lua`, `hotseat_see_through_test.lua` sections 6–9.
- *What is not drawn.* The HUD groups InGame.lua:161 bulk-hides, the diplomacy
  ribbon, the banners and flags (built for the local player) and the shipped
  hotseat backdrop's image are kept hidden, checked every frame, and shown as
  the cover comes down; the top bar stays under the cover's own bar, because
  CIVVIS's clock ticks in its context. So is every other layer of
  `WorldViewControls` (InGame.xml:17-32): the resource and improvement icons
  (WorldViewIconsManager.lua:369-370 rebuilds them at every seat change for the
  UI side's observer, which is the local player), the district icons, the plot
  buttons, the tourism banners and the map pins. Left showing, they stood on
  every plot the CIVVIS seat had revealed, over the person's fog. They are
  named one by one, because a closing screen's `BulkHide(false)` shows the
  groups again (InGame.lua:168-169); for the frame that takes to undo, the
  three hidden groups are also drawn far below the window (`GLASS_OFFSTAGE`). A screen a CIVVIS seat queues is moved
  far below the window as it is queued (`CivvisCoverQueue.stage`: a context
  drawn off the window still ticks, so it is closed as ever); a screen that
  nothing queues (the leader screens and the leader's own scene, an artifact
  to choose, a caught spy's escape) makes the cover opaque while it is up.
  ⚠ The leader's scene turns the popup queue off as it opens
  (LeaderScene.lua:131-133 `UIManager:DisablePopupQueue( true );`) and with
  the queue off no queued popup is drawn, the cover included: a CIVVIS seat
  that met another seat stood on the person's screen with the leader it met,
  in the opaque cover's place (st-bench-20261206h turn 18: 12 and 8 frames).
  While the cover is up (see-through or not) the queue is put back on at the
  scene's own signal, `LuaEvents.DiploScene_SceneOpened`, which this context
  hears after the scene's own handler, and looked at again on every frame
  and turn moment (`queueOn`). `DisablePopupQueue` is a plain switch, not a
  count (read back with `UIManager:IsPopupQueueDisabled()`: on, on, off reads
  off), so the scene's own "on again" as it closes changes nothing. Showing
  the cover's context instead (`ContextPtr:SetHide(false)`) does nothing while
  the queue is off (st-bench-20261206i: of 7 leader screens each way, the
  leader in every frame with nothing done or the context shown, the opaque
  cover in every frame with the queue put back on).

One `hotseat_see_through` record opens and closes every such wait (what the
person's hands did, how often the observer was set; and, for whose map was
drawn: `observer_kept`, how often the gameplay side put the person back
itself, `observer_heard` and `observer_frames`, how often the cover found
another seat's fog at a turn moment or on a frame, `units_marked` and
`units_refreshed`, the units the game began to draw where the person sees
nothing and how often the gameplay side told the screen afresh for them
(`units_echoed`: shown again by a refresh itself, not news; `units_capped`:
refreshes not made, a seat's 24 spent; ⚠ `units_refreshed` in the hundreds
is a refresh that feeds itself),
`queue_on`, how often a leader screen had turned the popup queue off, and
`camera_frames`, the frames that began with the camera more than a plot off
the plot it is held on, counted by plots across the seam of a wrapping map).
`hotseat_see_through_test.lua`,
`hotseat_cover_queue_test.lua` 3. ⚠ Seen live in six gated games as it was
built (2026-11-28: every CIVVIS seat played every turn, no seat's turn begun
twice, no `again:true`), and the camera hold as it stands now (settling on the
plot, the exact point after the person's own pan, the hold from
`Events.Camera_Updated` and the hand-over's frame, the cover's own panning) in
three more (2026-11-28 evening): with scripted wheel, keys, drag and clicks the
view moved and zoomed and the next wait began where the last left it; with no
input and a 60 fps recording (also with `--fast-animations` and
`--cover-sound silent`) the map was displaced 2-7 frames a wait (the
seat-change flash), apart from the person's own TechCivicCompleted popup drawn
for about half a second as their turn ended; with the flag off nothing changed.
A real person's hands, a CIVVIS leader screen under it, Esc over it and a turn
handed back are not seen.

**The CIVVIS seats' turns can run at the ladder's timescale, the person's never**
(`--fast-animations [N]`, off by default; `HotseatFastAnimations`, and
`--fast-animations-rollover`, `HotseatFastRollover`). The person's wait is
mostly the game animating what nobody sees: a fight holds its seat ~0.8 s even
with Quick Combat, walks hold the end of every turn. At a CIVVIS seat's own
`LocalPlayerTurnBegin`, with the cover up (`ExposedMembers.CivvisCoverUp`), no
game menu or end screen queued, the feature not stood down and, in the
person-facing install, a live harness, that seat's agent context commands the
console's `timescale N` (3 by default, the ladder's `debug-timescale-3`;
`CivvisClock.fastApply`). One engine scale serves the whole table
(`ExposedMembers.CivvisTimeScale`): every seat's context rebases its own
`CivvisClock` on it (`CivvisClock.follow`), and every clock that counts real
seconds divides by it: the cover's wait, bar, estimate and stand-aside clocks,
the hand-over's press, the HUD's pulse and peek, the screen closers' holds; the
seat watch and the harness run on the wall clock already. It goes back to 1,
each independently: when the last CIVVIS seat before a person ends its turn
(with the rollover key, after the game's own processing instead), at every
person's `LocalPlayerTurnBegin` (the stand-in's too) in every agent context and
in the cover, before a person's Start Turn is pressed and before the cover lifts
for them (each waits for it, up to a second), on every other lift (a stand-aside
at once), whenever the game menu or an end screen is over the cover, after every
load, and on any HUD frame of a person's turn that reads otherwise
(`fast_animations_guard`), where the HUD also compares the UI clock with the
wall clock and, finding it fast, forces 1 and stands the feature down for the
game, as a refused reset does. Records: `fast_animations` (`on`, `off`, `held`
with its reason, `loaded`, `reset_failed`, `apply_failed`, each with `ui` and
`scale`), `hotseat_scale_hold`/`hotseat_scale_unconfirmed`,
`hotseat_cover_scale`; `tools/hotseat_wait.py` turns the scaled UI clock back
into seconds and audits each person's turn from the cover's records.
`hotseat_fast_animations_test.lua`. ⚠ Tests only, not seen in a live game
(2026-11-28); whether the timescale changes the soundtrack's pitch or tempo
under the cover is not known.

**A stalled order queue holds a CIVVIS seat's turn 45 ticks, not a minute.**
A seat's follow-up orders wait in its per-unit queue, and a queue nothing
settles is given up after `OrderQueueMaxTicks` controller ticks of one frame:
the rest refused as `queue_stalled` (`orders_queue`, `why: stalled`) and the
turn ended as it always is. The ladder's floor is civ6_play's 240, about a
minute at the 0.23-0.27 s a tick ran in the hot seat games of 2026-11-27/28,
and a person sat that minute behind the cover: `confirm-deals-1210Z` seat 1
turn 14, 64.4 s, `waited: 241`. The other 2,246 queues of those 51 games
settled within the 30-tick grace that bounds each single wait
(`OrderQueueGraceTicks`): median 4 ticks, p99 15. So every hot seat table
writes 45 (`HOTSEAT_ORDER_QUEUE_MAX_TICKS` in `tools/civ6_hotseat.py`: the grace
plus one p99 queue, about 10-12 s at most per frame); the ladder keeps 240.
`hotseat_queue_floor_test.lua` (given up at tick 46, the end of the turn asked
on the same tick, the same record as at 241). ⚠ Tests only, not seen in a live
game (2026-11-28).

What held that turn: frame 0 moved a Warrior onto (7,33) and queued its
FORTIFY; frame 1 sent it onto (8,33), where the Scout stood with its own move
out, so the Warrior's move waited for the plot (`queue_move_departure_wait`).
The Scout left within the second (its `host_move` carries `t` 12:12:42; the
line reached the relay 64 s later only because the seat wrote nothing until
the give-up: a quiet seat's last line waits for its next). But the Warrior now
read as in an active host operation, most likely its frame-0 walk's own, which
Civ VI keeps active after the unit lands (the FORTIFY sent behind such a walk
rarely takes), and the drain's active-operation
guard, written for a follow-up of the queue's own previous row, held that row,
which has no expectation, unready on every tick; the departure wait's bounds and
the grace are only read for a ready row. In hot seat a first queued order
(a move waiting for a plot, a strike waiting for its war, or a concert waiting
for a deal) goes out behind a cancel of the leftover operation, as
`applyOrders` sends a first order. The CIVVIS verification ladder uses that
recovery only for a first walk waiting for its destination to clear. Its
ranged-departure orders still wait for genuine native operations. In both
controllers, any follow-up
still held only by its unit's operation at the grace is refused by name
(`queue_operation_unsettled`, with its own record). This does not reduce the
ladder's 240-tick ceiling for unrelated queue work. T9's Emperor duel
`civvis-t9-20261201T064039Z` saw departure waits and 241-tick queue stalls
on turns 130 and 172, with respective 36- and 30-second gaps in the journal.
The seat record reads the floor back (`order_queue_max_ticks`).
`hotseat_queue_stall_test.lua` runs the reproduced stall and a predecessor
that settles at the grace in both controller modes. Native post-rollout
counts are needed to measure how often this saves time.

**A decider that does not answer holds a CIVVIS seat about 20 s.** The mod polls
for a board's answer every two controller ticks (about 0.5 s) and, unanswered,
gives a replan frame up after `CombatFramePolls`, plays the newest earlier answer
after `OrdersWaitPolls` and its own fallback after `OrdersFallbackPolls`. The
ladder's 300, 600 and 1800 polls are about 2.5, 5 and 15 minutes; in the hot seat
games of 2026-11-27/28 every one of 3,546 boards was answered within 10 polls
(median 1, p99 2), so those budgets only ever wait for a worker that is
restarting or has been given up, and a given-up seat never reached its fallback:
the seat watch's 180 s (`SeatLongTurnSeconds`) ended each of its turns with
nothing played. Every hot seat table writes 40, 40 and 80
(`HOTSEAT_ANSWER_POLLS` in `tools/civ6_hotseat.py`); the ladder keeps its own.
`hotseat_answer_budget_test.lua`. ⚠ Tests only, not seen in a live game
(2026-11-28).

The test arrangement `--auto-human gated` puts a stub in the person's seat
(`HotseatHumanSeats` and `HotseatStubSeats` both list seat 0): the cover and
the pressed hand-over treat it as the person, but the closers act on its turn
(`CivvisHotseatScreen.personTurn`) and the HUD's seat watch ends its quiet
turns (`CivvisSeatWatch.watched`), because nobody is there. Run `cover-live-6`
parked on turn 1 behind the stub's own "Roman Empire Makes History" card: the
stub ignores UI pulses (`controller_clock` `standalone`) and hears only game-core
events, which stopped. A real person's seat is never closed for or ended.

**The stand-in plays its turn to the end** (`CivvisSeat.standIn`,
`CivvisControlAgent.lua`). Every check game wedged on the stub's turn:
`smoke-6p-20261128T0244Zb` turn 2 (one pass, `NO_ENDTURN_BLOCKING`, its end of
turn asked while the Historic Moments screens the CIVVIS seats had kept were
coming up, then ten minutes of nothing), `manual-live-1` and `manual-cover-1`
turn 5 (the Scout sent on a multi-turn `probe` the turn before refused SKIP_TURN,
FORTIFY, ALERT and SLEEP at turn begin, the forfeit ladder's three forced end
turns went inside two seconds, `wedged`). The common half: the stub heard only
game-core events, since the UI pulse turns a controller with no decision worker
away (`controller_clock` `standalone`), and a game waiting on its local player
publishes almost none. Now, on its own turn only:

- the stub takes the HUD's one-second pulse (`LuaEvents.CivvisControlPulse`,
  through the seat gate) and runs the ordinary loop on it, which answers the
  blocker and asks for the end of turn again;
- its turn opens once its units have their movement back, as a CIVVIS seat's
  does (`movementNotYetRestored`);
- after 4 s, every 3 s, it answers what the game says it waits on itself: ready
  units are held in place, one refusing every hold has its stale operation or
  queued path cancelled (`UNITCOMMAND_CANCEL`, UnitCommands.xml:36) and is held
  again, an envoy prompt is marked considered (CityStates.lua:452), any other
  blocker gets the ladder's answer, with a fresh pass each step (the loop can
  spend the ladder's two research or civic passes in the turn's first tenth of
  a second, while its requests are still refused); then the notification is
  dismissed and the end of turn asked with SHIFT+ENTER's request (ActionPanel.lua:1099,
  `UI.RequestAction(ActionTypes.ACTION_ENDTURN, { REASON = "UserForced" } )`);
- `stand_in_stuck` says in one record what still stands: the blocker and the
  answer, each unit still refusing (moves, activity, queued path, the engine's
  own refusal reasons from `CanStartOperation`), whether the turn is already
  sent, `UI.CanEndTurn`/`IsGameCoreBusy`/`IsProcessingMessages`, the screens up
  and the event locks they hold. On the first step and every 30 s after.

Only a test stub's context does any of this (`CivvisSeat.standsIn`:
`HotseatStubSeats` lists its seat and no decision worker plays it); a person's
seat has no agent context at all. ⚠ Tests only (`stand_in_test.lua`), not seen
in a live game. The first live check (one game on the Mac at a time, memory at
least 50% free, no `rustc` running):

    tools/civ6_hotseat.py --auto-human gated --players 6 --map Continents.lua \
      --map-size MAPSIZE_SMALL --agents holy,tourist,moonshot,siege,jack --turns 30

It works if `turns.jsonl` has a seat-0 row for every turn to 30 and the stub's
`…-p0/events.jsonl` an `end_turn_wait` for each of them. A `stand_in_stuck`
record is the stand-in stepping in: the turn should still end, with `forced`
above 0 in that turn's `end_turn_wait`. The same `blocker` and `refusing`
reported again 30 s later is the next thing to fix, and the record names it.
Neither record on a stalled turn means the stand-in never got its pulse.

**Its end of turn was being lost to the hand-over's pause** (2026-11-28). In
`live-6p-20261128T0405Z` (at 698089e4, before the stand-in above) the stub's
turn 3 stood fourteen minutes with NEXT TURN lit, and Civ VI's own
`Logs/net_message_debug.log` said why:

    Player 0 set TurnActive 1, TurnActiveCount: 1
    GameCore SEND: GamePaused: gamePaused=1
    GameCore SEND: PlayerTurnComplete: ePlayer=0, eReason=0xb6fa1284
    GameCore SEND: GamePaused: gamePaused=0
    GameCore RECV (0): PlayerTurnComplete: ePlayer=0, eReason=0xb6fa1284
    PlayerTurnComplete ignored due to game paused.

Start Turn releases the seat's own pause at once (`SetWantsPause(false)`,
PlayerChange.lua:229-230), and the game's pause is lifted by a `GamePaused`
message a moment later. The stub plays in a frame, so it sent its turn complete
in between. The engine dropped it, and `UI.HasSentTurnComplete()` kept
answering true, so neither the agent (`requestEndTurn` returns at that flag) nor
the seat watch (which left a sent turn to the engine) asked again. The earlier
wedges fit the same pattern (holds refused at turn begin, every later request a
no-op), but their net logs are gone. Three changes, all for the stand-in's own
turn unless said otherwise:

- while its turn is active, its seat gate stays shut until
  `GameConfiguration.IsPaused()` reads false. The shipped unit panel waits the
  same way after the hand-over closes (UnitPanel.lua:2843-2858);
- a step that finds the turn still active but reading as sent sends
  SHIFT+ENTER's request past that flag (`resent` in `stand_in_stuck`). (#6014
  unreadied it first where the game allowed; an unready of a turn the engine
  did take hands it back, see the crash above, so since #6072 it never does);
- for every watched seat, the seat watch asks again on a sent turn once it has
  stood its age limit (30 s for a stub, 180 s for any seat; `how` in
  `seat_stuck_end_turn`/`seat_quiet_end_turn`: `resent` or `end_turn`, never an
  unready since #6072). Within the quiet rule alone, a sent turn is still left
  to the engine.

Every seat-watch report and `stand_in_stuck` carries `game_paused`. A CIVVIS
seat's gate is unchanged: it asks for its end of turn only once its board is
answered, well after the game unpauses. ⚠ Tests only. In the first live check,
a `PlayerTurnComplete ignored due to game paused.` line in
`~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Logs/net_message_debug.log`
(rewritten at every launch, so read it before Civ VI restarts) means the gate
did not hold.

⚠⚠ **Measured 2026-11-27: the first cut killed the game.** It put the cover
ABOVE the hand-over (the EndGameMenu slot) and kept the hand-over drawn under
it with an injected `AlwaysVisibleInQueue`. In both live duels tried that way
(`cover-live-1`, `cover-live-2`) Civ VI exited within a second of a Start Turn
press, once on the CIVVIS seat's and once on the person's, with no crash
report, no minidump and the net log ending on `GamePaused: gamePaused=1`. A
control on the same Mac minutes later (`cover-control-3`, the old stub path,
no cover) played three full turns. The placement above is the change that
followed: the hand-over is never under another popup and never proxied. It
still needs its own live run (see the PR).

**The seat watch also ends a turn whose controller still beats**
(`CivvisSeatWatch`, `CivvisControlHeartbeat.lua`). It ended a seat's turn only
after 45 s with the controller's stamp (`ExposedMembers.CivvisSeatBeat`) not
moving, and the cover stands aside on the same stamp (90 s). But a controller
past its forfeit ladder keeps ticking on the HUD's pulse, so its stamp moves
every second, and the check games' stand-in wedged three times without one
seat-watch record (`smoke-6p-20261128T0244Zb` turn 2, ten minutes;
`manual-live-1`, `manual-cover-1` turn 5). Now the watch also counts how long
the seat's turn has stood, beat or no beat, the hand-over's pause not counted:
a test stub's turn standing 30 s (`StubTurnSeconds`; its turns take half a
second) and any watched seat's turn standing 180 s (`SeatLongTurnSeconds`;
600 CIVVIS seat turns on this Mac took 0.5-36 s) are reported as
`seat_stuck` (`why`: `stub_turn` or `long_turn`) and ended with SHIFT+ENTER's
`UserForced` request on the quiet rule's budget (every 20 s, six a turn,
`seat_stuck_end_turn`). A watched seat that is the local player while its turn
is not active for 60 s (`SeatBetweenSeconds`) is reported once a minute as
`seat_between`, and left alone: nothing in the shipped game ends a turn that is
not active. Every report now also carries `processing`
(`UI.IsProcessingMessages`), `ready` (the first unit still waiting for orders)
and `locks` (event locks the closers' screens hold). A person's seat is still
never watched. ⚠ Tests only (`heartbeat_test.lua`), not seen in a live game.
In the first live check (`tools/civ6_hotseat.py --auto-human gated --players 6
--map Continents.lua --map-size MAPSIZE_SMALL --agents
holy,tourist,moonshot,siege,jack --turns 30`), no `seat_stuck` or `seat_quiet`
in the run's `events.jsonl` is the good outcome. A `seat_stuck` with `why:
stub_turn` means the stand-in could not end its own turn in 30 s: its
`blocker`, `ready` and `locks` say why, and the `seat_stuck_end_turn` after it
says the watch asked. A `seat_between` names a turn sent but never handed on.

## The lobby a run sets up

**The map size IS the player count.** There is no separate player-count control on
the Create Game screen for the harness to set, and Civilization VI derives both the
majors and the city-states from the size. Straight from the shipped `Maps` table
(`Cache/DebugGameplay.sqlite`):

| `MapSizeType` | `DefaultPlayers` | grid |
|---|---|---|
| `MAPSIZE_DUEL` | 2 | 44×26 |
| `MAPSIZE_TINY` | 4 | 60×38 |
| **`MAPSIZE_SMALL`** | **6** | **74×46** |
| `MAPSIZE_STANDARD` | 8 | 84×54 |

74×46 is also the board CIVVIS' own exhibition and league games run on, so a Small
Civilization VI game and a CIVVIS game are the same size.

`docs/COMPETITIVE.md` pins the competitive lobby CIVVIS aims at, and its size line
is *"Firaxis-default map size and city-states for the player count"*. So a six-player
game is `MAPSIZE_SMALL`, and that is the default for `civ6_play.py` and
`civ6_civvis_climb.py`. Duel and Tiny were measuring two- and
four-player games against rules written for six.

| setting | value | why |
|---|---|---|
| map size | `MAPSIZE_SMALL` | six majors, Firaxis-default city-states |
| speed | `GAMESPEED_ONLINE` | the competitive lobby's speed |
| start era | Ancient | the competitive lobby's start |
| game modes | none | the competitive lobby disables all of them |

⚠ **`MapScript` in the baked config is ignored** — the FrontEnd context that would
read it never loads, so every game is whatever the Create Game screen defaults to.
Selecting the map on-screen was tried and reverted; see the comment in
`configure_and_start`.

**None of this is assumed.** The `seat` event reports the difficulty, size, speed
and player count the game actually generated, read from inside it, and `configured`
is false unless they match what the run asked for — so a misclick on the setup
screen shows up as a run that says so rather than as a Small result recorded under a
Duel heading.

### The leader is found and read back by its picker label (2026-11-18)

A requested leader (`--leader LEADER_X`, or `CIVVIS_SEAT_LEADER`) is verified on
the Create Game screen by the text the Choose Civilization field shows. That
text is not the leader's type. The picker lists the frontend `Players` rows by
`LeaderName` (`Base/Assets/Configuration/Data/SetupParameters.xml`, query
`Players`: `SELECT Domain, LeaderName AS Name, ..., LeaderType AS Value FROM
Players`), and a persona pack deletes the base leader's row and inserts its
own, so with the packs installed `LEADER_T_ROOSEVELT` reads "Teddy Roosevelt
(Bull Moose)" and `LEADER_QIN` reads "Qin (Mandate of Heaven)".

`tools/civ6_leader_labels.py` reads those rows and their en_US text from the
install into `data/civ6_leader_picker_labels.json`: 77 leaders, each with its
label, its LOC key and the files the row and the string came from.
`civ6_play.LEADER_PICKER_LABELS` is that table, and
`tools/test_civ6_play_leader_picker.py` fails when the two differ. Run the tool
with `--write` after a game update or on an install with a new pack.

A leader that still cannot be verified ends the launch instead of looping it.
After `LEADER_UNVERIFIED_ROUNDS` (2) setup rounds that fail on the leader,
`civ6_play.py` stops the game it launched, writes a summary whose `reason` is
`leader_unverified` (with `leader_asked`, `leader_label` and `partial: true`)
and exits with status 7. Status 5, "could not start a game from the main menu",
keeps every other cause, and any other setup row that will not verify keeps the
whole `BOOTSTRAP_ATTEMPTS` budget. The climb files the launch as it files any
launch that reached no board, so a seat that draws its leader per game moves on
within about a minute.

## The person-facing install (`civ6_hotseat.py --manual-lobby`)

`tools/civ6_hotseat.py --manual-lobby` is the hotseat game for somebody who is
not this project's operator. The person starts Civ VI and sets the Hot Seat
game up by hand (main menu -> Multiplayer -> Hot Seat -> make every player
CIVVIS should play Human, the first row is theirs -> Start Game); the harness
only installs the mod, reads `Automation.log` and writes orders.

**Screen-free by construction.** The flag sets `CIVVIS_SCREEN_FREE=1` before
`civ6_control` loads, and `civ6_control/__init__.py` then engages
`civ6_control/screen_free.py`: every module that clicks, types, captures,
reads the screen or moves a window (`macos_capture`, `macos_input`,
`macos_ocr`, `macos_window`, `popup_clear`, `vision`) imports as a stand-in
that refuses every use, and Pillow reads as absent. The decision workers
inherit the variable. Nothing needs Screen Recording or Accessibility
permission, Pillow, `swiftc` or `cliclick`, and nothing compiles a helper.
`tools/test_civ6_hotseat_manual_lobby.py` imports the harness and a worker that
way and runs a whole session against a scripted game, failing if a screen module
loads for real, Pillow loads, or a screen tool is started.

**Seats are discovered, not declared.** The install writes an agent context for
each of seats 1-5 whatever the lobby will hold (a copy of the ~750 KB installed
agent each; about 2.4 MB of Lua heap and 0.08 s apiece under stock Lua 5.1).
A declared count would have to match the lobby the person builds, and a
different count means a different file list, which Civ VI notices only at its
next launch (`Mods.sqlite` is an mtime index) -- a failure that reads as CIVVIS
not playing. A context whose seat is not a Human row never acts, because the
hotseat local player is always a Human row and each context acts on its own
seat only. The HUD then reads the lobby back once per game (`hotseat_lobby`:
every participating full civ, its slot, difficulty, leader, and the map, size,
speed and turn limit), and the harness starts one worker per Human row after
the first. What it says when the lobby does not fit: only the person is Human
(no CIVVIS seat), a Human row past row 6 (its turns wait for a person), or a
first row that is not Human. Civ VI's own `Modding.log` is read beside it, so a
Hot Seat game started without the mod (Civ VI was running when it was
installed) or a single-player game is named in one sentence with the fix.

**Inert without its harness.** The install sets `RequireHarness`, and four
copies of one `CivvisHarness` block (agent, screen closer, HUD, the person's cover;
`mod/harness_gate_test.lua` holds them identical) apply two rules:

- *Outside a hotseat game* (`GameConfiguration.IsHotseat()`, the shipped test,
  `ActionPanel.lua:1213`) the install is **dormant**: no agent context
  registers a listener; each replaced screen and the HUD load their shipped
  script and stop there -- no clock, no wrapped `UI`, no listener, no line.
- *In a hotseat game* it acts and writes only while the harness is **live**: a
  `harness` row under `HarnessRun` in the orders database whose `beat` (Unix
  seconds, rewritten every 2 s) is at most `HarnessFreshSeconds` (20) old by
  SQLite's own clock (`SELECT CAST(strftime('%s','now') AS INTEGER) - beat`).
  It is read at most every 3 s of `Automation.GetTime()`. `--stop` and Ctrl-C
  delete the row and a killed harness lets it go stale; either way every seat is
  a person's again within seconds, with its hand-over screen waiting for them.
  While live, a turn is CIVVIS's only on its installed seats.
- The person's cover (`CivvisHotseatCover.lua`, #5943) carries the same block: while live it covers CIVVIS's seats' turns and presses the person's own Start Turn exactly as for the operator; it never covers a seat that is neither the person's nor CIVVIS's.

The person-facing install also sets no Create Game default: `install.py` drops
the modinfo's `UpdateDatabase` of `CivvisControlConfig.xml`, leaving (without
the front lobby below) the InGameActions-only shape shipped DLC already have
(`DLC/ScoutCat/ScoutCat.modinfo`). The agent imposes no turn
limit (`MaxTurns` nil) and does not confirm a person's Exit
(`UserRequestClose`). The mod is removed only when Civ VI is not running; under
a running game it stays, inert, and the harness says how to remove it later.

**The front lobby (`--front-lobby`, off by default; the CIVVIS window passes
it).** With it the modinfo keeps a `FrontEndActions` block holding one
`ImportFiles` (LoadOrder 9999) of `MainMenu.lua`: this install's own shipped
script, byte for byte, with `mod/CivvisFrontLobby.lua` appended
(`install.front_menu`; no copy of the game's code is in the repository or the
bundle). `ImportFiles` is the one FrontEnd action besides the database updates
that loads on this build; it replaces a shipped UI file by name, as Workshop
mods do. The appended lines do two things, once: at the first show of the main
menu they call the shipped `OnHotSeat()`, so the game opens on the Hot Seat
setup page; and when the staging room is raised they turn the rows the game
filled with its own AI among seats 1-5 into Human rows named CIVVIS (the
shipped `OnSlotType` calls: `SetSlotStatus`, `SetMajorCiv`,
`Network.BroadcastPlayerInfo`). The person still chooses every setting and
presses Start Game, and may switch a row back. It writes what it did to
`Automation.log` (`CIVVIS_FRONT_LOBBY ...`, each line followed by a second
record that releases it: this build writes no `Lua.log`, and the game holds its
latest Automation record until the next), which the window reads to show only
the steps that are left. The first line names its install (`armed=`), so the
last session's lines still in that file are not taken for this launch's. It is left out, and the by-hand steps shown, when the menu
script is missing or is not the one the lines were written against.
`mod/front_lobby_test.lua` holds each of these, and that nothing in it raises
(an error at load would take the main menu with it).

**The quick game (`--quick-game`, with `--front-lobby`; the CIVVIS window's
first choice, "Quick game: it starts by itself").** The person presses nothing
in the game. The same hook is then appended to two more of this install's own
scripts, `Multiplayer/HostGame.lua` and `Multiplayer/StagingRoom.lua`, imported
the same way (`install.front_scripts`: all three or the plain front lobby).
Each copy runs in its own Lua state under a `Role`, and they pass the game
along by `LuaEvents.CivvisFrontLobby_Quick`: the menu opens the page; a second
after its page shows, the setup copy calls the shipped `OnConfirmClick()` (the
game's own default Hot Seat settings); the menu seats the rows; and, if every
CIVVIS row was seated, the room copy calls the shipped `OnReadyButton()`. Each
press is made once, only when the button is shown and enabled (so every block
the game puts on Start Game holds), only in the chain this launch's menu began
(a page the person opens again is theirs), and only within the same 20 minutes.
Whatever is not pressed is said (`confirm declined`, `start declined`) and the
window shows that step; a game that says nothing for 40 s gets the steps too.
The window's other choice, "I choose the map and my leader in Civ VI", is the
plain front lobby (played on the same build, `picker-mine-20261204T0049Z`).

**A player at the screen is not raced, by a key.** While a press is waiting
(1.0 s on the setup page, 1.5 s in the staging room) the copy listens on the
page's own input handler, and a key ends the chain there: `confirm declined:
the player is at the screen` (or `start declined`), nothing pressed, the window
on its steps. Seen in the real game on the setup page (2026-12-04,
`app-key-20261204T0101Z`: Return pressed as the page opened, the window on "Set
up your game" a second later, the rows still seated, the two buttons by hand,
8 turns). **A mouse click does not do this, and cannot from inside the page**:
both pages are a `ShellBGBox`, which `Civ6_Styles.xml` gives `ConsumeMouse="1"`,
so the box keeps every mouse message and the page's handler never hears it
(`app-touch-20261204T0023Z`: two clicks on the staging room's background after
`confirm ok=true`, and the game still started itself). The room copy asks for
mouse buttons too, which only a click outside the 1024-wide column can deliver;
the setup copy asks for keys alone. Nothing a player reads may promise a click.

`--front-seats 1,2,4` (the window's "Choose each seat" passes it when a row is
given to Civ VI's own AI) limits the rows it turns Human to those seats; the
rest stay the game's AI. With `--agents`, each row it seats is named for its
agent (`CIVVIS LeapOfFaith`, numbered when two rows share one, at most 32
characters; `install.front_names`); without, `CIVVIS n` by its place among the
rows (`CIVVIS` for a single one). That name is told to the hook for every row
and is also the name the seat claims in the game on its first turn
(`install.front_row_names`), so the staging room, the hand-over screens and the
score board say the same; before 2026-12-03 the seats renamed themselves
`CIVVIS jack n` there. Every seat keeps its context and worker:
the first whole round finds the rows left to Civ VI's AI, stops their workers
and says so, without the setup warning a row the person set to Computer by
hand gets.

It cannot ask the harness whether it is alive (the front end has no orders
database), so it is bounded by time instead: the install stamps `FrontLobbyAt`,
and at a first show more than `FRONT_LOBBY_WINDOW_S` (20 minutes) later, or
with no `os.time`, the menu is the shipped menu and no row is touched. So a mod
left behind by a crash can open the Hot Seat page unasked only within twenty
minutes of the Play that installed it.

| A hotseat install left in place, then | Before (`civ6_hotseat.py` install) | `--manual-lobby` install |
|---|---|---|
| (a) a single-player game | popup closers armed, standing down only because seat 0 is in `HotseatHumanSeats`, each writing `autoclose_armed` and a heartbeat a minute; `UI` wrapped; each seat context writing `loaded`; the HUD's seat watch armed | the shipped screens and HUD: no listener, no wrapper (`UI`, `UIManager`), no line; the person's cover context kept hidden |
| (b) a hotseat game, no harness | each installed CIVVIS seat's turn played (the fallback ladder after the order wait), its Start Turn pressed, its popups closed and its diplomacy answered; lines written; with #5943's cover, the screen covered from the end of the person's turn and their own Start Turn pressed | every seat is a person's: nothing closed, pressed, answered, ordered or written; no cover, no key taken, no camera or selection change, the hand-over's own text shown and the popup queue as shipped |
| (b′) a hotseat game whose harness stops or dies under the cover | — | the cover comes down within the freshness window (3 s after a stop deletes the beat, at most 23 s after a crash lets it go stale) and every seat is a person's again |
| (c) the front end | Create Game defaults rewritten: difficulty, speed, map, size, a custom turn limit | untouched; with `--front-lobby`, untouched from 20 minutes after the install (before that the game opens on the Hot Seat setup page and AI rows 1-5 of a hot seat staging room become Human) |

What could not be made stock, and why:

- **One replacement per context.** The ~30 `ReplaceUIScript` actions (the
  popups, `PlayerChange`, and `TopPanel` at `LoadOrder` 100000) each load the
  shipped script, so the screens behave as shipped, but the engine loads one
  replacement per context: a person's own UI mod that replaces the same
  context is displaced while this is installed. A modinfo is static; no
  setting can withdraw an action per game.
- **The mod index is rebuilt.** Install and uninstall drop `Mods.sqlite`, or the
  new folder is never discovered. Civ VI rebuilds it at its next launch; any
  state Additional Content kept there is rebuilt from each mod's defaults.
- **The bundle's seal** is broken while installed and restored on uninstall
  (issue #1342, above).
- **Load cost.** Five agent contexts load in every game, single player included
  (dormant, but parsed); in a hotseat game the gated listeners and pass-through
  wrappers stay registered, and the HUD and hand-over screen read the beat
  every 3 s.

## The ladder

`tools/civ6_ladder.py` holds the record. A rung is claimed only by a victory
event naming the controller's own team, with the run's event log kept.

The record has two homes. The **live ledger** sits beside the runs
(`<runs>/ladder.json`) and `civ6_play.py` records every summary into it the
moment the summary exists — recording was once a by-hand step, and between
July 31 and August 16, 2026 that step simply stopped happening while 211
summaries piled up unrecorded. The **published snapshot** is
`docs/civ6_ladder.json` + `docs/CIV6_LADDER.md`, refreshed with
`civ6_ladder.py publish` and landed like any other change. `civ6_ladder.py
check --stale-hours 12 --min-applied 90` fails when summaries are unrecorded,
when the snapshot trails the ledger, when no run has finished recently — the
last one is how a silently halted supervisor becomes a visible failure — or
when the newest measured run applied under the floored percentage of its
orders. Every summary carries `orders_seen`/`orders_applied` summed from its
own turn events, so bridge health rides the ledger instead of living only in
a status tool somebody has to think to run; it sat at 79.9% once for days
that way.

### An order is applied when the next frame shows it (2026-08-25)

`orders_applied` used to count arms whose request did not throw, and `pcall`
success is not acceptance: a Settler was requested on 83 consecutive turns
with `applied = true` and nothing built, a purchase bought nothing, and a
`MOVE_TO (14,11)` from (13,11) ended at (12,9) with no refusal recorded.
`civvis_orders` now keeps every order it issued on turn T and checks it
against the `state` frame of turn T+1 — the unit stands at or closer to the
ordered tile, the target is damaged or gone (or a `combat` record names the
attacker), the city's `producing` is the item, the bought unit or building
exists or the treasury fell, the plot is ours, the city-state's envoy count
rose, a deal was answered (`deal_closed` / `deal_declined` / `deal_session`
answered), a `peace_response` arrived and `at_war` agrees with it, `at_war`
is set after a declaration, the governor holds the seat, the research, civic,
government, pantheon and policy deck read back, and so on. Kinds the frame
cannot answer are listed with a reason in `UNVERIFIABLE_ORDER_KINDS` and
`UNVERIFIABLE_UNIT_VERBS` (`produce_next`, `delegation`, `aid_gift`, `levy`;
`SKIP_TURN`, `SLEEP`, `ALERT`, `HEAL`, `SPY_*`), and a
test refuses any order kind that is neither checked nor listed.

The verdicts ride back through the orders channel as rows of kind
`order_verified` / `order_failed` / `turn_verified` — the mod is the ledger's
only writer — and the mod re-emits them as events: `order_verified {turn,
order_kind, verb, subject, checked_on}`, `order_failed {…, reason}`, and one
`turn_verified {turn, orders_issued, orders_applied, orders_failed,
orders_unverifiable, orders_seen, orders_reported}` per turn, where
`orders_applied` is the verified count and `orders_seen` / `orders_reported`
are the mod's own counts for that turn. The `turn` record keeps its
return-code count under both `orders_applied` (its old name, for the readers
that clock on it) and `orders_reported`. `civ6_ladder.orders_ledger` sums the
three: the summary's `orders_applied` is the VERIFIED count wherever a turn
carries a verdict (a turn without one — the last turn, the turn before a
decider restart, any run older than the check — keeps its reported count, and
`orders_unverified_turns` says how many did), `orders_reported` is the return
codes' count, and the attempt row carries both `applied_pct` and
`reported_pct`. `civvis_orders --mirror <run> --audit-orders <orders.jsonl>`
replays a recorded run's orders (exported from its `orders.sqlite`) through
the same checks.

Measured offline on 256 local runs (654k checkable orders): the arms reported
91.4% ok while the next frame verified 75.7%. The largest gaps by kind:
`MOVE_TO` 82% (68k `did_not_move`), `ATTACK` 25%, `RANGE_ATTACK` 40%,
`city_strike` 29%, `PROMOTE` 39%, `purchase_faith` 37%, `peace` 1% (no
response), `UPGRADE` and `DELETE` 0% (both refused by the mod itself:
prophets are retired, never deleted).

See `docs/CIV6_LADDER.md` for the current standing.

### A verification game is called after turn 50 when it is more than half behind

The current operator policy is to call a verification game on any readable
agent turn after turn 50 when its score is strictly below 50 % of the leader's.
Exactly half of the leader's score remains in play. Earlier policies had four
early stops that ended most King games before the game could: the
three-cities-by-turn-32 and second-settler-captured opening restarts (#2505),
the score-science-culture deficit restart (#2319 — its former 0.70 default lived in
the supervisor and was on even where the login shell unset it) and the
measured win-rate floor behind `--abandon-below-win-rate` (#2174, off). Of 81
King games, 73 ended that way. All four are gone.

What remains is one rule, carried by `civ6_play.py` itself as a default
(`--restart-below-leader-ratio 0.50`; the supervisor and the climb forward
`CIVVIS_RESTART_BELOW_LEADER_RATIO` verbatim when it is set, and `0` plays
every game out): after turn 50, a score strictly under half of the leader's for
any readable agent turn immediately abandons the game. The policy applies to
every victory target, including Science. "The leader" is the best-scoring rival
the seat has met — `rival_best` in the mod's turn record — so a rival still
unmet at turn 51 is invisible to the rule, which errs toward playing on. A turn
without a standing is not a termination reading. An
abandoned run is filed with `reason: "abandoned"` and the verdict (`rule:
below_leader_score`, turn, standing, ratio, line) in its summary and ledger row
— its own ending, never a stall, a wedge or a defeat. The replay census reads
the harness's own score rule so its counterfactual restart report agrees with
the live run.

### The run always tests the latest code

Two mechanisms, one guarantee. Between games, the supervisor pulls and
rebuilds head before every attempt. Mid-game, the brain's
`GitHubRuntimeUpdater` fetches origin/main every 30 seconds, builds it in a
dedicated worktree, and hands the running game a fresh decider at the next
turn boundary — re-execing the brain itself from the new revision's tree, so
the Python harness follows too. Only the Lua mod waits for the next game
(Civilization VI loads it once, at game start).

The guarantee is *provable*, not assumed:

- `runtime_updates.jsonl` in the run directory opens with a `start` row
  naming the revision the run began on and adds a `handoff` row (with UTC)
  for every mid-game advance; the summary carries the whole list as
  `decider_revisions` and the ladder entry records it as `revisions`.
- The updater writes `~/.cache/civvis/live-game-runtime/heartbeat.json`
  every refresh cycle, success or failure. `civ6_ladder.py watch
  --minutes 10` fails when the heartbeat is missing, stale, or reporting a
  refresh error; `civvis_sync.sh` runs it every cycle, gated on a live
  brain process so build gaps between games cannot cry wolf.

## Reading the residual census

`residual` counts what happened when the hand-written ladder was consulted on
a turn CIVVIS was supposed to be deciding. **It is three different things and
they must never be added together**, because the sum reads as the worst of
them:

| bucket | meaning | what to do |
|---|---|---|
| `unasked` | CIVVIS issues orders that answer this prompt, and the ladder answered it first. **A second AI decided under CIVVIS's name.** | add the prompt to `CIVVIS_OWNED_BLOCKERS` |
| `after_civvis` | CIVVIS answered, the prompt came back anyway, and the bounded escape at the forfeit ladder asked for one real answer instead of wedging the turn | nothing — this is the design, and without it runs sat 900 s on a standing prompt |
| `declined` | the ladder had no answer either; **nothing decided anything** | nothing, unless the prompt should be CIVVIS's |

⚠ On 2026-08-17 a review of fourteen runs read the flat total of 1,577 as
"1,577 decisions taken by the Lua fallback instead of CIVVIS" and had to
withdraw it. The split was **937 `after_civvis`, ~350 `declined`, and 3
`unasked`** — the leak was `ENDTURN_BLOCKING_CONSIDER_GOVERNMENT_CHANGE`,
which is now owned. The reader had the source open. A number that misleads a
careful reader is a broken instrument, so the agent now writes the buckets and
`civ6_civvis_status.py` prints the leak first, alone, with its prompt names.

Runs from before that change carry no buckets and are reported as
`unclassified`: a flat total cannot be split after the fact, and guessing
which way it went is the same error again.

The join that keeps `unasked` at zero is `CivvisAnswersPrompt` in
`CivvisControlAgent.lua` — prompt to the CIVVIS order kind that answers it —
enforced by `residual_census_test.lua`, which fails when a mapped prompt is not
owned or names an order kind `civvis_orders.rs` never emits. Before it, the
owned list was maintained by somebody eventually reading a log.

## The host itself is part of the bridge (macOS 26, measured 2026-08-07)

A Steam reinstall on macOS 26.5.1 established four host facts that sit UNDER
everything above, and `tools/computer_control.py` is the systematic layer that
reports and manages them (repo tooling only — nothing under `web/` may import
it, so none of it ships to civvis.ai):

- **Gatekeeper can refuse the game while its process runs.** The refusal is a
  `CoreServicesUIAgent` modal — *"Civilization VI" is damaged and can't be
  opened* — and behind it the child initialises nothing: no `Logs/` directory,
  an events file frozen at zero bytes, a harness reading "slow machine". A
  poisoned trust record survives a VALID signature (measured: mod removed,
  `codesign` clean, still refused, on both a direct child exec and a
  `steam://rungameid` launch). The recovery that works is a Steam
  **reinstall**; the modal's default button — Move to Trash — is the one thing
  that must never be pressed, which is why `dismiss` works from a per-owner
  button allowlist instead of clicking defaults.
- **Installing the mod invalidates the bundle's seal.** Every file written
  under `Contents/Assets/DLC/CivvisControl` lands in `codesign -v` as "a
  sealed resource is missing or invalid"; uninstalling restores "valid on
  disk". A fresh trust record tolerates the broken seal — the game launches
  and plays — so `bundle` reports signature and writability as two independent
  facts rather than one health bit.
- **The loop cannot run as a bare LaunchAgent, and the way it fails is silent.**
  macOS attributes the permission to write inside `Civ6.app` to the RESPONSIBLE
  process. Terminal holds that grant on the fleet host; `launchd` does not, and
  a LaunchAgent's children inherit launchd's empty set. A KeepAlive job running
  `civvis-game-supervisor.sh` therefore builds head, launches the climb, and
  watches every attempt die at `NO GAME — PermissionError: cannot install
  .../Assets/DLC/CivvisControl` while launchd faithfully restarts a loop that
  can never play. The Finder fallback below does not rescue it: driving Finder
  is an Apple Event and sending one needs an Automation grant launchd also
  lacks. Measured three ways on 2026-08-17 with the same three lines of Python
  — Terminal child: writes; bare LaunchAgent: `Operation not permitted`;
  LaunchAgent that ran `open -a Terminal <script>`: writes. So supervision
  belongs to launchd, which survives a closed session and a reboot, but it must
  START the loop through Terminal. `tools/ops/ladder_watchdog.py` is what the
  interval job runs, and `test_ops_portability.py` fails if any managed plist
  goes back to naming the supervisor directly.
- **The install tree is TCC-protected against Terminal, not against Finder.**
  Writes into the bundle from Terminal's children fail with "Operation not
  permitted" even with the game closed, while Finder performs the same
  operations — which is exactly the fallback `civ6_control/install.py` uses.
  Symlinking the mod out of the bundle is a DEAD END, not an open idea:
  Finder's `move (POSIX file … as alias)` dereferences the link and moves its
  target; moving the link as a folder item is refused (-5000) from a temp
  directory and times out (-1712) from the home directory. Directory replace
  through Finder is the mechanism that works.
- **`Civ6_Exe_Child` bypasses the stub's single-copy refusal.** A leftover
  child from a torn-down run plus one fresh launch gave two live games, and
  every `System Events` call addressed to "the" Civ6 process then drives an
  arbitrary one. `games --ensure-single` enforces the stub's rule from
  outside: oldest child kept, newer ones culled.

Two host settings belong with these: `PlayIntroVideo 0` in the NESTED
`AppOptions.txt` (a fresh install resets it to 1, and the first-run cinematic
then covers the main menu — sixteen straight "no submenu (0 rows)" failures
while the movie played), and the operator's standing window layout, which
`layout` applies: terminal lower-left, CIVVIS upper-left, the game upper-right,
lower-right left free for the operator.
