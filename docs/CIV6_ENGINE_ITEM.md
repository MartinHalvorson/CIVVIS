# The CIVVIS Engine item: the full engine as a mod for Windows

**CIVVIS AI fix** carries the scripts through which the full engine plays the computer
rivals of a Single Player game (docs/CIV6_WORKSHOP.md, "The full engine in Single Player").
The engine itself is a program, and a mod's scripts cannot start one, so until now a player
had to open the CIVVIS app beside the game. On Windows a second mod can do that: subscribe
to both, and start a game.

## How it starts

Civ VI looks up the library with its game rules in a table of the setup database,
`GameCores`: a package and the front of a file name. Its own expansions fill that table from
their `.modinfo` (`DLC/Expansion2/Config/Expansion2_Config.xml`), and any mod can. For
Gathering Storm this item names itself, and the game loads
`<item>/Binaries/Win64/CivvisGameCore_FinalRelease.dll`.

That library (`tools/engine_item/gamecore.rs`, one file without dependencies)

1. loads the game's own `GameCore_XP2_FinalRelease.dll`;
2. starts `App/civvis-hotseat/civvis-hotseat.exe single-player --from-game` from the item,
   without a window, unless the one it started still runs;
3. hands `DllCreateGameContext`, `DllDestroyGameContext` and `EXP_GetTelemetrySessionHash`
   through, and lets go of the game's library when the game lets go of it.

It reads and changes nothing in the game's memory. The program connects as the app does,
through the settings database the scripts read while a game loads. `--from-game` ends it
with the game that started it. What happened is in `%LOCALAPPDATA%\CIVVIS\engine-item.log`.

A mod that also names a game core (Community Extension does) keeps it: the row is only
changed while it is still Firaxis' own. The app can then be opened by hand.

On a Mac the row is read and ignored: that build always loads the library beside its
program. There the app stays the way to the full engine.

## A separate item

The library is asked for before every Gathering Storm game. If something is wrong with it,
no game starts, so it does not go into CIVVIS AI fix, which works without it on both
systems. It needs CIVVIS AI fix from version 9 on.

## What is checked, and what is not

The `hotseat-bundle` workflow builds the item on Windows from the companion download and
rehearses it (`tools/engine_item.py --rehearse`): a stand-in for the game loads the library,
plays two games and ends. The calls have to reach a stand-in for the game's library, which
is let go of between the games, and the real program has to be there during the first game
and gone after the last.

**Not checked yet: Civ VI itself on Windows.** No Workshop item before somebody has played
with it. To try it, unpack `civvis-engine-windows.zip` into
`Documents\My Games\Sid Meier's Civilization VI\Mods`, enable it under Additional Content
together with CIVVIS AI fix version 9 or later, and start a Gathering Storm game.

Open questions: what antivirus programs and Steam say to a mod with an unsigned library and
program in it, and whether the program comes early enough on a slow computer. The scripts
look for it when the game has loaded.
