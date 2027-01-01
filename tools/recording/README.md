Normal exports retain the native victory movie and the final CivVis board.
The harness records the natural movie-finished callback and the export ends
after the native result hold. Incomplete or missing movie completion is kept
for review. Replacement result cards and large victory banners are opt-in
renderer flags, not part of the ordinary export.

These are the versioned sources for the macOS recording install at
`~/.local/share/civvis-clip-recorder`. The story and publisher use the existing
installed keeper, video quality gate, and upload helpers. `victory_state.py`
from the parent tools directory must be installed alongside them.

Build the macOS renderers:

```
swiftc -swift-version 5 -O youtube_master.swift -o civvis-youtube-master
swiftc -swift-version 5 -O join_victory_tail.swift -o join-victory-tail
```

A verification host has no installed recorder. Its keeper
(`tools/ops/win_clips.py`) films the screen, and `tools/ops/win_clip_master.py`
makes the master with the same `youtube_master.swift`, which it builds itself.
Two things here are for it:

- `youtube_master.swift --panels "x,y,w,h;x,y,w,h"`: the input is a recording
  of the screen, and only these two rectangles of it (fractions of the frame,
  the Civ VI picture then the CIVVIS picture) are shown. They get one height
  and together fill the width. Without `--panels` the renderer is unchanged.
- `clip_tool.swift`: `info` (a film's length, size, frame rate and codec as
  JSON), `join` (the recordings of a reloaded game end to end, nothing
  re-encoded), `frame` (one picture, to look at) and `change` (when a
  rectangle of the film first shows another picture: where the CIVVIS page
  turns from the game before to this one, which is where a master opens).

## A series game

Every series game is filmed (`docs/SERIES.md`). `film_table.py` starts the table
and films the Civ VI window in 4K from the main menu to the end:

```
python3 tools/recording/film_table.py --check
python3 tools/recording/film_table.py TAG -- python3 tools/civ6_hotseat.py ... --watch 0.5 --tag TAG
```

macOS sends hardly any pictures of a window on a desktop that nobody looks at, such as while
another app is full screen. The recorder then takes one itself about four times a second, and
hours of Series 5 Games 9 and 10 were filmed like that. A window that is only covered, or in
view beside the active app, films at 29.

So once a turn has been played, the game's desktop is out of sight and nobody has touched the
Mac for two minutes, `film_front.m` makes the game the active app, and macOS shows its desktop.
On the first touch the app before it is active again. No window is moved. Each change is a line
in `films/TAG/front.log`. While you use a full-screen app the film is choppy.

To leave CIVVIS full screen on its own desktop even while you sit back and watch,
put `--no-front` before `--`. The game stays in the background if you left it there.
This can reduce the frame rate when the game's desktop is out of sight.

What did not work: a screen that exists only in memory (Civ VI drew 5 pictures a second there
in Game 11, and stood still in Game 12), and App Nap off with a shorter inactive tick (Game 12).

The game's own logs are copied to the run's `game-logs` when the table ends.

It refuses to start a game it could not film: macOS has to let the terminal record
the screen, the disk needs 80 GB free, and the table needs `--watch`, because
without it a cover hides the CIVVIS seats' turns. It builds `match_recorder.swift`
the first time. The window may be moved, resized or full screen. Keep the
run's folder beside the film: the CIVVIS view and the standings are drawn from it.

If free space falls below 20 GB, the recorder closes its file. The game continues.
The next recording can start once both the startup disk and the film's volume
have 20.5 GB free. The extra space covers the first minute before the next check.
Any play while the recorder waits will be missing from the footage.

A game leaves about 70 GB of recording and 20 GB of video behind, and as much again
for every new cut. `tools/ops/civvis_video_prune.py` clears them: a recording three
days after its video passed the checks, and working copies after three idle days. It
asks the receipt and not the Desktop, because a finished video leaves the Desktop
after its upload. Put a file named `KEEP` in a folder that must stay. Read
`--dry-run` before `--install`, which runs it every six hours on that Mac only.

You can use CIVVIS full screen on its own macOS Space. If the game window
is on a different Space and its video stream pauses, the recorder checks for
a fresh frame of that window after 250 ms of silence. The on-screen threshold
remains 750 ms. Both checks use the same window filter and do not move or
activate either app.

`series_video.py` makes the video when the game is over, on any Mac with Chrome and
Xcode's command line tools:

```
python3 tools/recording/series_video.py TAG --series 5 --game 7 --score 3-3
python3 tools/recording/series_video.py TAG --series 5 --game 7 --score 3-3 --minutes 5
```

