# CIVVIS on the Steam Workshop

The CIVVIS window (`CIVVIS.app` / `CIVVIS.exe`, `tools/civvis_play_app.py`) plays
hot seat games through a mod inside Civilization VI. That mod can reach the game
two ways:

| | DLC install (`civ6_control/install.py`) | Workshop copy (`civ6_control/workshop.py`) |
|---|---|---|
| Where | the game's own `DLC/CivvisControl`, written for each run | Steam's Workshop folder, once, by a subscription |
| macOS App Management permission | needed (the folder is inside `Civ6.app`) | not needed |
| `Civ6.app`'s code signature | broken until uninstall | untouched |
| The player's mod groups (`Mods.sqlite`) | reset at install and uninstall | untouched |
| A run's settings | written into every script | read at load from `/Users/Shared/CIVVIS/civvis-config.sqlite` |
| Front lobby (`--front-lobby`), see-through wait | yes | not yet: set the game up by hand |

When the game will load a Workshop copy (`workshop.copy_in_use()`: subscribed,
or sideloaded), `civ6_hotseat.py --manual-lobby` hands it the run's settings
(`workshop.publish`) and installs nothing. An older DLC install is removed,
because both would replace the same screens. When no copy is present, it
installs to DLC as before.

## How the build works

`workshop.py build OUT` writes the person-facing mod (agent contexts for seats
0-5, the cover, the hand-over and event popup closers, no FrontEnd block) under
its own mod id, `97b8710f-3812-446d-b95c-c4dbb8543746`. Every script starts with
`workshop_loader.lua`. When the script loads, the loader ATTACHes the settings
file, reads that script's rows (the base set, or its seat's), DETACHes it, and
rebuilds the `CivvisControlConfig` table the DLC install would have baked in.

The build sets `RequireHarness` and each seat itself; neither is read from the
file. If there is nothing to read, there is no run, so every script stays quiet.
A single player game and a game with no CIVVIS window running are left as Civ VI
ships them.

## Publishing (the owner's Steam account)

1. `python3 tools/civ6_control/workshop.py vdf ~/civvis-workshop --note "first upload"`
   builds into `~/civvis-workshop/content` and writes `~/civvis-workshop/workshop_item.vdf`.
   Add `--preview image.png` (square, under 1 MB) for the item's picture.
2. Install `steamcmd` (`brew install --cask steamcmd` on macOS), then upload:
   `steamcmd +login <steam account> +workshop_build_item ~/civvis-workshop/workshop_item.vdf +quit`.
   Steam Guard asks for a code the first time.
3. steamcmd prints the new item's id. Keep it: later uploads pass `--item <id>`
   so they update the same item. The item starts hidden (visibility 2). Make it
   public on its Workshop page once a subscribed copy has played a game.

## Without the Workshop

`workshop.py sideload` copies the build into `DLC/CivvisWorkshop`. This is for
a copy of the game with no Workshop (Epic) and for the project's own check
games. It needs App Management, like the DLC install. `workshop.py unsideload`
removes it.

## Live checks

`~/civvis-civ6-runs/hotseat/workshop-tools/run_workshop_probe.sh TAG [TURNS]`
(local, not in the repo) sideloads the build, runs the harness with the gated
stand-in on seat 0, and has a scripted person set up a 2-player Hot Seat table.
Seat 1 plays only if the loader read its settings.
