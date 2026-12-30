# Drafting a private Premier League game

For ten independent seats, use the [FFA practice picker](CPL_FFA_DRAFT.md).
The order and restrictions below belong to Premier 4v4.

The [Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
defines the regular season map pool, the order of the bans and picks, and the
lobby order. Use the [private mod set](CPL_MATCHES.md) and keep these AI
games outside the league. The source sections are *Joining the lobby*,
*Map Pool, Bans, Draft* and *Bans and picks*.

Generate and check one practice draft from the repository root.

```sh
python3 -m tools.civ6_control.cpl_draft --seed round1game1 > draft.json
python3 -m tools.civ6_control.cpl_draft --check draft.json
```

Choose the draft seed before looking at the result. Both teams use the same
selection algorithm. The seed orders eligible choices independently of game
and map seeds. For a control game, reuse the entire draft. To supply choices
from two captains, use the same JSON shape and check it before play.

| Field | How to read it |
| --- | --- |
| `automatic` | Opening round starts with empty lists. Later rounds exclude two maps and eight leaders. |
| `map_bans` | Teams alternate starting with 1 and ending with 2. Each entry records a team and a map ID. |
| `map` | Only map remaining. East–West also removes both Mali leaders from the pool. |
| `actions` | Team, action and Firaxis leader ID. Ten bans precede picks 1221. Six bans starting with team 2 precede picks 2112. |
| `seats` | Eight distinct leaders in team order 12212112. Teams can reorder their own picks. On East–West, coastal leaders must occupy one of their team's first two slots. |

## Recreate an automatic lobby draw

**8P League 4v4** selects a map and a fresh seed. When the table has no
named seats, the simulator uses the world seed as a decimal string to
[draw the first round](../src/server/premier/draw.rs). It ranks the
eight other maps for alternating bans and follows all 24 leader actions.
The setup reports the resulting `premier_draft`. This is a reproducible
practice draw. It has no prior round, timer or team negotiation. Explicit
leader selections remain player choices.

For example, recover the East–West draft at seed zero and pass it to the
[simulator](CPL_SCRIMMAGE.md) or [private host](CPL_MATCHES.md).

```sh
python3 -m tools.civ6_control.cpl_draft --seed 0 --map east_west > east.json
python3 -m tools.civ6_control.cpl_draft --check east.json
```

Dido and Ahiram lead Phoenicia on opposite teams in this draw. The
lobby tests check both leader identities inside the game. Specifying
`--map` selects the survivor before the other maps are banned. It
cannot restore a map excluded by the round history. Omit the option
for the normal independent private draw.

## Round history

Pass `--history rounds.json` to either command to compute or verify this
round's exclusions. The file is an array of completed rounds. Each round
is an array of draft objects, one per fixture. Count a paired comparison
once. Include the final draft after a remap. Keep abandoned drafts outside
the file. The tool rejects a history with an invalid draft or insufficient
distinct results to determine the next bans.

Only appearances count. Each round resets the counters of the two most
played maps and eight most played leaders and carries the other counters
forward. Private series break ties by stable ID. Actual league exclusions
are announced by staff. A draft checked without history verifies the form of
the supplied bans and their application, leaving their origin unverified.

## Check the roster

The complete Gathering Storm lobby with BBG Expanded 2.1 on the private host
has 89 leaders, 18 with a coast bias. The runner writes the three lobby
domain fields from `SetupParameters.xml` before hosting. This lets conditional
DLC and the subsequent BBG edits load. In particular, BBG's
`sql/BBG_Expanded/TainoAnacaona.sql` removes the original Taino coast bias.

The host checks the full playable leader set and coastal identities in the
resolved gameplay database. With both debug databases in the same private
cache, set `CIVVIS_CPL_DATABASE` to the path of `DebugGameplay.sqlite` and run
`python3 -m unittest tools/test_civ6_cpl_draft.py` for a separate comparison
against the available lobby entries. A partial installation or a roster
change requires review.

This tool covers an uncast private regular season draft. A transcript alone
cannot establish timing, human agreement, the map actually loaded by the
host, or compliance with in-game rules.

## Replaying a transcript in the simulator

The Python lobby and the Rust validator in
[`civvis_rules::premier`](../crates/civvis-rules/src/premier.rs) read
[one catalog](../crates/civvis-rules/src/premier/roster.json). It contains
the nine map IDs, the side at each seat, the 24 actions, and the
89 leader IDs with their 57 civilizations and 18 coastal designations.
The private host checks each assignment against the resolved database.
For example, moving a leader to a different civilization fails the check
even if the number of coastal leaders stays the same.

Deserialize the JSON into `premier::Draft` and call `validate` before
setting up the board. For a series, compute `premier::rotation` on
completed rounds and pass the resulting bans to `validate`. Without
history the validator accepts a valid announcement and cannot verify how
it was calculated. All 89 leaders can be seated. A matching identity alone does not
verify every leader ability.

Run both sides of the replay check after a roster, format or rule change.

```sh
python3 -m unittest tools/test_cpl_transcripts.py tools/test_civ6_cpl_draft.py
cargo test --locked -p civvis-rules premier::
```

The tests use the same two rounds. Python regenerates all five transcripts
and the next exclusions. Rust verifies every draft, computes the next
exclusions and rejects mutations to the bans, picks and seats.
