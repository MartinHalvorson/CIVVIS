# A mirror of a hotseat game as the person's own seat sees it

> **Want to play against CIVVIS AI in Civilization VI?** You do **not** need
> this CLI mirror. For Single Player, subscribe to the free
> [CIVVIS AI fix Steam Workshop mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
> ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI
> rules (no modded units or balance changes), 100% offline inside Civ VI (not an
> LLM), proven beating Lv 8 Deity with zero AI bonuses, no separate app needed.
> This note documents the internal browser-mirror tool for Hot Seat playtesting.

A CIVVIS seat writes the board it plays from, and the ladder's mirror
(`tools/follow.py`, `civvis play --mirror`) draws a CIVVIS game from that
board. In a hotseat game a person plays, the person's seat has no agent and
wrote nothing, so the only boards a mirror could show were the CIVVIS seats':
the other players' maps. A person watching one of those beside their own game
sees land they have not explored and units they cannot see.

`--person-board` has the game write the person's own board, and
`tools/hotseat_mirror.py` serves that board and no other.

```bash
# The game (a person at seat 0, CIVVIS elsewhere), with their board written:
python3 tools/civ6_hotseat.py --person-board
# ...or a game already under way, at its next resume:
python3 tools/civ6_hotseat.py --resume --person-board

# The mirror, in a browser window of its own (http://127.0.0.1:8611/):
python3 tools/hotseat_mirror.py start
python3 tools/hotseat_mirror.py status
python3 tools/hotseat_mirror.py stop
```

`--resume` keeps `--person-board` once a run has had it. The mirror needs a
built `civvis` (`CIVVIS_BIN`, or `target/release/civvis` in the checkout).

## What is on the board

Written by `tools/civ6_control/mod/CivvisPersonBoard.lua`, a context of its
own that is installed only for a game that asked (`HotseatPersonBoard`), into
the run's `<tag>-own<seat>` folder.

| On the board | Rule | The game's own call |
| --- | --- | --- |
| A plot | the seat has revealed it | `PlayersVisibility[seat]:IsRevealed(x, y)` |
| Its ground: terrain, feature, rivers, continent | as it is | the plot's own readers |
| A resource on it | the seat can see that resource | `GetResources():IsResourceVisible`, and the resource's prerequisite tech and civic |
| Its owner, improvement, district, wonder, road | read only while the plot is in sight; in the fog, what was last read | `PlayersVisibility[seat]:IsVisible(x, y)` |
| The person's cities and units | all | |
| Another player | the seat has met them | `GetDiplomacy():HasMet` |
| Their cities | the centre is revealed (as the banner is drawn); the size as last seen in sight | `IsRevealed` on the centre |
| Their units, city-states', barbarians' | on a plot in sight and detected | `IsVisible` and `IsUnitVisible` |

The script that writes it quotes the shipped screen each call is taken from.

Two things follow from "read only in sight":

- A plot the seat revealed before this script was loaded, and has not seen
  since, carries its ground only. After a resume, land in the fog shows no
  borders, farms or districts until the person sees it again. The mirror shows
  less than the person's own map there, never more.
- The game itself redraws some things in the fog as they change. The mirror
  does not: it is the stricter of the two.

The board omits research, policies, production queues, buildings and diplomacy.

## Dev Playtesting

For a game launched with `--name dev --person-board`, the standings show
whole-empire totals for every major, including those the person has yet to
meet. The installer adds the same read-only counters that the ladder uses.
They write a separate `mirror_standings` record before each board, even when
the only change was to an empire's totals. There are no locations in that
record. The map and city lists still follow the rules above. Other people’s
boards keep the ordinary visibility rules for the standings as well.

A free-for-all Hot Seat table (`HotseatFreeForAll`) writes no such record. There
the log of a CIVVIS seat is read afterwards to check what the seat was told
about its rivals.

## It plays nothing

The script issues no order, takes no click or key, moves no camera and changes
no setting; the person's seat still has no agent context. It reads the board
at the person's turn begin and end and at most every 3 seconds of their turn,
writes only when something changed, and reads nothing during another seat's
turn. `tools/civ6_control/mod/person_board_test.lua` loads it with nothing but
read calls to hand and checks every row of the table above.

## The mirror is this board's only

`tools/hotseat_mirror.py` is the ladder's follower pointed at one folder:

- It refuses a CIVVIS seat's folder (`<tag>-p<seat>`), and a folder whose seat
  record the person's board did not write.
- It has its own port (8611; the ladder's mirror is 8610), keeps its files in
  the run (`<run>/mirror-own<seat>/`), and has its own stop. The halt that
  reserves the computer for a person's game stops the ladder's follower, not
  this game's own mirror.
- It stops when the game's harness is gone, and `stop` ends what it started by
  process id.
- One follower at a time: a follower takes every mirror server on the
  computer down when its game changes, so `start` refuses while another runs.

## What has been checked

- The script against a small game with fog, an undetected unit, an unmet
  player and a barbarian (`person_board_test.lua`), and its output loaded by
  the real `civvis play --mirror`.
- The install: in a game that asked and in no other; the modinfo well-formed;
  the script handed the run's settings (`tools/test_civ6_control_install.py`).
- The harness: the flag, the relay to `<tag>-own<seat>`, the resume
  (`tools/test_civ6_hotseat.py`); the launcher (`tools/test_hotseat_mirror.py`).

In the game itself: see the pull request that added this for what was seen in
a live hotseat game and what was not.
