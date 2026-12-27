# Mirror browser control

The live mirror follower (`tools/follow.py`) serves its board without managing
Chrome by default. Starting or recovering a follower does not authorize it to
open windows, navigate tabs, or reopen a browser the operator closed.

Open the mirror manually at `http://127.0.0.1:8610/` while its server is running.
For an unattended display that should restore its window, explicitly opt in:

```sh
printf 'managed\n' > ~/.civvis-mirror-browser-intent
```

Return to manual browser control without stopping the game or HTTP mirror:

```sh
printf 'manual\n' > ~/.civvis-mirror-browser-intent
```

`civvis-games status` prints the current setting on its `mirror:` line.

A window the follower opens is placed in the half of the screen the game is not
in, at the game's height; Chrome's own default put it under the game, where a
background application's window cannot be seen. After that the window is the
operator's to move, and a replaced tab keeps its window where it was.

The page of a live game ("Mode: Firaxis Civ VI Testing" on its turn plate)
shows the player standings and the victory tracker whatever the browser last
chose. The viewer keeps its Display choices per address, so panels closed once
on `127.0.0.1:8610` stayed closed for every game after, and the window beside
the game showed a map and nothing about who was winning. The live page opens
both once, when its live status first answers, without replacing the saved
choice; either still closes for the rest of that page's life.
`?display=dedicated` remains the stricter layout for a window that is opened
with it.

The follower reads this setting on each browser action, including the final
AppleScript dispatch. No restart is needed to change intent. Only `managed`
enables automation; a missing, invalid or unreadable file means manual control.
`CIVVIS_MIRROR_BROWSER_INTENT_FILE` can select a different intent file for an
isolated session. Managed mode intentionally restores closed mirror windows;
switch back to manual before closing Chrome if it should remain closed.

## Playtest standings

In the Civ VI test window, every major has a standings row, including those
the active seat has yet to meet. Production and Food sum each city's yield
before rounding. Loyalty, spare housing, food surplus and amenities cover all
cities. Unit counts include the whole roster. Expanding a city list still
shows only cities the seat has discovered.

The control agent writes `mirror_standings` before the corresponding `state`.
The display pairs them by seat, turn and frame. The report carries no unit
or city locations. Neither the decision board nor a normal game loaded from
a save uses it. The [Dev Playtesting mirror](CIV6_HOTSEAT_MIRROR.md#dev-playtesting)
uses the same totals alongside the human seat's map.

Older recordings use full yields from `public_stats` when present. If a
rival's Production is missing, the mirror can use that turn's
`major_production` instead. This is the sum of the build queues' integer
readings and may differ slightly from summed city yields. Missing Production
or Food appears as a dash.

## Existing installations

An older follower already in memory cannot read the new setting. Stop its
`civvis-mirror-keeper.sh` process first, then its `tools/follow.py` processes,
and launch the updated follower only when needed. Inspect process command
lines before stopping them; multiple followers can survive their original
Terminal and even the deletion of their checkout.

On 2026-09-08 the Mac host had two such orphaned followers and a mirror keeper.
Both followers logged “mirror window is not on screen; restoring it” after
Chrome was force quit. They were stopped, and the local launchd jobs
`com.civvis.keepplaying`, `com.civvis.ladder-watchdog`, and the retired
`com.civvis.recover-cont2-20260903` were disabled to prevent desktop-session
recovery. The headless spectator was left running. Those launchd settings are
host state, not files to copy between machines; this versioned opt-in prevents
updated followers from reopening Chrome even if a recovery job starts them.

Keep Civvis fixes and optimizations in GitHub through the repository's task
branch and validated PR workflow. Record operational fixes in versioned tools
or documentation as well, so behavior does not depend on an unrecorded local
repair. Never sweep another task's uncommitted files into an unrelated sync.