The turn box shows **Series 5 Game 7** in this example. Keep both numbers
when a game resumes from a save. The score beside them changes at the result.

`tools/ops/series5.sh` writes `series-label.json` beside each table's
`table.json`, including when a game continues from a save. The live viewer
reads the label on the Mode row of the turn box. It follows the seat through
a link or reads the Global View in `mirror-global/runs/TAG-global`.
The same tag prefix can appear in several series, so the launcher supplies
both numbers.

For a separate live viewer with its own label, write
`{"label":"Series 5 Game 7"}` in the mirror's folder and set
`CIVVIS_TOURNAMENT_FILE` to its path for that follower process. That setting
takes precedence. Other viewers keep their own labels.

`--score` is the series before the game, CIVVIS first. The second line makes only the
first minutes, to look at. The video goes to `Desktop/Series 5` under the series' title,
with a description and chapters beside it. It is 4K without sound, about 3.5 GB an hour.
The opening shows the series record, settings and every seat in the draw. The
in-game menu can show just six rows of a ten-player game. The cards use the table
and seat journals. If the staging room logged a readback, the editor checks
every slot and difficulty. Earlier results come from `docs/SERIES.md`. Missing history
leaves the supplied score on screen without a breakdown. A complete history must
agree with `--score`. A finished game closes with the winner and updated record.
Previews omit the result.

Under the map a strip shows whose turn is on camera, the victory it plays for and up
to three of its reasons: its plan, then the war, faith or talks that weigh most this
turn, then its research. They come from the `why.log` and `decisions.jsonl` that the
player wrote while it played. `_plan`, `_war`, `_faith` and `_talks` put them in a
viewer's words, and a line they do not know is left out.

Every 25 turns a full-screen card shows score, science, culture and army strength so
far, the ranking and who moved, who is closest to each victory and what has happened
since the last card. One more, before the closing record, covers the whole game.

A wonder has its name when it is certain. The game's own logs name every one, so
`film_table.py` keeps them: the next start of Civ VI overwrites them.
For a game filmed another way, put `City_BuildQueue.csv` and `AI_CityBuild.csv` in the run's `game-logs`.
Without them a name is inferred when a wonder leaves the build lists of the CIVVIS
cities, one player's count rises on that turn and that player has the wonder's tile.
On Game 10 this gave 14 of 29 names, all of them right. The others read "its 3rd wonder".

The same run makes a second video of about 12 minutes, `[Highlights] Series 5, Game 7 ...`,
at twice the bit rate: the start, the best 22 seconds of the turns with the most battles,
captures, launches and conversions from every 25 turns, the recap cards and the finish.
`--only full` or `--only highlights` makes one of the two.

The victory tracker separates technology from launches and distance, and civics
from visiting tourists. Science shows light-years and current speed after launch.
Culture estimates come from the host. Religion and Domination use the current
city counts and the previous round's world total, including city-states and
Free Cities. The ≈ sign marks an estimate. Without a complete, unambiguous
round in `Player_Stats.csv`, only the counts appear. A dash means
the seats lack that number. When diplomatic victory is off, the last panel shows
military strength.

The strip below the map shows the CIVVIS player's handle and the last
victory plan it recorded for that turn. When two consecutive turns have
different goals, the strip shows the change (for example, Domination → Science)
on the second turn. A missing report never establishes a switch.

`series_mix.swift` combines full-screen cards (`series_cards.html`), the film and
the labeled map, events, tracker and standings (`series_board.html`). The edit
shortens waits longer than four seconds and leaves about half a second of
the "Please wait" screen between players. A spectator order keeps the handover.
When a move or battle resolves during a handover, the editor checks the source
picture at each reported time and trims only if each shows "Please wait".
A missing picture or an unreadable message keeps that part of play.
During a camera hold with orders, the
news shows those orders from 750 ms up to five seconds. The unit's tile
and the requested destination distinguish otherwise identical orders. A
single tile marks the unit's location. Longer holds give the orders a
larger panel beside the last image. A game that went on
from a save is found by its `-cont1`, `-cont2` runs; name other runs after the first,
in order. Nothing is uploaded and the film is kept.

`repair_victory_endings.py VIDEO... --renderer PATH --joiner PATH` preserves
original videos and sidecars under `~/civvis-civ6-runs/clips/repairs/`, remuxes
the existing gameplay prefix, and renders the ending (starting before victory) plus a
five-second final hold. The terminal card starts at the recorded victory time.
The receipt distinguishes a confirmed winning minimum from measured counters,
checks original-prefix pixels, and points to an ending preview. The old raw
recording and event journal are untouched. No upload is performed.
