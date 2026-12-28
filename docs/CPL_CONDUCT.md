# Reviewing conduct in a private 4v4 game

The [Season 6 rulebook](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
prohibits scripts in competition. [The private lab](CIV6_LAB.md#private-cpl-practice-against-rhai)
runs an uncast AI experiment outside the league and the ladder. Every
player uses the same restrictions. Only the observer reads these records.

## Read a game

Run the reviewer on the directory containing the game’s `match.json`.

```sh
python3 -m tools.civ6_control.cpl_conduct /path/to/game/civvis
python3 -m tools.civ6_control.cpl_conduct /path/to/game/control
```

A zero exit code means the checks below found no outstanding review or
missing evidence. Older games may lack the new observations. The reviewer
leaves all source files intact. Check `review` for events and `incomplete`
for gaps. The host keeps the raw game result in the individual match file.
It withholds the paired outcomes if either side needs review or the starts
differ. A full run returns a failure status in those cases. A short setup
test may finish before a game has even created its trade or religion logs.

## What the checks cover

| Rule | Prevention or evidence |
|---|---|
| No aid or emergency missions | The private database overlay deactivates the triggers for eight missions and uses the same empty player set as the RHAI handicap check. The host verifies all eight and the seven ordinary World Congress competitions after loading. Any recorded mission start still requires review. |
| A player may keep one captured city-state over the game | Check transfers against the twelve starting city-states. Look for ownership at the next turn or production before a later transfer. A city missing from its former plot counts as gone only if it was there at capture. A later conquest from an opponent is exempt unless it happens on the same turn. Other transfers are reported separately. |
| No city or [spy trades](https://cpl.gg/rules/exploits/) or early relic trades | Check both the item name and its value type in enacted deals. Review a peace cession against the capture record. Review Great Works traded before turn 20 where the item type is unclear. |
| Gold per turn requires solvency | At the start of each turn from turn two, read net income and check live payments involving negative-income seats. Flag income from another player and payments to a teammate. A later correction may be legal. The reviewer cannot determine whether gold from a dead teammate was spent. |
| Religion and pantheon restrictions | Compare founders, icon tiles and team beliefs. Check repeat pantheons and consecutive turns of unspent pantheon eligibility. |
| Governor moves | Flag Victor returning to a city in the same turn for an Embrasure and city-shot check. For Amani, flag a return within five turns if removing her may have cost suzerainty. |
| Trader resets | Review cancellations or war resets on the following turn. Expiry, plunder and city destruction have separate causes. |
| Liberation | Review each liberation against previous ownership, the survival of the original player and any previous liberation. |

A flagged event is a reason to review the game. Logs can omit same-turn
corrections, and production alone cannot establish every ownership change.
These checks do not cover unlogged actions, all exploit sequences or human
rulings. Preserve the raw records when investigating a discrepancy.

## What the private observer records

The game can finish a short run while the last turn's readings are being
written. The observer sends the turn's city-state holdings, treasury
coverage and suzerainty in one write. Missing turns still require review.

Firaxis creates `Cultural_Identity.csv` on demand. Its absence is consistent
with no city-state transfers when all three callbacks were active, the
twelve original owners remained distinct and stable and no transfer or
liberation fired. A removal by itself can also mean a major lost a city.
For each such removal the observer checks all twelve original plots during
the callback. The reviewer requires twelve independent owners matching
both the preceding and following snapshots, with exact event counts. A
missing snapshot, a removal during the last turn or an earlier archive
with a removal but no callback readings still needs the identity log.

A removal and a transfer can describe the same conquest. The reviewer
counts signals separately from captures and uses the identity log to
distinguish captures and other transfers.

The religion screen looks up the atlas texture and coordinates for a
religion type. The observer compares that tile across all founders,
including opponents, and checks their identities against
`Game_Religion.csv`. A missing icon, a change of founder or missing
observations require review. Older archives without the religion observer
can establish only the recorded type. Repeated eligibility for a pantheon
warrants a closer look at the turn order. It cannot establish intent.

In `DiplomacyDeals.log`, Firaxis can put a city name in the item label
and `CITY` in the value type. When a peace deal says `Ceded`, check the
preceding conquest and resulting owner to distinguish recognition of a
capture from an additional transfer.

Use this command to cross-check disputed deals and short-lived routes.
It preserves every review flag and its exit status stays nonzero while a
flag or incomplete evidence remains.

```sh
python3 tools/civ6_cpl_diplomacy.py "$MATCH"
```

For a city or captive, the report groups enacted items by deal, including
payment in the opposite direction. It looks for the exact terms in the
proposal and acceptance in `DiplomacySummary.csv`. For a peace cession
it also shows the last recorded capture under that name, any same-turn
ownership changes and whether both sides made peace. A name alone cannot
establish uninterrupted ownership.

For a trader reset, compare the two endpoints with the city-state seats
before and after the route. `DiplomacyManager.csv` lists war requests
during that turn. `DiplomacySummary.csv` can also show a city-state joining
its suzerain's war. A request on the same turn may involve a different war.
These records establish neither the trader's purpose nor a player's intent.

`Governors.csv` shows assignments. A governor can go straight to a new
city without a separate departure row. Two leaders can play the same
civilization. The host pairs each assignment with a player number, includes
that number in suzerainty changes and records Amani's city, establishment
and influence at each turn boundary. The reviewer checks those players
against the draft. Missing callbacks, unmatched records and older games
with ambiguous Amani or Victor assignments need review.

Amani's five-turn restriction
depends on the player losing suzerainty as a consequence of a voluntary
move. The observer records within-turn changes from governor and influence
events as well as turn-start readings. A loss or insufficient evidence
requires review. Only a replay can establish intent and the cause of a
loss. The governor log alone cannot establish a second city shot.

`Game_TradeManager.csv` records endpoints and why a route ended. The
reviewer checks the elapsed turns for each matching pair of endpoints.
An independent city-state can also send a trader. A war that ends its
route counts separately under `independent_trader_wars` when the origin
keeps the same minor owner through the next turn and the transfer log
and suzerainty snapshots agree. A conquered city, a missing observation,
a transfer in that interval or a player sending a trader to a city-state
still needs review. The records alone cannot establish intent.

## Turn saves

The Premier host sets autosaves to every turn and keeps all of them in
the temporary game profile. After the game exits it copies the numbered
autosaves into the arm's private `turns/` folder and writes the turn
numbers, byte counts and SHA-256 digests to `turns/index.json`. A gap from
turn one through the last completed turn withholds the pair. The game may
exit before the current turn produces a save.

Run this check on each local archive to verify the saved bytes and turn
coverage. Keep all saves and logs private.

```sh
python3 -m tools.civ6_control.cpl_records /path/to/game/civvis
python3 -m tools.civ6_control.cpl_records /path/to/game/control
```

## Gold agreements

League rules allow gold per turn under specific income conditions. The
default host keeps those agreements possible and flags questionable
payments. For a separate series, `--immediate-gold` requests only lump
sums for both teams. This is a stricter private practice policy. It
disables the duration option for the gold deal item, verifies the loaded
database and checks actual deals. A recurring gold item under this policy
holds the result for review. Other deal terms keep their usual durations.

### Verify recurring payments

The private observer announces `payments=v1` at setup. On every turn
from turn two it records one `CPLPAY` line with the net income of all
eight seats, marking eliminated players with `x`. Each live payment
identifies its sender, recipient, amount, first turn and duration. The
observer uses the same calculation as the Firaxis top panel and checks
each living pair once. A cash payment has no duration. The agent never
receives these observations.

The [reviewer](../tools/civ6_control/cpl_payments.py) checks the roster
against the independent governor readings, the payment terms against
enacted deals and both directions against the income warnings. Teammates
cannot declare war on one another. A missing teammate payment during its
term requires investigation. If the payer dies before the term ends, check
whether the recipient had access to that Gold and spent any of it. The
original agreement alone cannot establish either point.

`gold_deficits` groups successive flagged turns by player. Each entry
gives the first and last flagged turns, minimum net income and what the
next observation shows. `new_incoming` counts Gold per turn from new
agreements signed on the last flagged turn and still active at the next
observation. A player can recover through ordinary income or the expiry
of an agreement. Even a new transfer cannot establish that a deficit
was accidental and immediately corrected. Every original flag remains
under review. Older observers have no such breakdown.

### CIVVIS luxury offers

The private game marks both teams with the same
`CIVVIS_CPL_UNASSISTED` database setting. In these games the CIVVIS
luxury buyer first tries to exchange spare copies. If it needs Gold,
it offers a lump sum equal to its usual 30 payments. An opening bid of
two per turn becomes 60 now. The buyer checks the host's cap and the
actual amount and duration, reserves 60 Gold, and deducts outstanding
offers from the available balance. It skips an unaffordable offer. This
is a choice of trading strategy for private practice. Ordinary games
keep their per-turn offers. The host continues checking the actual deals
on both sides, including trades initiated by the underlying AI.

**Observed limitation.** The gold item’s duration flag alone did not
prevent recurring payments. In two private games before this change,
all 34 recurring offers that became deals came from CIVVIS seats and
matched the luxury buyer’s two-to-eight Gold bids over 30 turns. The
first such purchase in one game was on turn 113. Keep the original
games under review. Use the monitored policy for the league income
rule and keep stricter experiments separate.

## Opening housing

A starting tile with fresh water is the fallback observation. When the
capital is founded on that tile, the observer also checks actual housing
on turn two or three. The private test uses the Gathering Storm standard
of five housing from water plus the Palace. Coastal Australia can pass
without fresh water. Both Mayab leaders ignore water for housing, so the
practice check uses their four starting housing including the Palace and
the BBG capital modifier. These thresholds are the lab’s interpretation
of full housing, subject to a league ruling.

## Combat stacks on a recorded decision board

The [Premier League rules on unit stacking](https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/)
require a player in active combat to separate units of the same category
at the beginning of the turn. Making room cannot include attacking. Check
the exceptions for responding to an attack, and the deletion or relobby
procedure when units cannot separate.

To find turns to inspect in a private practice recording, use one native
seat's events, or the exchanges saved by a verified Workshop trial with
`--save-benchmark`. Use `--no-wrap-x` on a map without east-west wrapping.

```sh
python3 -m tools.civ6_control.cpl_stacks --events run/events.jsonl.gz --wrap-x
python3 -m tools.civ6_control.cpl_stacks --trial private/game.jsonl.gz --wrap-x
```

Each seat contributes one opening per observed turn, regardless of replans.
`threatened` counts openings when an enemy land or naval unit is in sight
within three hexes of an owned City Center, completed Encampment or Harbor,
including their replacements. The reviewer checks that same radius around
each threatened site for groups of land, naval, support or religious units.
`on_site` distinguishes units at the facility itself. Units without a
recognized class can escape detection. Check `unclassified_own_combat`
for unmatched combat units. No other seat's observations fill gaps in sight.

`still_together` reports whether two or more of the original units still
share the original tile on the last later board of that turn. A null value
means there was no second look. A unit might have died or left sight. Check
the turn save and action order before drawing conclusions. The first board
can come after a player has acted, and neither board can establish intent,
which opponent moved first or whether a stack persisted to the end.
