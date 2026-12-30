# Draft practice for ten independent players

Choose a leader before generating a board. Use only the announced map
script, the permitted pool, public bans and picks, and the offer made to
your own seat. This offline tool never joins a lobby. Keep network play
on hold. Verify the actual event's pool and restrictions separately.

For example, on Continents and Islands an opposing Harald can raid the
coast. Check an offer with a naval defense option after one civilization
ban and one leader ban.

```sh
python3 -m tools.civ6_control.ffa_draft --map continents_islands \
  --known 7=LEADER_HARDRADA --ban CIVILIZATION_ENGLAND --ban LEADER_HOJO \
  --offer LEADER_DIDO --offer LEADER_GITARJA --offer LEADER_JOHN_CURTIN
```

Gitarja ranks first here. Her plan keeps faith available for warships.
Remove the public pick and Dido wins a tie by identifier. This illustrates
a change in risk tolerance. The other player's location is unknown.

## Rehearse losing both preferred leaders

The default result includes `pick`, up to two `backups` if individual
leaders disappear, and `civilization_backups` if whole civilizations
disappear. Each entry in `ranked` explains its points and any prepared
opening. Recompute after every public pick or ban. A new opponent can
change the ranking.

```sh
python3 -m tools.civ6_control.ffa_draft --map rich_riverlands --leaders
python3 -m tools.civ6_control.ffa_draft --map rich_riverlands --leaders \
  --ban LEADER_JAYAVARMAN --ban LEADER_SEONDEOK
```

The second rehearsal switches to Wilhelmina for river districts. The
`--leaders` form prints ten comma-separated Firaxis IDs in seat order.
Use one fixed roster for both arms of a strategy comparison. A new
roster can change start assignment even with the same map seed.

| Option | Meaning |
| --- | --- |
| `--map` | One of the nine [practice scripts](CPL_MAPS.md) or `highlands`. |
| `--pool` | Repeat for every permitted leader before picks and bans. Defaults to the pinned [roster](../crates/civvis-rules/src/premier/roster.json). |
| `--slot` | The CIVVIS seat, from 0 through 9. Defaults to 0. |
| `--known` | Repeat `SLOT=LEADER_ID` for public opponents. Each keeps its slot. |
| `--ban` | Repeat a `LEADER_…` or `CIVILIZATION_…` ID to remove that leader or all variants. |
| `--offer` | Repeat for each choice the CIVVIS seat may take. Omitting this option leaves all legal choices available. |
| `--variants` | Permit distinct leaders of a single civilization in the practice lineup. Default lineups use distinct civilizations. |

The offer limits only the CIVVIS seat. Unknown opponent slots take the highest
remaining eligible choices for practice. Those invented matchups never
influence the recommendation. A narrow pool can leave a valid pick and
too few opponents. In that case `seats` is null and `--leaders` fails.
An exhausted offer, a contradictory public pick or an unknown ID also
fails. No team sequence, automatic bans or side assignments are applied.

## How to read the ranking

The points express rehearsal priorities. They have no win-rate
interpretation. The [picker](../tools/civ6_control/ffa_draft.py) defines
inland growth, coast, contested borders and flexible plans using the
[civilization abilities](../data/civs.json) and
[BBG changes](../mods/better-balanced-game/civs.json).

* A prepared plan earns two points. The map's preferred plan earns
  three more, a flexible alternative one. A matching opportunity such
  as mountains for Terrace Farms earns three.
* The best matching [start preference](CPL_START_BIASES.md) earns
  three points at tiers one and two, two at tiers three and four, and
  one at tier five. Duplicate rows count once. Placement can fail.
* A public raider on the relevant front gives defensive plans four
  extra points and slow plans a two-point penalty. The rehearsal checks
  naval pressure on Primordial and Continents and Islands and land
  pressure elsewhere. It never assumes a nearby rival.
* Ties break by leader ID. Leaders outside the prepared list can earn
  placement credit and have a null opening. Treat these as gaps in
  practice coverage. The text suggests a line to study and does not
  issue orders or switch an in-game policy.

Reserve new maps for the denial test before tuning points. Record the
public inputs, chosen lineup, build and actual finishes. A legal backup
alone says nothing about performance against humans.
