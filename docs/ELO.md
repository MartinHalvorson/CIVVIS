# Elo for Civ AI Agents

> **Looking for the live ratings?** Browse the [ELO Rankings](https://civvis.ai/charts/elo-rankings/) leaderboard, or play against these AI strategies inside Civilization VI with the free [CIVVIS AI fix Steam Workshop mod](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201) ([setup guide](https://civvis.ai/battle-civvis-ai-in-civ-6/)) — normal Civ VI rules (no modded units or balance changes), fast deterministic AI (not an LLM) running 100% offline in Single Player, proven beating Lv 8 Deity with zero AI bonuses.

## In plain English

- **How to read the numbers:** Just like chess Elo, **Lv 4 (Prince) is anchored at 1000**, and by definition of the logistic Elo scale, a **400-point** gap corresponds to roughly **10-to-1** win odds in a head-to-head match.
- **Compare within the same column:** **Firaxis play** ratings come from real Civilization VI games against Civ VI's built-in AI and AI mods; **CIVVIS self-play** ratings come from games inside the fast CIVVIS simulator (checking **Cheating** in self-play also shows CIVVIS strategies rated with King–Deity AI bonuses alongside Firaxis stand-ins). Keep each scale separate.
- **How player names work:** Every entry follows **Level · Player · Version** (for example, `Lv 4 (Prince) CIVVIS LeapOfFaith 20261224` for a no-bonus CIVVIS strategy, or `Lv 8 (Deity) Firaxis` for Civ VI's built-in Deity AI). See [What a player is called](#what-a-player-is-called).
- **No hidden cheats:** Every CIVVIS agent plans strictly through fog of war on only what its civilization can see. Handicap bonuses are tracked separately on the [Scale of Cheating](CHEAT_SCALE.md).

---

A **Civ AI Agent** is one of CIVVIS's controllers frozen at a named genome and given
a gamer handle: `SiegeTheDay` comes for your capital, `MoonshotFactory` races to
the launch pad. Each one carries a measured Elo, and the scale is pinned to
Civilization VI's own difficulty levels, so somebody who beats that game at
Prince can pick a rival that plays at about Prince.

The registry is `strategies::ROSTER` (`src/strategies.rs`). The instrument is
`strategy_elo` (`src/bin/strategy_elo.rs`). The published numbers are
`data/strategy_elo.json`, which the build embeds; this document deliberately
repeats none of them.

## What an agent is

A row in the roster: an id, a handle, a tilt, a chassis, an optional victory
contract and a list of gene tags.

| Chassis | What it is |
| --- | --- |
| `Deployment` | `AdvancedAi` with the deployment genome |
| `Stock` | `AdvancedAi::new()`, the production genes with every opt-in off |
| `Legacy` | `AdvancedAi::legacy()`, the first hierarchical agent |
| `Basic` | `BasicAi`, the scripted baseline |

Every row plans on what its civilization can see, whichever chassis it is on
(`through_fog` in `src/strategies.rs`): the turn is planned on a fog-redacted
copy of the board and the plan is replayed on the board, which may refuse an
order. The three planner chassis use the planner's own executor
(`ai::player::take_turn`) and the scripted one the same frames around its
script (`ai::player::scripted::ScriptedSeat`). The city-states and the
Barbarians are the game's own script and read the board.

The tilt comes from the victory contract (`AdvancedAi::targeting`) and the
genes. A row is frozen: to change what an agent is, add a row under a new id.
Editing one in place leaves its logged games describing something else.

Freezing has a limit worth stating. The row pins the *genome*; the code under
each gene keeps moving with trunk. A rating therefore describes the agent as it
played when its tables were logged, and a large behaviour change calls for
fresh tables (`--log` to a new file).

## What a player is called

Every page uses the same **Level-Player-Version** format. The name shows
which bonuses a player gets, who made the AI and which version played.
Renamed strategies keep their full rating records (`LeapOfFaith` was formerly
`HolyRoller`, `CultureShock` was `TouristTrap`, `HammerTime` was
`ProdMaxxer`, `RunUpTheScore` was `ScoreToSettle`, and `MoonshotFactory` was
`MoonshotMaven`, the name dated readings below may still use).

- **Level**: the one whose AI bonuses the player gets, `Lv 4 (Prince)` for
  none, so for every person and every CIVVIS agent given none. The two steps
  past Deity are `Lv 9 (Deity+1)` and `Lv 10 (Deity+2)`. A mod's bonuses of its
  own are not in it; they are stars on the Scale of Cheating.
- **Player**: who made it and which AI it is: `Firaxis`, `RHAI` (RomanHoliday's
  AI Rework), `CIVVIS LeapOfFaith`, and `Human` or `Centaur` with their name.
- **Version**: a mod's own; for CIVVIS a date in eight digits, `20261224` or
  `20270105` (operator 2026-12-24: "lets use 20261224 instead of 26-12-24"). A
  live game shows the day of the build playing it. A rating shows the day of
  the newest game, or self-play run, it counts.

`strategies::player_name` writes it for the viewer and `elo_page.player_name`
for the site. `ai_username` and `player_username` stay the short handles, which
records are kept under.

## How a rating is measured

Every table is a full game: four majors on the Tiny map, Online speed, 250
turns, the gene screen's length of game. The winner is whoever the engine
declares, including its own score victory at the turn limit.

The Barbarians play Deity at every table, the gene screen's tournament rung
(`TABLE_BARBARIANS`), whatever rung the majors play, so an agent is rated
against the Barbarians its genes were priced against
([DEITY_FIELD.md](DEITY_FIELD.md)). Until 2026-12-13 a table met the engine's
default for a normal game, Emperor's. Each logged table says which it met
(`"barbarians"`; a line without the field met Emperor's), and the fit reads
both: the older tables leave with their runs as the window moves.

The civilizations are drawn from the table's seed, as a lobby draws them, and
each logged table names them (`"civs"`). Until 2026-12-25 they were not: every
table seated Rome, Egypt, Greece and China in that order, with Sumeria and the
Aztecs after them at six players, and Rome and Egypt alone in a duel. The
agents are dealt evenly over the seats, so none was favoured, but a rating said
how an agent does with those few. In the 2026-12-22 run Rome's seat won 62% of
the duels, 37% of the four-player tables and 32% of the six-player ones. A log
that has tables of the new kind is fitted on them alone, and a setup that was
not replayed since still shows its rating with the few.

Every major at a table plans through fog. Until 2026-12-13 it did not: a
roster row was built to plan on the whole board, civvis.ai turned that over at
its own tables and `strategy_elo` never did, so every rating was of agents
that knew the unexplored map, where each rival's army stood and what a city
they had never met was building. No seat was handed more than another. The
operator's ruling when told: "we should abide by honest play at all times,
even when testing. this will also ensure we are rewarding the right genes."
The rows now come fog-honest from the roster, so no table has to ask, and
each logged table says how its seats played, read back from the agents seated
(`"fog_honest"`; a line without the field is a whole-board table). The fit
reads both for the same reason it reads both kinds of Barbarians, and the
whole-board tables leave with their runs. A rating moves while they do: a
gene that paid by knowing what it could not have seen stops paying.
`strategy_elo`'s `every_seat_at_a_table_plans_through_fog` holds the roster
and the rung rivals to it.

The same 30 pool tables played both ways (seed 4242, four majors, 2026-12-13;
a scratch switch that is not in the tree turned the seats over):

| | Whole board | Through fog |
| --- | --- | --- |
| Mean end turn | 167 | 175 |
| Reference agent's mean score (12 seats) | 389 | 394 |
| TrainingWheels' mean score (13 seats) | 375 | 507 |
| OldGuard's mean score (11 seats) | 380 | 410 |
| Processor time for the 30 tables | 147 s | 212 s |

Thirty tables say that the tables play through and what they cost, 1.44
times the processor time, and nothing about who gained: each agent sat ten to
fifteen times. The ratings will say that as the window turns over.

- **Pool tables** seat roster agents against each other at Prince, where the
  rules hand nobody anything. Each round shuffles the whole roster and deals it
  into tables, so every agent sits equally often.
- **Rung tables** measure a Civilization VI difficulty level. The reference
  agent (`strategies::CIV6_REFERENCE`) sits alone in one seat with the rung's
  shipped AI handicap from `data/difficulties.json`, and is rated as the
  entrant `civ6:<rung>`. A hand of roster agents dealt from a shuffle
  (`strategies::dealt`) takes every other seat, each on the terms a person
  gets at that rung. [Why a rung sits alone](#why-a-rung-sits-alone) has the
  reason.

The fit (`strategies::fit`) is the model `elo::win_shares` already states: a
seat wins its table with probability proportional to `10^(elo / 400)`. With two
seats that is the ordinary Elo expectation. It is fitted by maximum likelihood
over the whole log rather than by a running K-factor update, so the result does
not depend on the order the games were played in. Each entrant also gets two
imaginary head-to-head games against an average player, one won and one lost,
so an entrant that has never won still has a finite rating.

The scale is then shifted so that Prince is `strategies::PRINCE_ELO`. At Prince
the reference agent plays with nothing added, so its own rating *is* Prince.
The `sd` column is a bootstrap over tables, relative to that anchor. An agent
with fewer than `strategies::PROVISIONAL_TABLES` tables is shown with a `~`.

Two things keep the published numbers from saying more than the tables do:

- **Bounds.** An entrant that has never lost a table is rated "at least"
  (`bound: "lower"`, shown with a leading `≥`), and one that has never won is
  rated "at most" (`bound: "upper"`, a leading `≤`). The fit can only place such an entrant from one side.
  Every winner is rated "at least" too in a fit where the Prince reference has
  won no table (`strategies::bound`, since 2026-12-22). The tables then say our
  agents stand above Prince and not by how much. The imaginary games put a
  number on it, and the bootstrap gives that number a margin that is far too
  small. Differences between two such agents are still measured.
- **The ladder climbs.** Each rung's handicap contains the one below it, so a
  higher rung cannot truly be easier. Rungs that measure out of order are
  pooled to their weighted mean (`strategies::monotone_ladder`, with Prince
  held at the pin), and the file's `ladder` is what a person is shown. Rungs
  the tables cannot tell apart show the same Elo. The raw fit stays in
  `ratings`.

```bash
cargo run --features developer-tools --profile ci --bin strategy_elo -- \
  --games 240 --rung-games 40 --jobs 4
```

`--games` and `--rung-games` are totals for the log to reach, not amounts to
add. A killed run resumes, and a later run with larger totals only plays the
difference. `--fit-only` refits without playing. Finished tables are appended
to `data/strategy_elo_games.jsonl`.

### Re-rating after the genome moves

The Deployment agents play the default genome, so every defaults update moves
them. Ratings are therefore kept current by **rating runs**: each run adds a
fresh batch of tables under its own label, and the fit uses a window of the
newest runs.

```bash
strategy_elo --run 2026-11-23-15125c4 --add-games 480 --add-rung-games 120 \
  --keep-runs 4 --jobs 3
```

- `--run LABEL` stamps every table the run plays (`"run"` in the log). The
  label starts with the run's date; the scheduled runs add the revision.
- `--add-games N` and `--add-rung-games M` add N pool tables and M tables at
  each rung, numbered on after the newest table of each series
  (`strategies::added_indices`), so they are new deals and seeds. A killed run
  resumes under its label rather than adding twice.
- `--keep-runs K` drops every table outside the newest K runs
  (`strategies::kept_runs`) before fitting. Tables logged before runs were
  labelled count as one run, the oldest.

The published file lists the runs it was fitted on (`runs`) and gives each
rating a `margin95`: the 95% margin of error, `strategies::MARGIN_Z` (1.96)
times the bootstrap deviation. ELO Rankings lists each agent it ranks with
that margin (`1333 ±27`), and so did Win Analytics until 2026-11-23.

**Why a window:** a run's tables describe the genome of its day. A window of K
runs trades freshness for precision: the margin shrinks with the square root
of the tables in it (an agent's was about ±75 at 1,320 tables, ±34 at 4,560
and ±28 at 9,120), while a genome change older than K runs ages out entirely. The
scheduled job keeps K = 4 runs, one every two days, so no table in the fit is
older than about eight days. To narrow the margin further, raise the tables
per run before raising K. (Since 2026-11-24 the runs follow the self-play
batches instead, smaller and more often: [Fresh ratings](#fresh-ratings).)

**Schedule:** on the tournament host a launchd job starts a run every two
days: 960 pool tables, 240 at each rung, twice that at Immortal and four
times at Deity, about an hour and a half on six cores. It borrows six of the
gene screen tournament's nine worker slots for the build and the run, gives
them back, and ships the new ratings as a PR the same way the defaults
updates ship.

The first re-rate, on 2026-11-21, replaced the 11-11 log outright: 1,320
tables (`--games 480 --rung-games 120`) on the 242-gene defaults, replacing
the 660 tables of 2026-11-11 played on about 200. Those 1,320 tables are the
window's first, unlabelled run. A table now costs about 1.6 CPU-seconds (it
was about 35).

| Entrant | 2026-11-11 | 2026-11-21 |
|---|---|---|
| `tourist` CultureShock | 1178 | 1291 |
| `holy` LeapOfFaith | 1128 | 1247 |
| `jack` JackOfAllTrades | 1211 | 1143 |
| `forward` ForwardSettle | 1202 | 1138 |
| `moonshot` MoonshotMaven | 1164 | 1095 |
| `siege` SiegeTheDay | 1137 | 1073 |
| `swing` SwingVote | 1192 | 1037 |
| Emperor (rung) | 1461 | 1287 |
| Immortal (rung) | ≥1660 | 1515 |
| Deity (rung) | ≥1660 | ≥1762 |

The bootstrap deviation is about 35-40 for each agent (a 95% margin of about
±70-80). The upper rungs came down: at Emperor the challengers won 12 of 120
(2 of 60 before), at Immortal 3 of 120 (0 of 60), at Deity none.

### Why a rung sits alone

Until 2026-11-22 a rung table was the other way round: one roster agent as
the challenger, and the rung's rival in every other seat. Two things were
wrong with it.

**It could not see the top of the ladder.** A table says most about a rung
when either side might win it. Over the 240 tables each rung then had, the
lone challenger won 21 at Emperor, 4 at Immortal and none at Deity, so Deity
was published as "at least" and Immortal with a margin of ±158.

**It was not the table the scale is pinned at.** Prince is the reference
agent's own rating: one seat of it, nothing added, among roster agents. Every
agent is rated the same way, one seat among others. A table that holds three
copies of one entrant is a different table, and the fit only joins the two if
a seat's strength does not depend on who sits beside it.

The fit itself is neutral about that
(`the_fit_reads_one_distance_from_either_shape_of_table`), so the games were
asked. On 2026-11-22 both shapes were played side by side and each was fitted
on its own, over the same pool tables:

| Rung | One challenger, the rival in every other seat | The rival alone | Difference |
|---|---|---|---|
| Settler | 873 ±48 (challenger won 147 of 303) | 998 ±46 (rival won 77 of 480) | +126 (3.7 sd) |
| Chieftain | 858 ±54 (challenger won 152 of 303) | 974 ±44 (rival won 68 of 480) | +116 (3.3 sd) |
| Warlord | 910 ±55 (challenger won 135 of 303) | 1012 ±47 (rival won 80 of 480) | +103 (2.8 sd) |
| King | 1008 ±48 (challenger won 102 of 303) | 1188 ±40 (rival won 167 of 480) | +180 (5.7 sd) |
| Emperor | 1329 ±85 (challenger won 21 of 240) | 1507 ±43 (rival won 363 of 480) | +177 (3.6 sd) |
| Immortal | 1610 ±161 (challenger won 4 of 240) | 1660 ±43 (rival won 842 of 960) | +50 (0.6 sd) |
| Deity | ≥1895 (challenger won 0 of 240) | 1954 ±48 (rival won 2,806 of 2,880) | |

The older shape read every rung it could place between about 100 and 180 Elo
low. Three copies of one rival are easier on the fourth seat than the fit
reads from one copy. The likely cause is that three seats running one plan
contest the same prizes; nothing here proves the cause, only the gap.
Immortal and Deity do not disagree, because the older shape could barely
place them.

The same gap had the bottom of the ladder wrong. The older shape put Settler,
Chieftain and Warlord 90 to 140 below Prince and King level with Prince.
Prince was never measured in that shape, so the 90 to 140 was the shape, not
the rung. Measured alone, the three lower rungs sit at Prince within their
margins: what a person is handed there (Combat Strength, experience, gold
from camps) moves these agents little. King's handicap is worth about 190.

So a rung is now measured the way Prince is: its rival alone, among agents.
That makes "this agent rates level with Emperor" a like-for-like statement,
since both numbers come from one seat at a mixed table, and it is a table
either side can win at every rung.

The older tables stay in `data/strategy_elo_games.jsonl` as `"kind": "rung"`
until their runs leave the window. They are not fitted, and a rung table is
logged as `"kind": "lone"`.

The first run in the new shape, `2026-11-22-ca8754f`: 1,920 pool tables, 480
at each rung, 960 at Immortal and 2,880 at Deity (`--rungs`, below).

| Level | Rung | 2026-11-21, older shape | 2026-11-22, alone |
|---|---|---|---|
| 1 | Settler | 880 ±65 | 998 ±46 |
| 2 | Chieftain | 865 ±60 | 974 ±44 |
| 3 | Warlord | 887 ±57 | 1012 ±47 |
| 4 | Prince | 1000 (the pin) | 1000 (the pin) |
| 5 | King | 998 ±63 | 1188 ±40 |
| 6 | Emperor | 1306 ±84 | 1507 ±43 |
| 7 | Immortal | 1584 ±158 | 1660 ±43 |
| 8 | Deity | ≥1868 | 1954 ±48 |

The agents kept their order, and their margins fell from about ±50 to ±28: a
rung table seats three agents where the older one seated one. Most moved by
less than 25. LeapOfFaith moved furthest, 1258 to 1333, and the shape of the
rung tables is not why (it rates 1324 with the older tables fitted instead).
It won 63% of its pool tables in this run, against 48% and 57% in the two
runs before: each run plays the defaults of its day, and they moved its way.

**A rung that wins nearly every table** learns little from each one. Deity's
rival won 2,806 of 2,880 even alone, so it took six times its neighbours'
tables to bring its margin level with theirs. `--rungs deity,immortal` plays
rung tables at the named rungs only, to add tables where the margin is:

```bash
strategy_elo --run 2026-11-22-ca8754f --rungs deity --add-rung-games 960
```

It adds under the run's label, up to that many tables at each named rung.

### Fresh ratings

Operator 2026-11-23: "we should have our benchmarking games update our elo.
as well as our civvis self-play games should update elo too. so elo is always
staying fresh."

**The self-play batches.** The gene-screen tournament's games cannot rate an
agent themselves: every seat there plays a random genome (each default gene
kept with a chance of three in four, each opt-in taken with one in four), so
no seat is a roster agent and a table of them says nothing about one. What
the batches do is move the agents: each published batch may promote genes
into the defaults, and every Deployment agent plays the defaults. So a rating
run now follows them. The tournament host's cadence (`elo_cadence.py`, a script
on that host and not in this repository) starts a run once
a continuous batch has been published on `main` since its last run, no sooner
than six hours after it, and every 48 hours whatever happens; each run is
smaller than the 48-hour runs were and the window keeps more of them, so the
window is about as large and its newest tables are hours old, not days. The
run plays its tables in worker slots borrowed from the same tournament, on
that batch's build, which is as near to self-play updating the ratings as the
tables can come.

**From any checkout.** The host's last published run is 2026-12-13's.
`tools/elo_run.py` plays the same run anywhere: `play` for every scope the site
shows, a quarter of a full run by default, then `publish` to refit them all and
append each history point. The 2026-12-22 run (`2026-12-22-67b309b`) was played
that way on `mbp-m5-pro-64`: a half run, fitted alone, because the window's
other runs were nine days old or more. Its two duel setups have 1,800 tables
each. A duel table seats two players and not six, so 360 of them left margins
of 150 Elo, and the leader of the duel fit is the rival that `--agents
strongest` seats (`tools/civ6_hotseat.py`). A run now seats as many players in
a duel setup as in a six-player one.

**On GitHub's runners.** `tools/elo_run.py play --hosted` plays the same run
without this machine: the rater here lists the tables the run still lacks
(`strategy_elo --list`, a stretch of one series to a line), runners play the
stretches at this checkout's commit (`--series`, through
`tools/hosted_games.py`), and their rows go into the logs here, so `publish`
follows as after any run. The commit has to be on GitHub. The tables go in
batches of what one runner plays in 100 minutes, each batch in the logs when it
is back; the same command goes on after a stop. A table is the table this
machine would have played but for about one in a hundred
(docs/FLOAT_DETERMINISM.md), which a rating does not notice.

What nine days of new defaults did to the four-player ratings, every victory on.
The earlier runs, each fitted alone, had put JackOfAllTrades between 1136 and
1201 since 2026-11-28, and this run leaves the upper rungs where they were:

| Entrant | 2026-12-13, ten runs | 2026-12-22, this run |
|---|---|---|
| `holy` LeapOfFaith | 1617 ±19 | 1826 ±95 |
| `forward` ForwardSettle | 1140 ±19 | 1668 ±93 |
| `swing` SwingVote | 1065 ±22 | 1658 ±95 |
| `jack` JackOfAllTrades | 1156 ±19 | 1657 ±93 |
| `tourist` CultureShock | 1277 ±20 | 1582 ±99 |
| `moonshot` MoonshotMaven | 1076 ±22 | 1480 ±97 |
| `siege` SiegeTheDay | 1078 ±22 | 1374 ±96 |
| Emperor (rung) | 1535 ±28 | 1514 ±117 |
| Immortal (rung) | 1678 ±24 | 1670 ±97 |
| Deity (rung) | 1933 ±27 | 1936 ±94 |

The rungs are the simulator's stand-ins for the Firaxis levels, so this says
nothing about the live game by itself. The margins are wider because the
Prince reference now wins 14 tables in 973, against about 50 in 600 before. In
eight of the eleven named setups it won none, and those fits are bounds. To
measure them from both sides they need a stronger reference than Prince.

The 2026-12-25 run (`2026-12-25-c93012f`) is a quarter of a full one, of the two
four-player fits alone, and is fitted alone. The setups are below. Four
things changed under it: the civilizations are drawn now, computer players'
yield bonus went up one step at every level (#9562), maps follow the shipped
scripts (#9474), and with up to four players everybody defends their cities
against conversion (#9506). The four seats won 127, 121, 111 and 121 of its 480
pool tables, where Rome's had won 328 of 960.

| Entrant | Every victory, 12-22 | 12-25 | Diplomacy off, 12-22 | 12-25 |
|---|---|---|---|---|
| `holy` LeapOfFaith | 1826 ±95 | 1563 ±110 | 1979 | 1645 ±151 |
| `tourist` CultureShock | 1582 ±99 | 1563 ±117 | 1798 | 1688 ±157 |
| `forward` ForwardSettle | 1668 ±93 | 1553 ±112 | 1697 | 1676 ±150 |
| `jack` JackOfAllTrades | 1657 ±93 | 1531 ±115 | 1708 | 1653 ±153 |
| `siege` SiegeTheDay | 1374 ±96 | 1508 ±115 | 1679 | 1603 ±151 |
| `swing` SwingVote | 1658 ±95 | 1445 ±116 | 1710 | 1622 ±153 |
| `moonshot` MoonshotMaven | 1480 ±97 | 1305 ±122 | 1774 | 1401 ±159 |
| `foundry` HammerTime | | 1300 ±115 | | 1386 ±153 |
| King (rung) | 1169 ±141 | 1321 ±135 | 1206 | 1318 ±188 |
| Emperor (rung) | 1514 ±117 | 1613 ±130 | 1626 | 1667 ±159 |
| Immortal (rung) | 1670 ±97 | 1766 ±122 | 1904 | 1854 ±155 |
| Deity (rung) | 1936 ±94 | 1997 ±116 | 2136 | 2039 ±158 |

Most of a margin is the anchor's, since the Prince reference won 10 tables of
446 and 5 of 440, and it moves every entrant alike. The first five are level.

**The eleven setups** were played after it (12-22 → 12-25): the six-player ones
on the same build, the duels on `2f0e59a`, which has that day's changes to how a
duel opens (#9665, #9641, #9677). The upper rungs are rated in every setup now.

| Entrant | Six players, every victory | Diplomacy off | Diplomacy and Religion off | Duel, every victory | Duel, Religion off |
|---|---|---|---|---|---|
| `jack` JackOfAllTrades | 1786 → 1716 | 1650 → 1717 | 1725 → 1719 | 1303 → 1557 | 1418 → 1765 |
| `forward` ForwardSettle | 1748 → 1681 | 1614 → 1683 | 1682 → 1724 | 1298 → 1492 | 1361 → 1746 |
| `holy` LeapOfFaith | 1981 → 1699 | 1844 → 1732 | 1674 → 1748 | 1382 → 1495 | 1372 → 1744 |
| `swing` SwingVote | 1753 → 1689 | 1647 → 1621 | 1671 → 1735 | 1457 → 1527 | 1820 → 1594 |
| `siege` SiegeTheDay | 1631 → 1603 | 1639 → 1628 | 1591 → 1655 | 1169 → 1505 | 1180 → 1733 |
| `tourist` CultureShock | 1832 → 1720 | 1776 → 1707 | 1841 → 1720 | 1296 → 1334 | 1759 → 1708 |
| `foundry` HammerTime | 1395 | 1490 | 1475 | 1276 | 1224 |
| `moonshot` MoonshotMaven | 1782 → 1481 | 1703 → 1530 | 1720 → 1408 | 1291 → 1154 | 1443 → 1281 |
| Emperor (rung) | 1586 | 1548 | 1351 | 1582 | 1728 |
| Immortal (rung) | 1749 | 1829 | 1689 | 1738 | 1823 |
| Deity (rung) | 2048 | 1898 | 1824 | 1998 | 1972 |

In duels the default player now leads, from third with every victory open and
fourth with Religion off: it won 80 and 78 of its 99 pool duels. With six players
the four best agents are within 50 of each other in each setup. Their margins
are 51 to 64, and those fits are bounds, since the Prince reference won no table. The duels' margins are 113 and 152, most
of it the anchor's. In the six setups with one victory open the default player is
within 65 of the leader but where only Religion is (LeapOfFaith, by 160) and where
only Science is (MoonshotMaven, by 84).

MoonshotMaven was rated before it could leave for Culture at Prince (#9743).

**The second run of that day** (`2026-12-25-1a55947`) plays all thirteen fits
again, a quarter of a full run each, on a build that has #9743 and a default
player that opens on Science when no other race is open (#9814). It is fitted
together with the run above, so an arrow here goes from one run to two:

| Entrant | Four players, every victory | Diplomacy off | Duel, every victory | Duel, Religion off |
|---|---|---|---|---|
| `tourist` CultureShock | 1563 → 1614 | 1688 → 1649 | 1334 → 1245 | 1708 → 1745 |
| `holy` LeapOfFaith | 1563 → 1591 | 1645 → 1621 | 1495 → 1432 | 1744 → 1752 |
| `jack` JackOfAllTrades | 1531 → 1580 | 1653 → 1628 | 1557 → 1536 | 1765 → 1747 |
| `forward` ForwardSettle | 1553 → 1575 | 1676 → 1641 | 1492 → 1502 | 1746 → 1754 |
| `siege` SiegeTheDay | 1508 → 1536 | 1603 → 1574 | 1505 → 1427 | 1733 → 1751 |
| `swing` SwingVote | 1445 → 1530 | 1622 → 1595 | 1527 → 1493 | 1594 → 1555 |
| `moonshot` MoonshotMaven | 1305 → 1422 | 1401 → 1496 | 1154 → 1106 | 1281 → 1253 |
| `foundry` HammerTime | 1300 → 1351 | 1386 → 1381 | 1276 → 1268 | 1224 → 1230 |

The margins are 71 to 115, so the first five of a column are level.
MoonshotMaven gained the most with four players, where it may now leave for
Culture.

**With six players only the order means anything.** The Prince reference has won
3 tables of 6,480 there, all where only Diplomacy is open. Elsewhere each rating
is a lower bound, and a second run of the same strength raises it: every one of
our agents went up in the setups with every victory, Diplomacy off, and
Diplomacy and Religion off. Within a
setup the default player is within 65 of the leader but where only Religion is
open (LeapOfFaith, by 171).

Three of the default player's gaps were worked on after this build, and none of
these games show it: it opens on Religion where only Religion wins (#9930), it
signs no pact that keeps it from attacking where only conquest wins (#9896), and
from Emperor or Immortal up it opens differently with three or four players
(#9839).

**The run of 2026-12-26** (`2026-12-26-b7b4472`) plays the thirteen fits again on
a build that has those three changes, and two more: the default player fights a
Culture leader that has more bonuses than it (#10104) and meets a Religion rival
like that early at five and more players too (#10200). The fit now reads three
runs, so an arrow goes from two runs to three:

| Entrant | Four players, every victory | Diplomacy off | Duel, every victory | Duel, Religion off |
|---|---|---|---|---|
| `tourist` CultureShock | 1614 → 1586 | 1649 → 1609 | 1245 → 1321 | 1745 → 1758 |
| `holy` LeapOfFaith | 1591 → 1581 | 1621 → 1606 | 1432 → 1448 | 1752 → 1743 |
| `forward` ForwardSettle | 1575 → 1573 | 1641 → 1614 | 1502 → 1534 | 1754 → 1744 |
| `jack` JackOfAllTrades | 1580 → 1567 | 1628 → 1601 | 1536 → 1549 | 1747 → 1748 |
| `swing` SwingVote | 1530 → 1566 | 1595 → 1580 | 1493 → 1505 | 1555 → 1520 |
| `siege` SiegeTheDay | 1536 → 1520 | 1574 → 1565 | 1427 → 1441 | 1751 → 1733 |
| `moonshot` MoonshotMaven | 1422 → 1481 | 1496 → 1521 | 1106 → 1176 | 1253 → 1350 |
| `foundry` HammerTime | 1351 → 1401 | 1381 → 1405 | 1268 → 1276 | 1230 → 1248 |

The margins are 64 to 97, from 71 to 115 before. The first five with four
players are within 20 of each other, so they are level. MoonshotMaven and
HammerTime, the two last, came nearer in all four columns.

With six players the ratings are still lower bounds that every table raises, and
only the order counts. With every victory open SwingVote leads (1939), then
JackOfAllTrades (1880), LeapOfFaith (1866), CultureShock (1858) and ForwardSettle
(1852), with margins of 28 to 51. HammerTime is last there but rose the most, by
174 where the others rose by 24 to 105. Where only Religion wins, LeapOfFaith's
lead on the default player fell from 171 to 145, and HammerTime is second.

None of these games show what was merged later that day: the fight against a
Culture leader that runs away (#10364), the World Congress votes (#10459,
#10525), Settlers that found near home (#10594) and roads that stop at a cliff
(#10704).

**The run of 2026-12-27** (`2026-12-27-2663b94`) adds 7,620 games
across all thirteen setups. The four-run window now contains 27,061 games.
The four-player log with all victories open had 926 identical repeat rows
from the previous run. Each game counts once. The other twelve logs had
no repeats.

HammerTime's duel opening changed in #10133 and its four-player plan
changed in #9779. The duel and four-player fits exclude 680 and 2,651
older games respectively that seated the previous version. The six-player
fits keep all four runs. Each arrow compares the previous published rating
with the new fit. The change in which games count also moves the ratings,
so the difference alone cannot measure the effect of an opening.

| Entrant | Four players, every victory | Diplomacy off | Duel, every victory | Duel, Religion off |
|---|---|---|---|---|
| `holy` LeapOfFaith | 1581 → 1566 | 1606 → 1579 | 1448 → 1427 | 1743 → 1689 |
| `swing` SwingVote | 1566 → 1540 | 1580 → 1525 | 1505 → 1475 | 1520 → 1507 |
| `tourist` CultureShock | 1586 → 1525 | 1609 → 1534 | 1321 → 1303 | 1758 → 1706 |
| `jack` JackOfAllTrades | 1567 → 1518 | 1601 → 1549 | 1549 → 1505 | 1748 → 1690 |
| `forward` ForwardSettle | 1573 → 1516 | 1614 → 1534 | 1534 → 1492 | 1744 → 1676 |
| `foundry` HammerTime | 1401 → 1515 | 1405 → 1525 | 1276 → 1505 | 1248 → 1556 |
| `siege` SiegeTheDay | 1520 → 1468 | 1565 → 1504 | 1441 → 1367 | 1733 → 1670 |
| `moonshot` MoonshotMaven | 1481 → 1424 | 1521 → 1466 | 1176 → 1163 | 1350 → 1430 |

**The benchmark games.** The tournaments against Civilization VI's own AI
(the Indefinite Benchmarking Tourney and the ones before it) rate the
Firaxis levels themselves, measured on the real AI rather than on our
stand-in. A finished game is a table of six: our seat and five Firaxis AIs
at the game's level. It is fitted on the model above, a seat winning with
probability proportional to `10^(elo / 400)`, so a game against five AIs
rated `r` is our seat's with probability `s / (s + 5 * 10^(r / 400))`.

Our seat is the live decider playing one victory lane, and it is rated as
its twin, the roster agent that plays that lane in the simulator
(`elo_page.TWINS`: a Science game is MoonshotFactory's, a Religious one
LeapOfFaith's, a game with no lane JackOfAllTrades'), at the rating published
when the game began (`data/strategy_elo_history.json`). That is the one
assumption joining the two scales: the twin plays inside Civilization VI as
it plays in the simulator. Each Firaxis level meets only our seat, so the
joint fit of these tables with the simulator's reduces to one equation per
level, which `beta/elo_page.py` solves (`fit_level`): the level's rating is
the one at which our seat's expected wins equal its wins, with the pair of
imaginary games every entrant gets, so a level we have always beaten reads
"at most" (`≤`). Its margin is the fit's own and the twins' margins added in
quadrature.

It is fitted when the site is built, off the run ledger, so the levels move
with every finished game and never wait for a rating run: over the last 30
days for the rating shown (`elo_page.WINDOW_DAYS`; 7 until 2026-12-22, when a
category's week held 26 to 49 games for five levels and left Immortal with
no figure), and once a day for the line over time.

**The agents in Civilization VI.** The same games rate our agents there too
(operator 2026-11-28: "we should also have data on the player strategies
playing firaxis civ 6. please fill that out too"). An agent's games are the
ones its lane played in those 30 days (`elo_page.TWINS` again: the Religious
lane's games are LeapOfFaith's). Each is a table of the agent and five AIs at
the level's rating as just fitted, and the agent's rating is the one at which
its expected wins equal its wins, with the pair of imaginary games every
entrant gets (`elo_page.seats`, which hands the tables to the fit a person's
games get, `fit_person`). Its margin is the fit's own and the levels' margins
added in quadrature, and it carries the agent's record level by level. An
agent whose lane played no benchmark game in the window has no rating there.

What it measures: the levels were placed by reading every lane's agent at its
simulator rating, so the agents' ratings in Civilization VI come out near
their simulator ratings on average by construction. The finding is the
spread, how the agents stand to one another inside the real game: an agent
that wins more of its games against the same levels than its simulator rating
foretold stands above it, and one that wins fewer stands below.

The first reading (2026-11-29, read against the 6P Continents Online fits;
442 games with the Diplomatic victory off and 180 with it on in the 7 days).
Diplo off: LeapOfFaith 1788 ±204 (48 of 181; 1837 in self-play), CultureShock
1532 ±303 (1 of 52, all at Deity; 1588) and MoonshotMaven 1467 ±221 (47 of
209, none of 115 at Deity; 1363). Diplo on: MoonshotMaven 1620 ±254 (75 of
125; 1418 in self-play) and LeapOfFaith 1528 ±273 (26 of 55; 1920). With the
Diplomatic victory on the Science lane stands over the Religious one in
Civilization VI where self-play has them the other way round, though each is
inside the other's margin.

The first reading (2026-11-24, 326 games): Lv 8 Deity 1198 ±103, Lv 7
Immortal 1153 ±165, Lv 6 Emperor 824 ±124, Lv 5 King 747 ±179, Lv 4 Prince
at most 397. The simulator's Difficulty dial puts the same levels at 1954,
1660, 1507, 1188 and 1000. Two readings of different things, and the gap is
the finding: our stand-in, `stock` with Deity's handicap, is a far stronger
rival in the simulator than Civilization VI's own AI with that handicap is in
the game. Our seat wins 14.5% of its Deity games, where an equal seat at a
table of six would win 16.7%. Two cautions: the table of one seat against
five copies of a rival is the shape that read our own rungs 100 to 180 low
([Why a rung sits alone](#why-a-rung-sits-alone)), and the games pooled the
Diplomatic victory on and off as the benchmark deals them. They no longer do:
[Diplomatic victory on and off](#diplomatic-victory-on-and-off).

**By games won (2026-12-23).** The two readings above are not on one scale:
the simulator's levels stand at the newest fit and the real ones at the fits
of the days their games were played, and on 2026-12-23 an agent's rating moved
200 to 600 points in one refit. So the comparison is now of games won, one
CIVVIS strategy against five rivals of a level, on 6P Continents at Online
speed: `strategy_elo --one-seat`, 1,152 games with the live seat's rules on
(`--rules`) and its votes in the World Congress, beside the real games of the
30 days before each kind's newest.

| Level | Real, every victory | Simulated | Real, Diplomatic off | Simulated |
|---|---|---|---|---|
| Lv 8 Deity | 60 of 160 (38%) | 53% | 35 of 313 (11%) | 15% |
| Lv 7 Immortal | 10 of 31 (32%) | 76% | 10 of 50 (20%) | 34% |
| Lv 6 Emperor | 25 of 31 (81%) | 86% | 23 of 52 (44%) | 75% |
| Lv 5 King | 22 of 27 (81%) | 100% | 22 of 32 (69%) | 98% |
| Lv 4 Prince | 27 of 27 | 100% | 33 of 33 | 99% |

The simulated rates are MoonshotMaven's and LeapOfFaith's, weighed by the real
games of each. The rivals are the `stock` agent with the level's bonuses, and
no free boosts at a new era (#8891). Before that change the simulator's Deity
rivals launched at a median turn 176, and our seat won 45% of its games with
every victory allowed and 2% with the Diplomatic one off. They now launch at
188 and the real ones at 186: the simulator's Deity is no longer the harder
under either table, and with every victory allowed it is the easier. Our seat
wins by Diplomacy in the simulator (291 of 446 wins) as in the game (109 of
144).
Unreviewed Gen AI Charts draws it (`data/research/simulated_levels.json`).

**The seat must vote.** An agent with a victory of its own that is not
Diplomacy sits out every World Congress session unless
`AdvancedAi::enable_tournament_ballots` is called. `gene_screen` calls it, and
since 2026-12-24 `strategies::build_named` does for every agent of the roster
but the scripted and frozen ones, so rated tables and the website seat agents
that vote (operator: "yes"). In every table rated before that, LeapOfFaith,
MoonshotMaven, CultureShock and SiegeTheDay never voted, where Civilization VI
makes every player vote on every proposal: a rating from before and one from
after are of different games. The first count of this table was made with a
seat that did not vote, and gave Deity 4% with every victory allowed.

**Elo over time.** Every published fit is a point in
`data/strategy_elo_history.json` (`tools/strategy_elo_history.py`: the
rating run appends one before it commits, `backfill` rebuilt the fits since
2026-11-11 from git, and `tools/test_strategy_elo_history.py` fails a
revision whose newest point is not the published file). ELO Rankings
(`beta/elo.html`, under Charts/) draws the top ten agents from fit to fit
and the five Firaxis levels day by day on one axis.

### Diplomatic victory on and off

Operator 2026-11-24: "add a second elo for games with diplo off. we should
maintain this because diplo on or off makes a big difference."

Every rating is kept twice: for games with every victory on (the stock game,
everything above) and for games with the Diplomatic victory switched off.

- **The agents.** `strategy_elo --no-diplo` plays every table with
  `victory_conditions.diplomatic` off and the other five on, and keeps its own
  log, fit and history: `data/strategy_elo_no_diplo_games.jsonl`,
  `data/strategy_elo_no_diplo.json` (`"diplomatic": false`) and
  `data/strategy_elo_no_diplo_history.json`. Each logged table says which game
  it was (`"diplomatic"`; a line without it is from before the switch, a stock
  game), and a fit reads only the tables played its way, so the two can never
  mix. The recipe is the stock one, pool and rung tables alike, so the two
  ratings of an agent differ only in the switch.
- **The Firaxis levels.** The benchmark games are split by their own run's
  switch, the split Win Analytics' two win-rate tables make
  (`research_page.switches`). A diplo-off game is rated with our seat at its
  twin's diplo-off rating, a diplo-on game at the stock one. A game whose run
  does not say how it was set is in neither reading.
- **A game rates its own category.** Since 2026-12-05 (operator: "games from
  this tourney should update the respective cateorgy for our elo scoring and
  win rates") a game stands in the reading of the category it was played in,
  the table of win rates it counts in on Home and Win Analytics
  (`research_page.rate_table`, read by `elo_page.benchmark_games`): 6P
  Continents with the Diplomatic victory on, with it off, with the Religious
  victory off as well, or the 2P Pangaea duel for Domination and Score. The
  last two are readings of their own (`elo_page.CONTROL`, the record's
  `control`, a column each in the table under Civilization VI), each read
  against the nearest published fit of our seat's twin, since no setup is
  fitted for either: the six-player Diplomatic-off fit, and the two-player
  Religion-off one, a duel as one AI against our seat. Before, both kinds
  stood in the Diplo off reading with the six-player games, and the
  benchmark's own duels (T9) in none. T11 plays all four kinds, and every
  game of it moves the one rating its kind has.
- **Kept fresh.** Every rating run (`tools/elo_run.py`, or the host's cadence
  with `no_diplo` in its `elo.json`) plays the same recipe a second time with
  `--no-diplo` and ships both fits in the run's one PR;
  `tools/strategy_elo_history.py append` appends each published fit to its own
  history, and `check` fails a revision whose diplo-off history does not end at
  its published fit, as it does for the stock one.

The graph on ELO Rankings has a switch between the two readings, and the one
Elo table, on every page that shows it, a column for each (below, "One table
on every page").

**Only the strategies Civilization VI can test.** Every Elo table on the site
lists the same CIVVIS AI strategies: the ones an official game can rate
(operator 2026-12-12: "remove the civvis ai strats we cannot properly test
for. we should only have testable strategies in the elo rankings"). An
official game seats the live decider on a victory lane or on none, and that
seat is rated as the roster agent that plays it (`elo_page.TWINS`,
`ADAPTIVE`): Science is MoonshotFactory, Culture CultureShock, Religion
LeapOfFaith, Diplomacy SwingVote, Domination SiegeTheDay, Score RunUpTheScore
(since 2026-12-31; the live lane played no plan of its own before), and no lane
JackOfAllTrades. The expansion and production openings are ForwardSettle and
HammerTime. Those nine are `elo_page.TESTABLE`. The other three, ByTheBook,
OldGuard and TrainingWheels, are genomes
of the simulator alone: no game in Civilization VI seats one, so no game against the
Firaxis AI can test its Elo, and it has no row in the Elo table and no line on
the graph, in Firaxis play or in self-play. The record leaves them out of
every reading (`elo_page.listed`, `agents`, `scoreboard`) and names them under
`unlisted`; the table says in self-play that only the strategies Civilization
VI can test are listed. Nothing else changes:
`strategy_elo` rates all twelve in the simulator, the published files carry
each one from its first rating run on, and the game's own lists of agents (below) are the whole
roster. A strategy joins the tables the day a seat in Civilization VI is
rated as it, which is a row in `TWINS`.

**RunUpTheScore** (`tally`, 2026-12-30) runs up the score for the first part of
the game and then plays for whatever ends it
(`src/ai/advanced/runs_up_the_score.rs`), on the deployment genome as it is. It
fills every district slot, and from turn 60 of 250 its queues, Gold and Faith go
to the cheapest points, mostly wonders and districts. What comes next depends on
the victories open:

- **Another victory is open:** at turn 80 it turns to Science, or to Diplomacy or
  Culture where Science is closed. In a duel it takes the victory a stalled
  conquest takes there: Diplomacy, or Culture with Religion closed. With three
  players or more it stays on Science when it trails.
- **Only Score is open:** it befriends every neighbour except one, goes to war for
  that one's cities from turn 105, and spends the last 20 turns on what scores.

Prince, Online, 250 turns, on Continents at six seats and on Pangaea in duels. The
lead is its score less the mean of the other strategies at the table:

| Table | Plan | Seats | Lead at turn 75 | Lead at turn 100 | Wins |
| --- | --- | --- | --- | --- | --- |
| Six seats, every victory open | Never turns | 160 | +5 | +44 | 3% |
|  | Science at turn 75 | 320 | 0 | -2 | 22% |
|  | **As it plays now** | 640 | +61 | +65 | 17% |
| Six seats, Diplomacy closed | Never turns | 120 | +7 | +41 | 5% |
|  | Science at turn 75 | 280 | +8 | +15 | 24% |
|  | **As it plays now** | 480 | +60 | +59 | 19% |
| Duel, every victory open | Never turns | 140 | +11 | +67 | 26% |
|  | Its victory at turn 75 | 308 | +16 | +32 | 52% |
|  | **As it plays now** | 168 | +84 | +106 | 52% |
| Duel, Religion closed | Never turns | 120 | -3 | +74 | 20% |
|  | Its victory at turn 75 | 288 | 0 | +22 | 62% |
|  | **As it plays now** | 168 | +75 | +94 | 63% |

The first two rows of each group are the same strategy without the points push,
partly on other maps than the third. Turning at turn 100 instead won 5 games of 100
fewer than at turn 75 (standard error 1.4), and Culture won 0 to 8 of 100.

At six seats two versions of it sat at most of those tables. They race each other
for the same wonders, so the one that starts first looks better than it is. Measured
again with one at a table, the same 400 maps, seats and opponents for each version,
every victory open at half of them and Diplomacy closed at the other half (standard
errors in brackets, against the plan as it is):

| Six seats, one at a table | Lead at turn 75 | Lead at turn 100 | Wins | Wins against the plan |
| --- | --- | --- | --- | --- |
| **As it plays now**: points from turn 60, a victory from 80 | +79 | +89 | 22.5% | |
| No push for points | +3 | +15 | 25.5% | +3.0 (2.2) |
| Points from turn 45 | +85 | +83 | 21.0% | -1.5 (2.2) |
| A victory from turn 100 | +79 | +122 | 17.0% | -5.5 (2.1) |

The push is kept because a high score is what this strategy is for. It may cost about
3 games of 100, which these maps cannot tell from chance. Starting it at turn 45 is
not worth it at two to six seats (larger tables were not measured this way). It is 6 points (2) behind by turn 100 at six seats
and at five, and 10 (2) behind at three and four, where it also won 6.3 fewer of 100
(2.0). In duels it is 13 to 15 behind and won 5.8 fewer (2.3). More Settlers early do
not pay either. A free one on turn 25 is worth 16 points (3) more at turn 100 than its
price in production. But a plan that trains one more at a time has no higher score
and won 2 to 3 fewer of 100 (400 maps, standard error 2).

Until 2026-12-31 a Science seat that trailed was sent on to Diplomacy with every
victory open and three to six players, and this one trails in about four games of
five at turn 80. The table above is from before that ended. Both ways at every table,
on new maps (at six seats a third version sat there too, so the lead is over three
others):

| Seats | Tables | Lead at turn 75 | Lead at turn 100 | Wins, sent to Diplomacy | Wins, stays on Science |
| --- | --- | --- | --- | --- | --- |
| 6 | 640 | +39 | +41 | 10% | **36%** |
| 5 | 200 | +53 | +62 | 8% | **39%** |
| 4 | 200 | +50 | +60 | 19% | **41%** |
| 3 | 200 | +62 | +80 | 28% | **49%** |

The leads are the seat's that stays. With one of it at a table, at six seats with
every victory open, it won 17.2% leaving and **41.6%** staying (250 maps, +24.4,
standard error 3.1). With Diplomacy or Religion closed it was sent
to Culture instead, at most sizes, and staying won 17 to 36 more of 100 there. So
now it stays wherever three or more play. `docs/VICTORY_GENES.md`, section 12, has
those games and MoonshotFactory's, which gained as much.

With Score alone, before the points push of 2026-12-31: 160 tables of six on
80 new maps, each played twice with the seats moved, Prince, Online, 250
turns, Score alone:

| Seat | Its wins | Its mean score |
| --- | --- | --- |
| RunUpTheScore | 62 of 160 (39%) | 1,442 |
| LeapOfFaith | 34 (21%) | 1,291 |
| SiegeTheDay | 20 (12%) | 1,152 |
| The same seat without the plan (`jack@score`) | 17 (11%) | 1,235 |
| MoonshotFactory | 16 (10%) | 1,171 |
| HammerTime | 11 (7%) | 1,245 |

An even share is 17%. With Score alone the others play for it too. Against the
same seat without the plan its win rate was 28 percentage points higher (standard
error 5) and its score 207 higher (standard error 78), with each map counted once.

At smaller tables, Score alone again, against the same seat without the plan:

| Seats | Tables | Its wins | Without the plan | Score gained (standard error) |
| --- | --- | --- | --- | --- |
| 4 | 160 | 51 (32%) | 37 (23%) | 165 (86) |
| 2 | 200 | 110 (55%) | 90 (45%) | 485 (65) |

The gain in wins is 9 points at four seats (standard error 6, so it may be
chance) and 10 at two (standard error 5).

The points push on top of that plan, again with Score alone: 60 of 160 seats won
(38%) against 45 of 160 without it (28%), and 97 points more at the end. Neither
difference is more than chance (standard errors 5 and 115); the lead of 60 more
points at turn 75 is.

RunUpTheScore is available by name, in the watched rotation and in mixed
games. Earlier live Score games keep their original attribution.

**SiegeTheDay** (`siege`) has a plan of its own
(`src/ai/advanced/friendship_waits_for_the_war.rs`), on the operator's word of
2027-01-01: "the purpose of siege the day is to conquer other civs. that is the end
goal of this strategy. domination conquest victory. we should sparingly befriend
other civs, only when we are sure we will not want to attack them before the
friendship expires".

It plays conquest to the last turn. Every other seat assigned Domination gives a
conquest up that has taken nothing: at turn 75 of 250, or about turn 120 in a game in
Civilization VI.

It signs a friendship or an alliance only when that is sure to end before it could
want the war. Either bars a war for 21 turns on Online. For each rival it works out
the earliest turn it could want to attack, which is turn 80 at the earliest, or turn
120 where only conquest and the count can end the game:

- **At peace** it refuses every rival its army could be one and a half times as large
  as within those turns, growing as fast as it does in one spell in twenty. The only
  ones it signs with all the same are allies of the rival it wants to fight first: a
  rival's allies answer a war on it, unless a pact with the attacker keeps them out.
- **At war** its army is busy for about 25 turns, and a friend does not attack it in
  the back. It refuses only whom it could beat already, allies and all, and whoever is
  next as the war nears its end.

It also holds a war off while the rival's allies would outweigh it, an air strike
included, unless the rival is about to win.

**Conquest to the last turn** (2027-01-01). Prince, Online, 250 turns, one SiegeTheDay
at the table, each map played as it was the day before and as it was from then on, on
maps not used to choose its numbers:

| Open victories | Seats | Maps | Rivals' cities it ended with | Won by conquest | Won in all | Of the rivals it had met, its friends (from turn 60 on) |
| --- | --- | --- | --- | --- | --- | --- |
| All | 6 | 120 | 0.2, now 2.3 | 0, now 0 | 8, now 9 | 78%, now 61% |
| All | 4 | 120 | 0.5, now 2.0 | 0, now 1 | 28, now 8 | 58%, now 45% |
| All | 2 | 80 | 0.2, now 0.9 | 2, now 17 | 39, now 21 | 0%, now 0% |
| Domination and Score | 6 | 200 | 4.1, now 3.8 | 0, now 0 | 43, now 41 | 78%, now 74% |
| Domination and Score | 4 | 200 | 3.9, now 3.6 | 3, now 1 | 44, now 47 | 69%, now 66% |
| Domination and Score | 2 | 80 | 0.2, now 0.8 | 7, now 24 | 33, now 29 | 82%, now 42% |

With every victory open it takes many more cities and wins fewer games: at four seats
and in duels most of the wins it gave up were Diplomatic. At six and at four it almost
never takes every capital before somebody else's race ends the game, about turn 170.
Where only Domination and Score are open it had never left conquest against several
rivals, so there the friendships are all that changed: cities and wins are within
chance, and it was wiped out in 41 of 400 maps where it was in 30, which is within
chance too.

**Fewer friends** (2027-01-02). Until then every rival but the first in line was taken
to be safe, each for 25 turns more, at peace too. But of the pacts it signed at peace
with a neighbour it outweighed, about 40% stood in the way of a war it was free to
open; of those it signed with neighbours while at war, 2% to 4% did. The rule above
played against that one, on maps not used to choose it. "Nobody left to fight" counts
the turns it was at peace and had the army for a war, but only on friends:

| Open victories | Seats | Maps | Friends among the rivals it had met, at peace once wars begin | Turns a game with nobody left to fight | Rivals' cities it ended with | Won in all |
| --- | --- | --- | --- | --- | --- | --- |
| All | 6 | 300 | 71%, now 47% | 4.9, now 2.7 | 2.1, now 2.2 | 18, now 13 |
| All | 4 | 300 | 55%, now 35% | 2.1, now 1.2 | 2.2, now 2.0 | 19, now 12 |
| All | 2 | 100 | 0%, now 0% | 0, now 0 | 0.8, now 0.8 | 29, now 29 |
| Domination and Score | 6 | 200 | 80%, now 64% | 5.8, now 3.9 | 4.7, now 4.5 | 46, now 46 |
| Domination and Score | 4 | 200 | 70%, now 62% | 4.6, now 4.3 | 3.4, now 3.4 | 47, now 43 |
| Domination and Score | 2 | 100 | 22%, now 2% | 0.4, now 0 | 1.0, now 1.0 | 42, now 42 |

It conquers as much as before: every difference in cities is within chance. It pays in
safety where only Domination and Score are open: at six and four seats it was attacked
0.7 times a game instead of 0.6, and wiped out in 59 of 400 games instead of 31. With
every victory open it won 25 of 600 games there instead of 37.

Stricter rules cost it conquests, cities a game against the rule they were played with:

| Rule | Every victory open | Domination and Score |
| --- | --- | --- |
| At war as at peace | 1.7 against 2.1 (540 maps) | 3.7 against 3.7 (800 maps) |
| The same, and a friend has to be a strong neighbour or an ally of the next target | 1.5 against 2.1 (300 maps) | 3.3 against 3.7 (400 maps), wiped out in 81 against 39 |
| At peace, no exception for the next target's allies | 2.2 against 2.2 (300 maps) | 1.6 against 3.6 (400 maps) |

The last one shows what its friends are for. Where only Domination and Score are open
it opened 0.4 wars a game instead of 1.1: with no pact to keep them out, every rival's
allies stood behind it. Looking out for wars from
turn 80 where only conquest and the count can end the game took 3.7 against 4.0.
Holding every war off until its army is one and a half times the rival's took 4.0
against 5.3.

**The scale of cheating.** The home page carries the ranking too, over its
benchmark, in the operator's format (2026-11-27: "put the elo chart at the
top of home/ too, above the benchmarks. expand the format to: Player. Scale
of Cheating. ELO (Diplo Off). ELO (Diplo On)", and under it "Prince 0, King
1, Emperor 2, Immortal 3, Deity 4", then "Mods"). The scale says how far the
game helps a player. Civilization VI hands its own AI its bonuses by level,
in steps over Prince, where it hands it none (`data/difficulties.json`: at
each step more yield, Combat Strength, experience and free units), and the
scale is the count of those steps. What the table says each step gives is held
to that file by `beta/elo_table_test.py`. Since 2026-12-08 the scale runs
two steps past Deity (operator: "add a lv 5 and lv 6 on the cheat scale (so
what a lv 9 ai and a lv 10 ai would cheat at)"): Lv 9 at 5 and Lv 10 at 6
([CHEAT_SCALE.md](CHEAT_SCALE.md)), which only a mod has been rated at. An
agent is rated unhandicapped and a person plays as people do, so both stand at
0; that is what makes the column worth reading beside the Elo, a Deity AI at 4
against an agent at 0.

**The first reading** (2026-11-24; the agents from one run of 1,800 diplo-off
tables, `2026-11-24-d27f49f`, so their margins are about ±60 against the
stock fit's ±25 until the window fills). The difference is in the real game,
not in the simulator:

| Lv | Benchmark, diplo on | Benchmark, diplo off |
|---|---|---|
| 8 Deity | 1125 ±113, won 32 of 157 | 1451 ±187, won 3 of 87 |
| 7 Immortal | 1004 ±242, 3 of 8 | 1165 ±175, 5 of 27 |
| 6 Emperor | 750 ±250, 6 of 8 | 900 ±141, 15 of 30 |
| 5 King | 647 ±281, 7 of 8 | 794 ±205, 9 of 13 |
| 4 Prince | ≤582, 8 of 8 | ≤452, 13 of 13 |

Our seat wins a fifth of its Deity games with the Diplomatic victory on and
one in thirty without it, so Deity reads about 325 Elo stronger when the
Diplomatic victory is off. In the simulator the agents move far less: every one
is within its margin of its stock rating (LeapOfFaith 1312 against 1341,
JackOfAllTrades 1193 against 1146, SwingVote 1074 against 1047), and the
stand-in ladder reads Deity 1915, Immortal 1737 and Emperor 1574 against 1971,
1661 and 1513. The simulator's tables end in a Diplomatic victory too seldom
(270 of the stock fit's 10,920, 2.5%) for the switch to move them much; the
benchmark's do not.

## One rating for each setup

Operator 2026-11-27: "lets add victory type cols to elo rankings and move elo
rankings to the top full wdith of tournaments. 6p Continents Online (Diplo
off, Diplo on, science, culture, religion, diplomacy, domination, score) , 2P
Pangaea (religion off, religion on). we can elo for each, sortable by score".

`strategy_elo --setup <name>` plays every table at one named setup (`SETUPS`
in `src/bin/strategy_elo.rs`): its seats, its map and the victories that can
end it. Each keeps its own log, fit and history, `data/strategy_elo_<name>_games.jsonl`,
`data/strategy_elo_<name>.json` and `data/strategy_elo_<name>_history.json`
(the name with `_` for `-`), and every logged table carries `"setup"`, so a
fit reads only its own tables and the stock and diplo-off fits, which carry
none, read none of these.

| Setup | Seats, map | Victories that can end a table |
|---|---|---|
| `continents6` | 6, Continents | all six |
| `continents6-no-diplo` | 6, Continents | all but Diplomatic |
| `continents6-no-diplo-religion` | 6, Continents | all but Diplomatic and Religious |
| `continents6-science` | 6, Continents | Science alone |
| `continents6-culture` | 6, Continents | Culture alone |
| `continents6-religion` | 6, Continents | Religious alone |
| `continents6-diplomacy` | 6, Continents | Diplomatic alone |
| `continents6-domination` | 6, Continents | Domination alone |
| `continents6-score` | 6, Continents | Score alone |
| `pangaea2` | 2, Pangaea | all six |
| `pangaea2-no-religion` | 2, Pangaea | all but Religious |

All are Online speed, 250 turns, at Prince. A table nobody wins by its one
victory before the turn limit is settled on score, as every table the engine
leaves undecided is (`"score-at-cap"`), and the published `victories` count
how many were: a victory the simulator seldom reaches (Diplomatic, 2.5% of
stock tables) is mostly a reading of score.

The stock and diplo-off fits are four-player tables on the default map
(Pangaea); `continents6` and `continents6-no-diplo` are the same two games at
the benchmark's own size and map. `continents6-no-diplo-religion` is the third kind of 6P
Continents game the tournaments play (T11's "no diplo or religion"), and the
third column of Home's scoreboard (operator 2026-12-06: "a third
noncheating new table with 6P continents no diplo no religion"); once its fit
is published, the benchmark's games of that kind are read against it.

### The strategies with an AI's bonuses

Operator 2026-12-30: "we should test and rank our top CIVVIS strategies at
higher cheat levels too". The nine strategies the site's Elo table lists
(`strategies::RATED_WITH_BONUSES`) are rated with the bonuses Civilization VI
hands its own AI at Lv 5 (King) to Lv 8 (Deity), one to four steps on the
Scale of Cheating, in the four setups the table has a column for.

- **The tables.** `strategy_elo --add-bonus-games N` adds N tables for each
  step. Every seat is one of the six. Half of them play with that step's
  bonuses and half with one step fewer, and the next table seats the same hand
  the other way round (`strategies::dealt_with_bonuses`). So each level is
  measured against the one below. Deity against nothing would be won nearly
  every time and say little about how far apart the two are.
- **Five steps for four levels.** Lv 5 (King) is one step over Lv 4 on the
  Scale of Cheating and two over a CIVVIS strategy at Lv 4: it pays 40%
  Production, Prince pays its own AI 20%, and a CIVVIS strategy without
  bonuses gets none. The first run played Lv 5 straight against no bonuses.
  Lv 5 won 180 duels of 180 and 175 six-player tables of 180, which says far
  ahead and not how far. So the first step is what Prince pays its own AI
  against nothing, and the second is Lv 5 against that
  (`strategies::BONUS_STEPS`). The step between is fitted and not listed. The
  360 tables of the first run stay in the fit.
- **The fit.** The ratings without bonuses are held where their own tables put
  them, and the strategies with bonuses are placed beside them
  (`strategies::fit_beside`): no other rating moves. They are the `boosted` part
  of the published file, by strategy and step, and the page reads them there
  (`elo_page.with_bonuses`).
- **The imaginary games.** Every fit here gives each entrant one win and one
  loss that nobody played, so that no rating is infinite. For these they are
  against the average strategy with the same bonuses, not the average of all.
  Against the average of all, the imaginary games of all 24 entrants pulled on
  the few tables that say how far Lv 5 is from no bonuses: on simulated tables
  at 191 Elo a step, Lv 8 came out 590 above no bonuses instead of 764 from a
  full run, and 334 from a quarter of one. The other way it is 768 and 779.
  Each step as a whole also has one win and one loss against the step below.
  A step that has not lost a real table to the one below is listed as "at
  least" (`≥`), and so is every step above it.
- **A window of their own.** `--keep-runs K` counts the newest K runs with
  bonus tables apart from the newest K without, so a run of either kind drops
  nothing of the other. `tools/elo_run.py play` plays both kinds, and with
  `--bonuses` only this one: in a full run 240 tables a step in each six-player
  setup and 720 in the duel, which seat each strategy 120 times at a step's
  own tables.
- **What the first two runs say** (2026-12-30, 3,600 tables). Each step's
  bonuses won 67% to 90% of the tables against one step fewer, and on average
  a level is worth 140 to 450 Elo over the one below. MoonshotMaven leads at
  every level in the three six-player setups; in the duel LeapOfFaith leads at
  Lv 5 to Lv 7 and CultureShock at Lv 8. LeapOfFaith won none of its 60 tables
  at Lv 8 with the Diplomatic victory off, so it is listed there as "at most"
  (`≤`). Margins are ±150 to ±280, so neighbours on the table are often not
  told apart.
- **The count on the page.** The line over the table counts these tables among
  the simulated games while Cheating lists a level over Lv 4.
- **What differs from a table without bonuses.** A seat with none is handed
  what any seat at a Prince table is, nothing. The agents' forecast of who will
  win has no fit for tables where seats have different bonuses
  (`learned_clock`), so there every agent goes by its general one.

These are ratings of self-play. How much a step is worth to a CIVVIS strategy
in Civilization VI itself needs real games with `--agent-cheat-level`.

## Home: from the verification games alone

Home ranks by Civilization VI's games and nothing else (operator 2026-12-07:
"civvis elo rankings on home/ should be based only on the verification games
played against firaxis. not on self play", and "lets make lv 4 prince
firaxis ai baseline at 1000. everything else works off of that"). The
benchmark figures above still lean on self-play: a level is placed by reading
our seat at its twin's simulator rating, and an agent is rated against the
levels so placed. Home's reading (`elo_page.verified`) reads no simulator
figure. In each category it rates the agents (a lane's games are its twin's)
and the levels together from the benchmark games of the last 30 days, on the
benchmark's model (our seat wins against `k` AIs rated `r` with probability
`s / (s + k·10^(r/400))`), with Lv 4 Prince held at 1000: Civilization VI
hands its own AI no bonus there, and every other figure is measured from it.
What the fit takes for granted before a game is read is below ("Levels climb
in steps"). A category with no game against Prince in the
window has no figures, because nothing in it can be measured from Prince:
6P Continents with the Diplomatic and the Religious victory off had never met
Prince on 2026-12-07. Home's scoreboard, below, is read from it.

**Levels climb in steps.** Until 2026-12-23 each player here had the usual
imaginary pair, one game won and one lost against a player at 1000, and
nothing else: Lv 7 Immortal's games said nothing of Lv 8 Deity, and every
margin was about ±370, because each is a distance to Prince, which has won one
of its 103 games against us. But the levels are one AI given one more helping
of the same bonuses each time (`data/difficulties.json`), and the fit now knows
it (`elo_page.kin`). An AI at a level is Prince and a step for each level over
it, the steps alike and not the same; a mod is that ladder moved by an amount
of its own; our strategies are a group. How much a step is worth, and how far
our strategies stand from the AIs, is left open for the games to say. Each
category is still rated from its own games alone.

On the games to 2026-12-22 (2,135 tables):

| | One pair each | Steps |
|---|---|---|
| Typical margin of a Firaxis level | ±371 | ±223 |
| of a CIVVIS strategy | ±377 | ±266 |
| of a mod at a level | ±442 | ±315 |
| Tables held out ten ways, log loss (lower is better) | 750 | 711 |

A narrower margin is worth nothing if it is wrong, so it was tried where the
answer was known. With every game against one level of one category hidden, the
fit was asked how many of them the AI had won, for each of the twenty: 19 of
the 20 answers lay inside its 95% range (the miss is Lv 5 King with the
Diplomatic and Religious victories off, which won 1 of 10 where 2 to 9 were
foretold).

It leans on the levels climbing. On 60 made-up seasons each, with the same
tables played, its 95% margins held the truth this often:

| Where the truth | Levels | Strategies | Mods |
|---|---|---|---|
| climbs in steps like the ladder's | 98% | 97% | 98% |
| climbs in much less even steps | 92% | 93% | 90% |
| is the old figures, which in one category had King 102 below Prince | 51% | 68% | 74% |

So if the levels did not climb, these margins would be too narrow. The games say
they do: on the real ones the new fit foretells held-out tables 39 points
better than the old, where the first kind of season gives 29 to 47 and the last
never gave more than 23 in 40.

The settings (`KIN`) are wider than the likeliest on those games, so that the
margins err to the wide side; that costs 2 of the 41 points gained. They are
fixed, so that a figure moves because a game was played. Single-seat games
dealt a victory lane that is turned off in that category
(`elo_page.DISABLED_AGENTS`: Diplomatic with Diplo off, Diplomatic and
Religious with both off, and non-Domination lanes in 2P Domination duels) never
rate the disabled strategy there: games played before `release_disabled_target`
landed (`2026-12-12T08:37:13Z`, PR #7028) are excluded because the seat stayed
on a dead target, while games from that timestamp onward are attributed to
`JackOfAllTrades` (`jack`) because the planner switches those seats to the
adaptive agent before turn 1 (including 2P duels, which keep Score enabled).
Those switched seats still carried the dealt lane's deploy and lane-force-on
rules when launched, which is a minor residual difference from a natively dealt
`jack` seat. A person's rating has
no relations to lean on and is placed as before, and a category with few games
has wider margins than it had, for nothing now says its players are near 1000.

**A Fair RHAI starts from its RHAI.** RHAI v3.2.8 Fair and v5.222 Fair are those
two mods with only their AI players' bonuses taken out, so each is taken to stand
near its own mod, give or take 300 (`BONUS_FREE_OF`, `KIN["fair"]`; the bonuses
come to between half a level and one and a quarter, [the Scale of
Cheating](CHEAT_SCALE.md)). Until 2026-12-29 the fit took them for strangers. On
the games to that day, two or three a row:

| | Strangers | Near their own mod |
|---|---|---|
| RHAI v5.222 Fair, all victories | 904 ± 811 | 1033 ± 546 |
| Diplomatic off | 921 ± 835 | 1288 ± 496 |
| Diplomatic and Religious off | 1087 ± 426 | 1237 ± 385 |
| 2P Domination | 971 ± 927 | 1390 ± 544 |

No other row moves by more than 31. On ten made-up seasons with the same tables
played, the four categories each, 98% of the Fair rows' margins held the truth
with the bonuses worth what they are counted at, and all of them with bonuses
worth nothing; were they worth two or three levels, 78% would.

What is left is the distance to Prince that every figure shares, and only games
near Prince make that smaller: about 100 more in a six-player category, most of
them against Prince, would take its typical margin from about ±230 to ±160. How two
players stand to each other is known far better than either margin, and the
table and the graph say so where it matters (`lead`, `hardest`).

**One table on every page.** Home, Tournaments and ELO Rankings show the same
table, from one source (operator 2026-12-23: "we should use the format of the
elo table on home rather than the elo table under elo rankings. please replace
the later table and sync/link the 2 so there is no drift"). Its rules, markup
and script are the three files of `beta/scoreboard/`; each page names where
they go and carries none of them, and `elo_page.with_scoreboard` puts them in
when the site is built. A page that names only some of them is not published.
Until then ELO Rankings had a table of its own, seventeen columns with every
self-play setup among them, and Home and Tournaments a copy each of this one.
The self-play setups with no column here (one victory alone, 4P Pangaea, 2P
Pangaea with the Religious victory on) are still fitted and published in
`data/strategy_elo_<name>.json`.

Tournaments gives the table a narrower column than Home's page does (690px
on a 1280px laptop), so in a card narrower than the table's one line a
column's name takes more lines and the cells a little less padding: the four
kinds of game stand side by side with nothing to scroll in any card of 680px
or more, on every page. A narrower card, a phone's, puts each margin under
its figure and each player's stars after its note, and still shows all four.
Until 2026-12-22 a phone showed the names alone, and the ratings were
scrolled to. Under the table are the marks that are on it and what they say.

In the Elo table, a margin of error over 200 is white, as its figure is,
and one of 200 or under stays grey: the white ones mark the figures that are
still uncertain (operator 2026-12-10: "we should highlight elo margins of
error over 200 games in white too"). Until 2026-12-13 the rule was read the
other way round, white for a margin that rested on more than 200 games, which
marked the settled figures (operator: "right now we highlight the +- score
uncertainty when under the limit, we should highlight the over").

### The scoreboard: non-cheating first, cheating on a check

The Elo table is the scoreboard (operator 2026-12-08: "we should
have a noncheating elo section on home as teh default and user can check
cheating to include the cheating as well (they can uncheck noncheating if
they want).. lv 4 prince is 1000 for all elo scales. 4 cols: 6P continenst
(all (often diplo), no diplo (often religion), no diplo or religion (often
science or culture)), and 2P domination or score only"). It is one table,
`elo_page.scoreboard`: a row a player, a column each of the four categories of
the reading above, and three checks that say which rows are listed. A row's
place on the Scale of Cheating is the steps of the AI bonuses its player is
given: 0 for none, 1 at King's to 4 at Deity's. The page writes it in stars,
a star a step and none no star (operator 2026-12-10: "lets use stars to
denote cheat level"); a cell says its number to a reader who is read the page. A row at 0
says "(none)" there, a little faint (operator 2026-12-13: "add a somewhat
faint (none) to the scale of cheating col for strategies that don't cheat").
**Non-cheating**, checked when the page opens, lists the rows at 0;
**Cheating** lists the rows above it. Checking it opens a check for each
level, **Lv 4 (Prince)** to **Lv 8 (Deity)**, all checked (operator
2026-12-30: "we should also allow users to select the cheat levels they want
to include, when cheating filter is selected. they can include Lv4 (prince)
through lv 8 (deity). and check or uncheck any of them. these checking options
can just pop up if cheating is selected on civvis.ai"). An unchecked level
takes its players with bonuses off the table and leaves the Non-cheating ones.
Lv 4 lists the players that have bonuses at Prince: the RHAI versions, which
add their own. A level past Deity gets a check once a player there is rated.
A CIVVIS strategy with bonuses is listed only in the play that has rated it.
Both checked rank every player together; a column's name ranks by it, and
the page opens ranked by **6P Continents · No Diplo** (operator 2026-12-13:
"lets make 6p continents no diplo the default col to sort the elo table by"),
or by the first column with a figure where that one has none. The
third, **Include centaur games**, off when the page opens, lists the centaurs
(below). The Scale of Cheating is a column of its own before the four,
always (operator 2026-12-10: "add scale of cheating to the tpo elo chart
too. col before the maps"). Each column's head says its game in full,
**6P Continents**, **6P Continents · No Diplo**, **6P Continents · No Diplo
or Religion** and **2P Pangaea Duel** (2026-12-10: "should say 6P continents
... for middle 2 cols and 2P Pangaea Duel on the right col"). The heading
says who is listed (2026-12-10:
"change elo rankings to ELO Leaderboard: Civ 6 no-cheat AI (and swaps to
...Civ 6 AI)"): **ELO Leaderboard: Civ 6 no-cheat AI**, and **ELO
Leaderboard: Civ 6 AI** once Cheating is checked.

The table marks a rating from one official game with **≈** and shows the
player’s result below it. For example, both Fair versions of RHAI first
lost to MoonshotMaven on 6P Continents with Diplomatic victory off. Five
seats at one table count as one game. The two builds had identical evidence
and the same provisional estimate. The tooltip gives the matchup. Each build
keeps its own record, separate from the versions with bonuses. The scheduler
still sees the estimate, margin and direction of the result.

Equal Elo in the selected column shares a place before rounding for display.
If two players tie for second, the next player is fourth.

**Firaxis play or CIVVIS self-play.** A switch over the table says which
games rate it (operator 2026-12-10: "we should expand the first table with
an firaxis play or civvis self-play. defaults to firaxis but same table with
values for both that swap with the switch"). **Firaxis play**, pressed when
the page opens, is the reading above. **CIVVIS self-play** keeps the rows and
the columns and shows each row's `self` figures: in each column the
self-play fit it is read at (`elo_page.self_fit`: the setup's own published
fit, and for a kind of game no setup is fitted for, the nearest one played,
`CONTROL`'s, so the duel for Domination or Score reads 2P Pangaea with the
Religious victory off), the strategies' figures there, and a Firaxis level by
its simulator stand-in, our agent with that level's handicap, Prince's the
anchor at 1000. Mods, people and centaurs play no self-play and keep dashes
there.

The rows, each with a figure only where its games in a category lead to
Prince's, and a dash until then:

| Player | Cheat Lv | From |
| --- | --- | --- |
| Every CIVVIS AI strategy Civilization VI can test (`elo_page.TESTABLE`, above), played there yet or not | 0 | the benchmark's games (a lane's are its twin's) and T13's tables |
| A strategy given AI bonuses | 1-4 | under CIVVIS self-play, the bonus tables ([below](#the-strategies-with-an-ais-bonuses)); under Firaxis play, a hot seat table played with `--agent-cheat-level` (`docs/CIV6_HOTSEAT_HANDICAP.md`) |
| Firaxis AI, Lv 4 Prince to Lv 8 Deity | 0-4 | every game against it |
| An AI mod at each level (`elo_page.MODS`, named with the version played: Real Strategy v2.3.1, RHAI v3.2.8, RHAI v5.222 Beta, AI+ of 2019-03-15) | 0-6 | T12's games, T13's tables |
| Either RHAI version with its AI-only bonuses taken out (`elo_page.MODS_AT_PRINCE`: RHAI v3.2.8 Fair, RHAI v5.222 Fair), at Prince, and at any other level it is rated at | 0-4 | the same |
| Dev, and anyone else on the people's record | 0 | their games against the Firaxis AI, and the games they left unfinished by their standing |
| A centaur, `dev-48-jackofalltrades`: a person who began the game, the Online turn they handed it over at, the agent closing it out; listed under Include centaur games | 0 | the same record, `closer` and `taken_over` |

Only official games count (operator: "only can count official games played
against firaxis ai (single player or hotseat setups)"): games in Civilization
VI with its own AI at the table, stock or on a mod, at one of the four
tables. No simulator figure is read, and a person's duel against our agents
alone (no Firaxis AI seat) is not in this reading; it still rates them in the
one table's self-play columns. The mods rated are T13's AI mods (Real Strategy
v2.3.1, RHAI v3.2.8, RHAI v5.222 Beta and AI+ of 2019-03-15). Mods without
AI-only cheats (Real Strategy v2.3.1 and AI+) sit on the scale by their
Civilization VI difficulty level (0–4); RHAI v3.2.8 and RHAI v5.222 Beta (+1
mod step each: 1–5 stars) carry their audited AI-only
bonuses in `elo_page.MOD_CHEAT_LEVELS` (`docs/CHEAT_SCALE.md`), so every level
of both RHAI versions stands under **Cheating** rather than **Non-cheating**.
Their rows under **Non-cheating** are our two builds without those bonuses
(`docs/CHEAT_SCALE.md`, "RHAI with no bonuses").
Hovering over the Scale of Cheating cell on any ELO table explains the audited
rules changes for every rated mod (`elo_page.MOD_CHEAT_NOTES`). The difficulty
mods and other bonus-only AI mods remain in no reading.

**One fit for all of them.** `elo_page.fit_tables` is the model
`strategy_elo` fits, for any table: a player wins with probability its seats
times `10^(elo/400)` over the table's sum. Our one seat against five AIs is
the benchmark's own formula; T13's two agents and four AIs, and a hot seat
table of a person, agents and Firaxis AI seats, are read the same way, the
winner being whichever of them won. Who sat in our seat is a player of its
own: an agent with no bonus, the same agent with two steps of them, Dev, and
Dev handing the game to LeapOfFaith on turn 54 (`dev-54-leapoffaith`) are four
rows.

**People are placed, not fitted with the rest.** The verification games
alone rate the strategies, the levels and the mods (operator 2026-12-07:
"based only on the verification games played against firaxis"); the
people's games then place each person and each centaur on that scale, the
other players at their tables held at their figures (`fit_tables` `held`),
and move nobody else. A player at a person's table with no figure of its
own in that category is left out of it, which under the table model is the
ranking of the rest; a table such a player won says nothing of them. So
Dev's hot seat games, four to six players on Pangaea with agents that have
no figure there, add the Dev and centaur rows and change no other figure,
which is why the centaurs can be listed or not on a check: either way every
other figure is the same.
A person's margin is their own, the held figures taken as exact. A person's
figure is a bound ("at least", "at most") when they won, or lost, every
table they were placed by, a standing's later choices included. When a person
has official games in the window in other setups but none yet in a column's
setup, those games still place them onto that column's Prince-anchored scale
against the rivals rated there (`cross: true`), moving nobody else and adding
nothing to that column's game count; native games in that setup take
precedence once played.

**Where the games come from.** `elo_page.record` adds four readers to the
benchmark's: `mod_games` (the conductor's T12 series, read by its tags since
no tournament the site lists holds them; a game's mod is its run summary's
`rival_mods`), `table_games` (a tournament whose definition counts wins
`by_player`, from each run's `by_player`), `hotseat_games` (unattended
free-for-alls) and `official_games` (the people's record).

**Hot Seat results.** A game from `hotseat_testing.jsonl` counts once when
it has a winner, every seat played independently and the rival mods requested,
reported by the game and found in the saves agree. CIVVIS plays at Prince
unless the record also maps per-seat bonuses (`agent_cheat_levels`, recorded
by `tools/hotseat_testing_ledger.py` alongside `seat_cheat_levels`), in which
case each strategy is rated on its actual Scale of Cheating tier. The rivals
play at `rival_difficulty` when recorded (or at each seat's level in
`firaxis_levels`, including Lv 9 `Deity+1` and Lv 10 `Deity+2`), otherwise at
the shared difficulty. Older rows with unmapped slot-keyed bonus overrides stay
out so no bonus is ever misfiled as no-cheat. A tournament result takes
precedence over a second filing of the same game.

Six-player Continents includes Online and Quick games with the column's
victories enabled. A duel still requires Online speed and the duel settings.
Verified Hot Seat free-for-alls played on other setups (such as 10-player Large
Pangaea games) stay out of the four column fits so they never mislabel a
column, and are summarized separately inside **Hot Seat results** under
**Other setups**. Open **Hot Seat results** to see wins by rival, difficulty,
speed and seat count within the same 30-day window. If three CIVVIS strategies
face three copies of a mod, each strategy competes for itself. Only the winning
strategy gets a win. The mod has three chances to win that game. **Compare
ratings** shows the players with and without bonuses together, ranked by the
full column, including single-player games. A link can open that comparison
directly with the column key, as in
[All victories](https://civvis.ai/charts/elo-rankings/?compare=continents6#elo-leaderboard).

A person's game gets onto the people's record five ways
(`tools/people_elo.py`): a hot seat table with Firaxis AI seats records
itself; `record <run_dir> --name dev` records a single player run CIVVIS
closed out for them (a centaur game, with `--handover-turn`), the run's lane
being the closer; `add --name dev
--difficulty deity --kind no-diplo --won` records a game they played alone;
`record <run_dir> --name dev --standing` records a game they left
unfinished; and `record <run_dir> --name dev` on an unattended table resumed
from their game records the agent that took their seat over closing it out.

**Centaur games.** A game a person began and an agent finished is a centaur game, and
the player of it a centaur, named for the person, the turn of the handover and
the agent, lower case: `dev-54-leapoffaith` (`elo_page.centaur_name`). The turn
is the line's `taken_over` `turn`, the game's own, counted at Online speed by
Civilization VI's cost ratio (`elo_page.online_turn`, the engine's
`GameSpeed::cost_percent`): Standard's turn 108 is Online's 54. A hot seat
takeover takes it from the person's run (the turn it ended at); a single
player run CIVVIS closed out, and a game entered by hand, say it with
`--handover-turn`, and `people_elo.py` refuses a centaur game without one.
The same person handing the same agent the game at another turn is another
centaur, another row. The people's record uses Online games in all four
categories, so today every centaur's turn is as played.

**Dev, from the games Dev left unfinished.** Operator 2026-12-08: "dev elo
should be based on the partial games we have that are fully commanded by the
human dev. dev+civvis is that total game effort of the dev starting out and
having an ai play out the rest of the game for me". Nobody won a game the
person stopped playing, so it is read by its standing: the players in order
of their score at the last turn the CIVVIS seats saw before the person
stopped (the seats' `state` events, over the run and every run it resumed).
The order is read as it happened in the model: the leader won among all the
players, the second among the rest, and so on down to the person's place,
each choice a table of its own (`official_games`, `standing_tables`). The
first is the game, counted in the person's games and wins; the later ones
place them too and count in no tally. Civilization VI's score is an early
reading of a game: Dev stopped between turns 25 and 50, where LeapOfFaith,
playing for a Religious victory, scores low.

A Firaxis AI above Prince is left out of a standing, ahead of the person or
behind (`head_start`; operator 2026-12-08: "dev is much better still than all
civvis strategies. evening much above deity (cheating)"). It begins with extra
Settlers, Builders and Warriors and plays on larger yields
([the handicap table](CIV6_HOTSEAT_HANDICAP.md): Deity's two extra Settlers
are two extra cities), so its score fifty turns in is mostly that head start,
not a lead in play. In the one game of Dev's played to its end, the Deity AI
led Dev 260 to 186 on turn 48 and lost: the empire Dev had built, played on
by JackOfAllTrades, won a Science victory on turn 211. So Dev second to a
Deity AI, ahead of LeapOfFaith and a Prince AI, is a table won over LeapOfFaith
and the Prince AI, and the Deity AI is placed by the finished games alone.
A player no seat had met is left out of the order, and a standing in which
no Firaxis AI is placed is no official game. A standing gives way to the
game's ending, or to a later standing, on the record.

The game the person began and an agent finished is the centaur's whole game
(`dev-48-jackofalltrades`): one table, every player at it, won by the centaur
when the game was won from the person's seat. It is a line beside the person's
standing for the part they played, so one game rates both rows.

A person's table of three or more players is read in the six-player category
of its victories, whatever the map and however many sat at it (operator: "we
should have elo ratings for everything"): every official game Dev has played
was a hot seat table of four to six on Pangaea, a table no category's own
games are. A table with Firaxis AI at two levels (a Deity and a Prince seat)
seats each at its own (`firaxis_levels`), and the line names which level's
seat won (`winner_difficulty`).

What it cannot say yet: a row is a dash until some official game leads from
it to Prince, so a new mod level or a strategy the benchmark never deals
waits for its first games. The host's conductor deals the missing cells (the
mods below Deity, and Prince in every category) beside the benchmark.

The first reading (2026-12-07, every benchmark game since 2026-11-19):

| Player | 6P Diplo off | 6P Diplo on | 2P duel |
|---|---:|---:|---:|
| Lv 8 Deity | 1722 ±174 | 1470 ±166 | 1781 ±207 |
| LeapOfFaith | 1714 ±175 | 1572 ±169 | – |
| MoonshotMaven | 1543 ±154 | 1591 ±162 | – |
| Lv 7 Immortal | 1550 ±196 | 1405 ±201 | 1541 ±241 |
| Lv 6 Emperor | 1334 ±179 | 1060 ±208 | 1413 ±220 |
| SiegeTheDay | – | – | 1288 ±175 |
| Lv 5 King | 1156 ±194 | 1052 ±215 | 989 ±244 |
| Lv 4 Prince | 1000 | 1000 | 1000 |

The levels come out in Civilization VI's order without being made to (King
and Prince in the duel are within each other's margin), and the 6P
Continents Deity reads about 250 points weaker with the Diplomatic victory
on, where our seat wins a quarter of its Deity games, than off.

Dev's first reading (2026-12-08, 6P all victories, the column every game of
theirs is in; the strategies and levels as published that day, Deity 1476,
LeapOfFaith 1578, MoonshotMaven 1604):

| Player | Games | Elo | From |
|---|---:|---:|---|
| Dev | 3 | at least 1709 ±411 | four games left unfinished at turns 25-50, ahead of every agent and Prince AI at the table in all four: LeapOfFaith in three (and a Prince AI in one of them), JackOfAllTrades, CultureShock and SiegeTheDay. Only LeapOfFaith and the Prince AI have a figure in this column, so the game with SiegeTheDay alone says nothing yet. The Deity AI led on score in all four: its head start, left out |
| dev-48-jackofalltrades (then Dev+JackOfAllTrades) | 1 | at least 1399 ±606 | Dev's game to turn 48, JackOfAllTrades to a Science victory on turn 211 against a Deity and a Prince AI |

## What the Civilization VI mapping does and does not prove

It measures, in our engine, what each rung's *handicap* is worth: the yield
percentages, Combat Strength, free units and starting buildings the
real game gives its AI above Prince, and the Combat Strength and experience it
gives a person below it. Those tables are Firaxis's own rows.

It does not measure Firaxis's AI. The rival at every rung is our reference
agent, and the claim "Prince is 1000" is the assumption that the reference
agent, unassisted, plays about as well as theirs. The spacing between rungs is
a measurement; where the whole ladder sits against our agents is that one
assumption.

The reference is `stock` (`ByTheBook`), the planner with no promoted extras,
chosen by what it predicts at the top of the ladder. Calibration record,
2026-11-11:

- With the scripted baseline (`wheels`) as the rivals, challengers won 12 of
  the first 14 rung tables, including 2 of 4 at Immortal and Deity. Our real
  seat has won a handful of several hundred games at Deity
  (`docs/CIV6_LADDER.md`), so that reference is far too weak. Those 14 tables
  are still in the log, marked `"reference": "wheels"`, and are not fitted.
- With `stock`, challengers won 0 of 120 tables at Immortal and Deity, 2 of 60
  at Emperor and 15 of 60 at King. That is the shape of the real record.
  (These were tables of the shape used until 2026-11-22: one challenger
  against the rung in every other seat.)

Pass `--reference <id>` with its own `--out` to try another.

The live ladder is the check on it. `docs/CIV6_LADDER.md` records our seat's
real games against the real AI at each level, and a clean win rate there gives
that level's Elo directly: with `p` the win rate at a table of `n`,
`rung − agent = 400·log10((1 − p) / (p·(n − 1)))`. That is the fit's reading
of a table of `n − 1` equal rivals, the shape
[that read our own rungs low](#why-a-rung-sits-alone), so expect it to
understate the rung. Since 2026-11-24 the benchmark's games are that check,
fitted level by level on every build of the site
([Fresh ratings](#fresh-ratings)), and they put every level from Prince to
Deity far under the stand-in's rung. Moving `CIV6_REFERENCE` to the roster
agent that agrees with them is still open.

**A candidate that agrees (2026-11-27): `oldguard`.** By then our live seat
won 19% of its Deity games, not "a handful". A calibration run seated
`oldguard` (`AdvancedAi::legacy()`) as each rung's rival:
`strategy_elo --reference oldguard --rungs king,emperor,immortal,deity
--rung-games 40`, with its own `--log` (a copy of the published one) and
`--out`. `tools/sim_live_calibration.py --elo <that file>` then priced the
live benchmark against each stand-in on the fit's own model:

| Level | Live record | `stock` stand-in predicts | `oldguard` stand-in predicts |
|---|---|---:|---:|
| Lv 4 Prince | 39/39 | 44.7% | 89.2% |
| Lv 5 King | 30/40 (75%) | 17.1% | 44.9% |
| Lv 6 Emperor | 32/56 (57%) | 4.0% | 38.7% |
| Lv 7 Immortal | 16/53 (30%) | 2.2% | 19.9% |
| Lv 8 Deity | 46/245 (19%) | 0.5% | 16.6% |

The `stock` stand-in misses by 500 to 700 points at every level. Each
`oldguard` rung sits 30 to 230 points above the level the live games imply.
That is inside the two readings' margins combined (±140 to ±200 on 40 tables,
±105 to ±152 live). It is also about the 100 to 180 points the
one-against-five reading understates a rung by
([Why a rung sits alone](#why-a-rung-sits-alone)). The move is still the
operator's to make. It changes the Difficulty dial the game offers, every
agent's `civ6_level` and the ELO page's ladder. It also needs every rung
re-played under the new reference by the host's rating run. The 40-table run
was not published.

`src/odds.rs` carries hand-set handicap constants (`HANDICAP_YIELD_ELO` and its
neighbours) for the win-odds annotation. The rung ratings here are the
measurement those constants were waiting for; reconciling them is open.

## People on the scale

Operator 2026-11-27: "Set me up in a 1v1 duel with the strongest civvis AI ...
also start posting elo on the website. use the name dev for me".

A person who plays the agents in Civilization VI itself is rated on the
agents' scale and listed among them on ELO Rankings, under their own name.

- **The game.** `tools/civ6_hotseat.py --duel --name dev --leader
  LEADER_GILGAMESH` starts a hot seat game on this Mac: the person in seat 0
  under their name, one agent in the other seat, a Duel map. The agent is the
  roster agent the published fit rates highest (`--agents strongest`, read
  from `data/strategy_elo.json`), or the one `--agents` names; it plays the
  live decider in that agent's victory lane, as the benchmark seat does.
  `--players 4 --agents holy,tourist,jack` is a table of four the same way.
- **The record.** When a game under a name ends with a victory or an
  elimination, the harness puts one line on the ledger branch
  (`people.jsonl`, `tools/people_elo.py record`): who played, which agents,
  who won and how, when it began. It does so the moment the game is decided,
  not when Civ VI is closed. A game the person gives up is CIVVIS's:
  `civ6_hotseat.py --stop --resign` records it as a resignation. A game that
  was simply left is recorded only when someone says who won
  (`people_elo.py record <run> --winner person` or `--winner civvis`), as a
  concession. A table nobody was at (`--self-play`) is never recorded.
- **The rating.** `beta/elo_page.py` fits it whenever the site is built. Each
  game is a table of the person and the agents they met, each agent at its
  rating in the fit in force when the game began; the person wins with
  probability `s / (s + the agents' strengths)`, the model every rating here
  is fitted on, with the same imaginary pair of games (one won, one lost,
  against the average agent they met). One game won against an agent rated
  `r` is therefore `r + 400 log10(2)`, about 120 above it, shown as "at
  least"; one lost is as far below, "at most". A game stands in the reading
  (Diplomatic victory on or off) its own switch puts it in.
  `tools/people_elo.py ratings` prints the same fit from a checkout.

What it assumes: an agent plays in Civilization VI as it does in the
simulator, where it was rated at tables of four over 250 turns. That is the
assumption the Firaxis levels' figures rest on, turned round, and a duel is a
further step from those tables. The margin beside a person's rating is the
honest part: after one game it is wider than the gap between any two agents.

## The watched table

A world nobody is playing, which is what civvis.ai opens on, is a contest
between the agents. `Session::deal_watched_table` seats the top of the published
ranking first. At two to four seats the world seed draws one opponent from the
remaining strategies. At five to nine seats it draws two without replacement.
The same seed shuffles seats, so the leader does not always move first.
Each of the nine deployment names gets a turn, including JackOfAllTrades and
ForwardSettle, which share a planner but have separate game records.
Larger tables seat comparison players after all nine. A battlefield keeps the
house fleet because the ratings were measured on whole games.

Each agent plays exactly as its roster row is written, because that is what its
rating describes. The site's experiment list (`SITE_EXPERIMENT_GENES`) therefore
reaches a watched table only through a row that names the gene.

What the page shows of it:

- The standings carry **LEVEL-PLAYER-VERSION** (the player's whole name, below) and **ELO** (the published
  rating) after Watch as and before the start odds. ELO exists only at a table
  with a rated seat.
- At a table whose every major is rated the **START** odds differ by seat. They go by
  how each agent plays now ("How the agents play now", below), so they need not follow
  the **ELO** beside them, and the column's help says so. A table with
  one unrated seat (a person, the house fleet) keeps the flat prior for
  everybody: the published ratings share one scale and nothing else is on it.
- **CIVVIS Arena Stats → Strategies** keeps a win–loss record per handle in
  the viewer's own browser. It is a tally of the games that browser watched, not a
  rating: it moves no number in `data/strategy_elo.json`.

With **CIVVIS default** selected, your rivals use the site's adaptive AI.
Player stats shows that label for each rival you meet. Hover over the
name for the seat's individual nickname. If you use **Watch as**
after auto-play, the agent you chose keeps your seat and its name appears
there. A star marks a customized strategy. Hover for the full settings.
Neither the default nor a takeover receives a rating or an Arena record.
Hiding Level-Player-Version in Display Settings hides the labels too.

A mirrored game of Civilization VI (`civvis play --mirror`, the page beside a
validation game) shows the players the host reports. LEVEL-PLAYER-VERSION
names Firaxis or the installed AI mod at the game's difficulty. When CIVVIS
AI fix plays a rival, the observer reads that seat's saved assignment. For
example, **Lv 8 (Deity) CIVVIS LeapOfFaith** keeps its name even if it
changes goals. Older recordings without assignments keep the mod label.
The Dev Playtesting mirror uses the victory lane configured for each
CIVVIS Hot Seat worker. These names travel with the observer's standings
and stay out of the decision snapshot. On narrow screens the strategy
appears under the civilization when LEVEL-PLAYER-VERSION runs out of room.

Our own seat reads **Lv 4 (Prince) CIVVIS SwingVote** for
`--victory diplomatic` (`strategies::live_seat_json`). The names go with the
victory as they do in Hot Seat and on the ELO tables: MoonshotFactory for
Science, CultureShock for Culture, LeapOfFaith for Religion, SwingVote for
Diplomacy, SiegeTheDay for Domination, JackOfAllTrades for whichever is open.
`tools/follow.py` reads
the lane from the decider's own first record in `why.log` and sends it with
each frame as `mirror_strategy`. Our seat plays its agent with the live game's
extra rules on, and the rung ratings above were measured on our stand-in for
Civilization VI's AI, not on that AI, so neither carries a rating and the table
has no ELO column.
- The result card names the agent that won, and its final standings list
  every seat's player and the rating it sat down with. A game watched there
  changes no rating: ratings are measured over pool tables and published in
  `data/strategy_elo.json`.

## Game Elo

**Game ELO est** in Player stats estimates how strongly each player is playing
this game. Prince is 1000. For a rated player the default forecast starts
at their own rating. Winners finish above that rating and everyone else
finishes at or below it. For a person without a rating the forecast infers
one from play. Neither display changes any rating.

### Choosing a reading in Player stats

In **Display Settings → Map overlays → Player standings**, set **Game ELO est**
to **Performance only** to compare every seat using just this game's play.
Switching changes only this column and how it sorts. The browser
remembers the choice. Win odds, dossiers, results and ratings stay the
same.

Performance only measures the pace of development. A player can be close to
winning with a small empire and still have a low reading. The first reading
comes on turn 10 at Online speed or its equivalent at other speeds.
A dash means it is too early, the player is out, the view lacks the figures
or the game did not start in the Ancient Era. A new view through a different
player's fog starts fresh. Watching the same seat or the whole board keeps
the readings already visible. Selecting the option for the first time
midgame starts from the current position. You can switch back and forth
without losing that game's averages.

The [standings code](../web/assets/app_standings.js) compares score (80%),
production (10%), military and faith (3% each), science and culture (2%
each) with benchmarks for the same turn and seat handicap. It uses the
weighted mean of the logs, adding 20, 15, 80, 6, 4 and 4 respectively
before taking logs. The five benchmark curves use the median output of
Firaxis opponents in 228 six-player Online Continents games on Prince
through Deity from ledger `2204c6eb6013987b46f81110217e31954ec43ec3`.
The model interpolates between the bonus packages and extends the last
30 turns' trend beyond turn 180. Other speeds, maps, scoring rules and
human play are less certain.

Matching the reference pace after handicap adjustment gives 1000. The
Prince to Deity gap sets the scale of 944 points. Departures from 1000
get half weight on Online turn 25. A short moving average pulling ahead
of a longer one rewards sustained gains. The limit on each turn's change
shrinks with age. The displayed estimate rounds to tens. Neither ratings
nor win probabilities enter the calculation.

### How far one game moves it

    Game Elo = own rating + 220 x (chance of winning now - chance at the start)
                          + 160 x (share of rivals finished ahead of now - at the start)

This is the update a rating gets for one game, with a large step, applied to
the forecast in place of the result. Both terms count what was expected, so an
upset moves a player further than a favourite's win. When the game ends the
forecast is the result: the winner has beaten everybody, and the others stand
in the order of how close to winning each of them was. The rule is the same for
all of them, with one exception that keeps the promise above: a loser is never
credited for having expected little.

No game moves anybody more than 380 points, and most move them far less. 220
and 160 were chosen, not fitted: they put a 1500 player who wins one of these
six-player games near 1700, and spread the other five over the 160 below
their own ratings.

### The forecast

[`src/game_elo.rs`](../src/game_elo.rs) reads the numbers in
[`data/game_elo.json`](../data/game_elo.json), which
[`tools/game_elo/fit.py`](../tools/game_elo/fit.py) fits to finished self-play
games. Of each player it takes the Score, military strength, cities, techs,
civics, the yields, Diplomatic Victory points, how soon it can win by its
nearest victory, its rating, and the bonuses of its difficulty. All are read
against the players still in the game. How much each counts goes from an
opening's value to an ending's as the nearest victory comes closer. No weight
is negative, so having more of something never lowers a reading.

The numbers are fitted for each kind of table, because a rating is not worth
the same at all of them:

| Table | What a point of rating is worth |
| --- | --- |
| Two players | 0.9 |
| Four players | 1.0 |
| Six players | 1.1 |
| Eight players | 0.9 |
| Two players, the other the site's own rival | 1.0 |
| Four players, the others the site's own rivals | 2.4 |
| Six players, the others the site's own rivals | 3.3 |
| Six players, a difficulty's bonuses in play | 2.4 |
| Six players, no Religious victory | 0.9 |

(1 is the textbook Elo curve.) In the first four rows and the last a point is one of
how the agents play now, below. In the others it is one of the published rating. A
table where one player sits down with the site's own rivals, as a person does unless
they choose others, is a kind of its own, with bonuses or without: read with the other
tables where somebody has a bonus, the forecast there was a tenth worse. A kind of
table starts from what all the games say and moves as far as its own games
push it. Where the turn limit is close and nobody will win before it, the
Score counts for more and more.

The published clocks are not all as good as each other. Before turn 125 three
in five religious wins said to be 10 to 20 turns off come about then, and
after turn 150 one in nine. So a religious win is read as a fifth nearer than
its clock says, and after turn 75 as a quarter of a turn further off for each
turn that passes, by at most as many turns as the clock names. A Domination
win is read as 1.6 times as far off.

The same forecast is the **NOW** column and the odds in a civilization's
dossier. The Mercy Rule keeps the odds it was measured with
(`src/odds.rs`).

### How the agents play now

The agents change every day, and a published rating is the mean of the last four
daily runs, so it follows them days late. With six players at Prince and every
victory on, LeapOfFaith won 19%, 36%, 58% and 78% of its tables in the runs of
2026-12-25 to 28, and SwingVote 45%, 41%, 20% and 8%. Their ratings were 1585 and
1564. Nor does one number say how an agent does with two players and with six, or
with a victory turned off.

So between agents, where nobody has a bonus, the chances go by
[`data/strategy_elo_form.json`](../data/strategy_elo_form.json). It has each agent's
strength at each of the 13 measured kinds of table after the newest run.
[`tools/game_elo/form.py`](../tools/game_elo/form.py) reads it off the published game
logs, a day at a time, and `tools/elo_run.py publish` runs that after every refresh. A
table is read as the kind nearest to it, by its players and then by its victories. No
page shows these numbers. The **ELO** column is still the published rating, and Game
Elo still starts from it.

Log loss on tables between agents, by the published rating and by this:

| Online turns | Six players, every victory | | Two players | | Four players | |
| --- | --- | --- | --- | --- | --- | --- |
| | rating | now | rating | now | rating | now |
| 5 to 25 | 1.16 | 1.00 | 0.48 | 0.45 | 0.96 | 0.91 |
| 25 to 50 | 1.01 | 0.90 | 0.49 | 0.46 | 0.94 | 0.90 |
| 50 to 75 | 0.84 | 0.80 | 0.45 | 0.45 | 0.88 | 0.86 |
| 75 to 100 | 0.73 | 0.72 | 0.45 | 0.45 | 0.83 | 0.83 |
| 100 to 125 | 0.66 | 0.66 | 0.41 | 0.41 | 0.88 | 0.88 |
| 125 to 150 | 0.73 | 0.73 | 0.32 | 0.33 | 0.81 | 0.81 |
| 150 and later | 0.74 | 0.73 | 0.25 | 0.26 | 0.68 | 0.68 |

The next rating run (2026-12-29) was played after all of that was fitted. Log loss of
**START** on its tables, by the ratings and by the strengths of the day before:

| Table | Tables | An even chance | By rating | By this | Change |
| --- | --- | --- | --- | --- | --- |
| Four players, every victory | 480 | 1.386 | 1.004 | 0.931 | −0.073 ± 0.016 |
| Four players, no Diplomatic | 480 | 1.386 | 1.023 | 0.972 | −0.051 ± 0.011 |
| Six players, every victory | 180 | 1.792 | 1.195 | 0.950 | −0.244 ± 0.044 |
| Six players, no Diplomatic | 180 | 1.792 | 1.414 | 1.219 | −0.195 ± 0.040 |
| Six players, no Diplomatic or Religious | 180 | 1.792 | 1.518 | 1.472 | −0.046 ± 0.019 |
| Six players, Science alone | 180 | 1.792 | 1.522 | 1.435 | −0.087 ± 0.025 |
| Six players, Culture alone | 180 | 1.792 | 1.523 | 1.433 | −0.090 ± 0.025 |
| Six players, Religious alone | 180 | 1.792 | 1.636 | 1.454 | −0.182 ± 0.054 |
| Six players, Diplomatic alone | 180 | 1.792 | 1.484 | 1.418 | −0.066 ± 0.028 |
| Six players, Domination alone | 180 | 1.792 | 1.518 | 1.499 | −0.018 ± 0.019 |
| Six players, Score alone | 180 | 1.792 | 1.546 | 1.474 | −0.072 ± 0.016 |
| Two players, every victory | 540 | 0.693 | 0.474 | 0.434 | −0.040 ± 0.010 |
| Two players, no Religious | 540 | 0.693 | 0.508 | 0.377 | −0.131 ± 0.008 |

Over all 3,660 tables the change is −0.091 ± 0.006. For Domination alone it could be chance.

The strengths are told from the middle agent, at 1500. The site's own rival plays in no
rating run and keeps the number the fit gave it on this scale, so it is taken to keep pace
with the middle agent. Told from `stock`, as they first were, the others rose by 100 to 165
points at that run and the site's own rival was said to win 21% of the four-player tables
where it had won 36%. Now it is said to win 37%.

A table has one winner, and one daily run is only some 180 six-player tables of a kind.
So a rating run also writes down each seat's `finish` ("In self-play", below), and who
finished ahead of whom behind the winner counts for a quarter of a win, with 0.4 of a
strength taken to show in it. Runs before 2026-12-29's have no `finish` and count by
their winners alone. Log loss on who wins other tables, by strengths learned from so many:

| Tables | Six players: wins | and placings | Four players: wins | and placings |
| --- | --- | --- | --- | --- |
| 90 | 1.081 | 1.052 | 0.964 | 0.950 |
| 180 | 1.050 | 1.036 | 0.940 | 0.934 |
| 360 | 1.033 | 1.026 | 0.926 | 0.926 |

That is the mean of 60 draws from 2,666 and 1,650 tables played at one version, whose
last boards were read by the model fitted to them among others. Counted as much as a win,
with a strength showing whole, the placings did worse than the wins alone in every row.
The published ratings go by wins only.

A table where somebody has a bonus goes by the published rating. These strengths would
mislead there: with six players, and one rival holding the bonuses of Emperor to Deity,
SwingVote won 36% of its tables in those four runs and LeapOfFaith 16%.

### A player nobody has rated

A person has no rating. The reading takes them at first to be as strong as
their rivals, without the rivals' bonuses, and then more and more for the
agents who hold such an empire against such rivals by that turn (`play` in the
file), as games with one rated agent among the site's own rivals show it. The
dossier says which rating that is. Because it is rough, the chances
are averaged over the ratings it could as well be. The first reading comes on
turn 10 at Online speed, 14 on Quick, 20 on Standard, 30 on Epic, 60 on
Marathon, and 250 and 500 at the two speeds above it.

How far a person may be from their rivals before any turn is played is not
something recorded games can say. It is set to 350 points either way.

"CIVVIS default", the agent in every rival seat unless another is chosen, has
no published rating. The fit gives it one from the tables it sat at, and a strength
among agents at four players and at six.

### How it was checked

Every figure here is for games the fit was not shown: a fifth of the games is
held out at a time. There are 15,255 of them, at two to eight players, with
and without a difficulty's bonuses, and with every victory but Score turned off
in some. Only the four numbers for the clocks were chosen on all of them.
2,499 are tables like a person's: one rated agent among the site's own
rivals, at every difficulty from Warlord to Deity.

How well the chances foretell the winner, as log loss (lower is better, and 0
is certainty about the right one). "Before" is the forecast the **NOW** column
used until 2026-12-29. With the site's own rivals at the table that one took everybody
for equals:

| Online turns | All, before | All, now | Six players like a person's, before | now |
| --- | --- | --- | --- | --- |
| 5 to 25 | 1.27 | 1.07 | 1.73 | 1.35 |
| 25 to 50 | 1.24 | 0.96 | 1.67 | 0.76 |
| 50 to 75 | 1.21 | 0.88 | 1.49 | 0.68 |
| 75 to 100 | 1.14 | 0.83 | 1.28 | 0.68 |
| 100 to 125 | 1.09 | 0.81 | 1.18 | 0.85 |
| 125 to 150 | 1.06 | 0.79 | 1.17 | 1.03 |
| 150 and later | 0.89 | 0.60 | 1.31 | 0.96 |

What the reading says when a game ends, against the formula it replaced (that
one on 481 of the six-player games):

| At the end of the game | Before | Now |
| --- | --- | --- |
| Losers who finish above their own rating | 62% | none |
| Players rated 1400 to 1600 who finish above 2000 | 16% | none |
| Winners who finish above their own rating | not measured | all |
| A winner's average gain | not measured | 178 |
| A loser's average change | not measured | -47 |

A reading during the game is a fair guess at the final one: for each point it
stands away from the player's rating, the final one stands 0.86 to 1.07 points
away on average.

A person's rating is a rougher guess. Agents who sat in a person's place with
their ratings hidden were placed within 286 points at turns 5 to 25,
217 at turns 75 to 100 and 189 from turn 150 on (root mean square, six
players).

With that agent's rating hidden the page still has to say who will win. The log
loss over all six players was then 1.39 at turns 5 to 25, 0.74 at turns 25 to 50 and
0.66 at turns 75 to 100. The hidden player's own chance reads high early on: 9% on
average at turns 5 to 25, where 2% of them won. That is the 350 points either way at
work. A person may be stronger than any agent that sat there, and these games
cannot say how many are.

The weakest spots are duels before turn 75, where the board says little more
than the ratings do, tables of four with the site's own rivals between turns
75 and 125, and tables without a Diplomatic victory.

### In self-play

Every row of a strategy test (`gene_screen`) carries `finish`: the share of the other
majors the seat finished ahead of. It is 1 for a win, and otherwise goes by how close
the last board had each player to winning, which is the place Game Elo counts.
`tools/deity_gene_screen.py` shows its difference beside the win's, and the Game Elo
the two add up to (220 for the win, 160 for the finish). A rating run (`strategy_elo`)
writes the same share for each seat of its tables.

A win says little about five of the six players at a table. How much more the finish
says, as the number of games it saves: over 5,806 six-player games between agents,
counting those rated 1400 to 1600, one game told their ratings apart as well by its
finish as 2.0 games did by who won (95% interval 1.9 to 2.2). Game Elo came to 1.5
and the place by final Score to 0.4. The finish was read by a model fitted to other games.

This was not shown for a seat that rarely wins. In 1,900 games of one agent among
stronger house rivals nearly all the wins were one agent's, SwingVote's, and among
the agents rated above 1300 the finish followed the rating only weakly (correlation
0.06, against 0.20 for the win). So it counts toward no verdict of the tool.

### Where it does not apply

A later start than the Ancient era, a Tactics arena and a board seen only in
part get no reading.

### A live game of Civilization VI

The live standings ([`civ6.rs`](../src/game_elo/civ6.rs)) and **Your Elo** in the
mod share a board forecast fitted on 1,512 games and a player calibration based on
860 starts against the game's own AI. [Player Elo](PLAYER_ELO.md) covers the
calculation, accuracy checks and limits.

- The game's own AI rates 1000 at Prince, 1386 at King, 1662 at Emperor,
  1866 at Immortal and 1944 at Deity. Lower levels use Prince.
- A CIVVIS rival gets credit for its results at the table size and victory
  settings in play. Its bonus level counts separately.
- The player's estimate follows what that empire has achieved by this turn,
  the strength of the opposition and the visible board. A victory is worth
  at least the strongest rival beaten. The estimate applies to this game only.
- Readings on the page start at turn 10 at Online speed, in a solo game
  with an Ancient start. Only met rivals have visible readings.
- **START** still uses recorded wins at that level and table size. With six
  players that gave CIVVIS 92% at Prince, 58% at Emperor and 22% at Deity.
- **NOW** stays at **START** until the first rival is met and turn 10 has come.
  The forecast gives the visible board more weight as more rivals are met.

### Fitting it again

    python3 tools/game_elo/fit.py games.jsonl.gz ... --write
    python3 tools/game_elo/fit.py games.jsonl.gz ... --check

The second compares the engine's readings with the fit's own, seat by seat.
[VERSION_CONTROL.md](VERSION_CONTROL.md) says how to play the games on GitHub's
runners.

For Civilization VI, `tools/game_elo/civ6.py` fits the board forecast and
`tools/game_elo/player.py` [calibrates the player rating](PLAYER_ELO.md#reproducing-the-check).
Both read recorded games and start none.

## Where a person sees it

- The setup panel's **Rival Civ AI Agent** select, under Difficulty, seats every
  rival major with one agent. Each option reads Elo first, then the handle
  (`1291 - CultureShock`), then the nearest Civilization VI level and the
  tilt; the note under it is the whole ladder in Elo. `CIVVIS default` is the
  default fleet and changes nothing.
- The auto-play bar's **Civ AI** select hands your own seat to an agent. It
  lists the agents the same way, `<Elo> - <handle>`.
- Every list of agents is in Elo order, the highest first; an agent nothing
  has rated yet follows the rated ones under its handle alone.
- `/rules` publishes `strategies`, `civ6_ladder` and `rival_strategy`; `/new`
  accepts `rival_strategy` by id or handle and refuses a name nobody registered.
- **ELO Rankings** on the site (Charts/, `beta/elo.html`) shows the Elo table
  Home shows (above, "One table on every page") and under it the Elo over time
  of the agents Civilization VI can test and of Lv 4 to Lv 8, with the
  Diplomatic victory on and with it off. The agents and the levels have a
  scale each: a level is placed by its games at our agents' self-play ratings
  of the day, so a line of one over a line of the other is no lead.
  A person who has played the agents in Civilization VI stands in the same
  list under their name (`## People on the scale`).

Difficulty and rival are separate dials. Difficulty is what the rules hand the
rivals; the agent is how well they play. As measured on 2026-11-22 the
strongest unhandicapped agents rate between King and Emperor and none
reaches Emperor, so a harder game than that is a strong agent *and* a higher
Difficulty, and it will be harder than the rung's own number, which was
measured with the reference agent as the rival.
