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

It refuses to start a game it could not film: macOS has to let the terminal record
the screen, the disk needs 80 GB free, and the table needs `--watch`, because
without it a cover hides the CIVVIS seats' turns. It builds `match_recorder.swift`
the first time. The window may be covered, moved, resized or full screen. Keep the
run's folder beside the film: the CIVVIS view and the standings are drawn from it.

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
It opens with the filmed setup, puts the map, the news, the victory race and all
players' numbers round the game (`series_board.html`), and cuts waits of more than four
seconds short. `series_mix.swift` puts film and panels together. A game that went on
from a save is found by its `-cont1`, `-cont2` runs; name other runs after the first,
in order. Nothing is uploaded and the film is kept.

`repair_victory_endings.py VIDEO... --renderer PATH --joiner PATH` preserves
original videos and sidecars under `~/civvis-civ6-runs/clips/repairs/`, remuxes
the existing gameplay prefix, and renders the ending (starting before victory) plus a
five-second final hold. The terminal card starts at the recorded victory time.
The receipt distinguishes a confirmed winning minimum from measured counters,
checks original-prefix pixels, and points to an ending preview. The old raw
recording and event journal are untouched. No upload is performed.
