# civvis.ai — the published build

CIVVIS runs as a desktop program: a Rust engine with a local HTTP server, and
`web/index.html` talking to it over `fetch`. This directory publishes that same
program to the web with **nothing running behind it** — the engine is compiled
to WebAssembly and the page answers its own requests.

That is what makes the hosting free and what makes it honest. There is no
server to pay for, no game state anywhere but the visitor's own tab, and the
viewer is not a reimplementation: it is `web/index.html`, copied byte for byte
apart from the asset paths a subdirectory forces.

```
civvis.ai                             the STABLE lane — the promoted build, moved by a person
civvis.ai/home                        its landing page
civvis.ai/charts/general              General, the first under Other (the site list's folder of charts, named Charts/ until 2026-12-25) and the page it opens: how many games are played, over time (CIVVIS self-play, Firaxis Single Player Benchmarking, Firaxis Hotseat Testing, Dev Playtesting)
civvis.ai/charts/elo-rankings         ELO Rankings: the agents and the Firaxis AI at Lv 4-8 on one Elo scale, now and over time
civvis.ai/charts/tournaments          Tournaments, a page of Charts/ since 2026-12-20 (`/tournaments` forwards here): series of verification games, running, scheduled and finished
civvis.ai/charts/win-analytics        Win Analytics: who wins, how and when
civvis.ai/charts/civ-analytics        Civ Analytics: a game's decisions in the order it asks them, each with CIVVIS's win rate by what it did: early build orders, 2nd and 3rd cities and cities at turn 50, religion, invasion, science at turn 100, victory aimed for; then the winningest civs
civvis.ai/charts/civ-ai-interpretability  Civ AI Interpretability, listed under Civ Analytics: one turn step by step, the plan through a game, every gene by what it is worth
civvis.ai/charts/civvis-performance   CIVVIS Performance: the fastest game on video and how long a self-play game takes
civvis.ai/charts/project-chronology           Project Chronology: the project's milestones along a timeline, by category
civvis.ai/charts/unreviewed-gen-ai-charts     Unreviewed Gen AI Charts: the charts an agent added to the other pages on its own, each under the page it came from
civvis.ai/steam-mod-civvis-ai-fix     Steam Mod: CIVVIS AI fix, Single Player setup and optional desktop app
civvis.ai/download                    its native-binaries page, from the latest GitHub release
civvis.ai/test                        the HEAD lane — latest main, republished automatically
civvis.ai/test/home                   head's landing page
civvis.ai/test/charts/...             head's pages of Charts/, by the same names
civvis.ai/test/download               head's binaries page
```

**An address follows the page's name in the site list** (operator 2026-11-23:
"clean up the URL please. standardized. please remove research from the
url"). It is the name as the list shows it, in lower case with a hyphen for
anything that is not a letter or a digit, and a page of charts sits in
`/charts/`: Win Analytics is `/charts/win-analytics/`, Tournaments is
`/charts/tournaments/`. `/charts/` itself has no page and opens General, the
first of them, as their folder in the list does. That folder was named Charts/
until 2026-12-25 and is Other since (operator: "lets change charts/ to Other
and lets move thought exercises to the bottom of other"); its pages are still
the charts and kept their addresses. Where this file says Charts/ of a day
before then, it is that folder. A page added to
the list takes its address by the same rule, and a page renamed in the list
moves with its name; `beta/addresses_test.py` holds every page and every link
to it.

The Steam mod setup page is at `/steam-mod-civvis-ai-fix/`. The old
`/battle-civvis-ai-in-civ-6/` links in the README, the Workshop and
the shared 404 page still reach it. Older builds serve the original address.

A page can move more than once, and `MOVED` is a table of single moves: AI
Interpretability went to `/charts/ai-interpretability/` that day and to
`/charts/civ-ai-interpretability/` on 2026-11-24, when it was named Civ AI
Interpretability (operator: "please change AI interpretability to "Civ AI
Interpretability""). An address a page has left is followed move by move to
the first one the lane has the page at, so `/interpretability` reaches the
page in a lane from before the new name and in one from after.

Until that day four pages answered where their names were not: Win Analytics
at `/research` (what the page was called the day it was written), CIVVIS
Performance at `/performance` and AI Interpretability at `/interpretability`
(at the top of the site, though the list keeps them under Charts/), and
Auto-Tourneys at `/tournaments`. Those addresses are in links this site does
not control, so each **forwards** to its page (`MOVED` in `_worker.js`, a 301
with the query kept), in a lane that has the page at its new address.

On 2026-11-24 Auto-Tourneys took its first name back, Tournaments (operator:
"change auto-outnrye to Tournaments. Auto-tourney suggests some self
imrpvoing tourney thing"), and with it `/tournaments`, so `/auto-tourneys`
forwards there now. A lane pinned to a commit from the day in between has
the page at `/auto-tourneys/`, and there `/tournaments/` forwards to it
(`BETWEEN` in `_worker.js`, `verify.BETWEEN`) until a promotion moves it.

On 2026-11-25 Tournaments was named Experiments (operator: "rename
tournaments to experiments"), and its address followed: `/experiments/`.
`/tournaments/` forwarded there for a day, and `/auto-tourneys/` was
followed through it (`MOVED` is a table of single moves). The page's file,
its record and its data slot kept the names they were written under. The
same day each
series on it became an experiment, "Experiment 4: 50 game series" where it
was "Tournament 4" (operator: "REplace tournament with experiment inside
experiments/. that is really what they are. isn't about winning. trying to
learn."), and the seventh, the Indefinite Benchmarking Tourney, stopped
being one: it is the Official Benchmark, in the right-hand column under
Scheduled, and the experiments are numbered without it (operator: "tourney 7
is benchmark. please remove from experiments and make the official benchmark
for now").

On 2026-11-26 it took its name and its address back (operator: "change
experiments back to tournaments"): Tournaments, at `/tournaments/`, and each
series on it "Tournament 4: 50 game series" again, numbered as before
without the benchmark, which stays apart on the right. `/experiments/`
forwards to `/tournaments/` now, and so does `/auto-tourneys/`. A lane pinned
to a commit from while it was Experiments (the front page, until the name is
promoted) has the page at `/experiments/`, and there `/tournaments/` and
`/auto-tourneys/` forward to it: `BETWEEN` lists both addresses the page had
in between its stays at `/tournaments/`, and it is asked of every address on
the way of an address's moves, once the lane has the page at none of them.

On 2026-12-20 Tournaments became a page of Charts/, the third in its list
(operator: "lets move tournaments under charts/. please reorder: general, elo
rankings, tournaments, win analytics, civ analytics, civvis ai
interpretability, civvis performance, project chronology, less refined gen ai
charts"), and by the rule above its address went into the folder:
`/charts/tournaments/`. `/tournaments/` forwards there, and so do
`/experiments/` and `/auto-tourneys/`, move by move. A lane pinned to a commit
from before that (the front page, until a promotion) still has the page at
`/tournaments/` and serves it there; `/charts/tournaments/` is a 404 in it,
like any page a lane does not have yet. `/charts/` opens General since the
same day: `publish.sh` lists General before every other page of the folder,
and the router opens a folder at the first page the lane lists in it.

**Where a page is served is the lane's own commit's to say**, like the page
itself. Every link in a page is relative, so a page works at one depth only,
and `publish.sh`, which is `main`'s, lays out both lanes. So each page states
its address (its `<link rel="canonical">`), and `publish.sh` puts it there; a
page from before pages said so is put where it was written for. A lane
pinned to a commit from before the move therefore keeps the old layout, and
there `/research/` is still the page and `/charts/...` a 404, until the move
is promoted. The source files kept their names (`beta/research.html` is Win
Analytics, `beta/tournaments.html` Tournaments), as did the data slots and
`data/research/`: nothing a reader's address bar shows.

**The site is two whole sets of pages, from two commits: one test set of
everything and one prod set of everything.** Each lane is a
complete tree — the viewer at its root, `/home`, the pages of `/charts` and `/download` beside it —
and every link inside a lane is lane-relative, so reviewing `/test` means
clicking around `/test` and never landing in prod. `/test` follows `main` on
a schedule so the newest site is always reviewable without anyone deciding
anything; `/` is whatever the `site-stable` tag names and moves only when the
tag does: when somebody runs the **to-prod-manual-only** workflow, and, since
2026-11-23 and for now, every six hours when **to-prod-auto-6h** puts the tag
on the commit `/test` is serving. Each lane states
its commit and its pages in its own `build.json`. Both lanes ship in every deployment —
Pages deployments are immutable snapshots of a whole directory, so there is no
such thing as updating half a site; a promotion is nothing but moving the tag
and deploying again, which promotes every page at once.

**A lane is one commit's site and nothing else.** Everything a visitor is
served in a lane is read from the lane's own commit: the engine, the viewer
and its scripts (`shim.js` and `worker.js` with them), every page, the script
that fills a page's figures (`beta/*_page.py`, `home_rankings.py`) and the
data that script reads (the snapshots and definitions under `data/`, the
Elo, the gene ranking). So nothing reaches `/` except by a promotion:

- A page that only `main` has answers at `/test/<page>/` and is a **404** at
  `/<page>/` until the commit that added it is promoted. So does an address
  only `main` has: a page that moves is at its new address on `/test` at
  once and on `/` when the move is promoted, with the old one forwarding from
  then.
- A refreshed snapshot, a newly scheduled tournament, a new record video or a
  re-rated Elo is on `/test` once it is on `main`, and on `/` once promoted.
- A lane built from a commit that is not the invoking tree's own (the stable
  lane, on every deployment) is filled by that commit's scripts. If one of
  them fails, its page is published without figures and the build carries a
  warning; the same failure in `main`'s own scripts stops the publish.

The files in a deployment are not the last word on what an address answers.
**Pages goes on serving a file it has served before for up to a week after a
deployment removes it**, from each data center's cache (its "asset
retention"), so a page that leaves a lane would go on answering there for
every reader near a data center that had served it. The AI Interpretability
page did on 2026-11-23: a 404 on `civvis.pages.dev` and with a query string,
and the old copy at `civvis.ai/interpretability/` itself. So `_worker.js`
holds each page address to the lane's own list (`pages` in its `build.json`)
and answers 404 for a page the lane does not carry, whatever the asset layer
kept. When checking that a page is gone from a lane, ask the address as a
reader would, not only `pages.dev`.

Two things in a deployment are not a lane's, and they are the whole list:

- **The serving shell**: `_worker.js`, `404.html`, `_routes.json`,
  `_redirects` and `_headers`. A deployment has one
  request handler and one 404 page, so they are `main`'s for both lanes, and
  a change to them reaches `/` without a promotion. The 404 page offers the
  pages of the lane the missed address was in; the report dialog posts to its
  own lane (`/report`, `/test/report`), so an issue names the build it was
  filed from.
- **The run ledger**, `results.jsonl` on the `ledger` branch. The games
  played are not a property of any commit, so each lane counts them as of the
  build, with its own script.

Until 2026-11-22 a lane took `shim.js`, `worker.js`, the filling scripts,
most of their data and any page its commit lacked from `main`. The front page
therefore moved with every merge, and the AI Interpretability page answered
there the day it was written, unpromoted. `beta/publish_lanes_test.py`
publishes lanes from a small repository of an earlier and a later commit
and holds each of the rules above, the two layouts among them;
`beta/verify.py` holds every deployed lane to the pages its `build.json`
lists, at the file and at the address, and every address a page has left to
forwarding where the lane has the page.

Repeat visitors cannot be left on an earlier deployment. Each lane's HTML is a
moving pointer and revalidates on every visit. The publisher gives `shim.js`,
`worker.js`, `civvis.wasm`, and every referenced atlas a query version derived
from that file's bytes. A changed file therefore has a new URL and is fetched
after the fresh page arrives; an unchanged file keeps its URL and can be reused
from cache. Legacy unversioned URLs also revalidate. An already-open tab keeps
running its loaded build until it is reloaded.

(`/rust` and `/wasm`, the old build-channel redirects, were dropped in favour
of the real addresses above; they 404 like any other retired URL. The
installed desktop apps' local `/wasm/` channel is unrelated and remains.)

`/` serves the product directly. Setting `ROOT_REDIRECT` in the Pages
environment turns the root into a **302** to anywhere — the escape hatch that
once pointed the domain at the YouTube channel — and unsetting it (or `off`)
serves the site again; neither needs a deploy. The redirect is deliberately
temporary: browsers cache a 301 effectively for ever, and this pointer exists
to be movable.

## How it fits together

| Piece | What it does |
| --- | --- |
| `src/wasm.rs` | The engine's request router for the browser. A child module of `server`, `cfg`-gated to wasm, answering the same endpoints over the same JSON. |
| `beta/worker.js` | Runs the module off the main thread. A turn is not a quick call, and the viewer paints on `requestAnimationFrame`; on the page's own thread the engine would stall the frames it exists to produce. |
| `beta/shim.js` | Intercepts `fetch` before it reaches the network. Also owns the three things that genuinely became the page's job: the turn clock, the selected between-game finale countdown, and saved games in IndexedDB. And it starts the engine again after an error in it has stopped it ("an engine that has stopped"): a played game goes back to its last save, a watched one on to another world. |
| `beta/_worker.js` | The whole site's routing: the two lanes, a 404 for a page its lane does not list, a forward from an address a page has left to where the lane has it (`MOVED`) and from a folder to its first page, the optional gates on `/` and `/test`, and the response headers. |
| `beta/_routes.json` | Which addresses run `_worker.js`. The free plan allows 100,000 runs a day, and a file Pages sends by itself costs none. A visit costs one for its page and one for an engine the browser does not hold; a script or picture costs one only where Cloudflare's edge has no copy. Anything a page asks for again and again belongs in `exclude`, with its headers in `_headers` and its forwards in `_redirects`. So do the four engine addresses a page asks for without end when it never got its `shim.js` (`/state`, `/rules`, `/gene-program`, `/machine-metrics`): the site has no such files, and Pages answers 404 by itself. Past the day's runs Pages goes on without the Worker (fail open): pages, engine and games work as before, `_redirects` answers the simulator's addresses and the ones a page has left, and the report form offers GitHub's own. |
| `beta/landing.html` | `civvis.ai/home` (and `/test/home` from head's revision) — the landing page, one of the site's five pages: the list of all five beside its title (Home, in gold because it is this page; Charts/; Tournaments; CIVVIS, the simulation the AIs play; and AI Debugger, the same game with a seat of your own, at `/debugger`) the project's links (GitHub and YouTube in their own colours, GitHub saying "Everything open source, free", YouTube linking to the channel on every page), one paragraph, the CIVVIS vs Other Top AI Opponents table (series results, versions, dates, settings and playlists, including the two Firaxis collections), the ELO Leaderboard (operator 2026-11-27: "put the elo chart at the top of home/ too, above the benchmarks"; since 2026-12-10 its one Elo table is its scoreboard, "drop the second elo table from home/": the CIVVIS AI strategies, the Firaxis AI at each level, the AI mods, Dev and the centaurs in four columns, 6P Continents, 6P Continents · No Diplo, 6P Continents · No Diplo or Religion and 2P Pangaea Duel, with the Scale of Cheating before them in stars, a star a step, a switch between Firaxis play, the official games in Civilization VI, and CIVVIS self-play, the same table with the simulator's figures, and checks for Non-cheating, Cheating and Include centaur games; its heading ELO Leaderboard (Experimental work-in-progress); from 2026-11-28 to 2026-12-10 it also carried the one table Tournaments and ELO Rankings show, "merge the home elo ranking and the elo chart together into the same elo ranking table and replace both copies with this new merged results. fill out as completely as possible": every player numbered in one ranking in one table (later that day, of the two tables side by side it was first drawn as: "it should be all one table. have civ 6 computer control be just over the 2 columns it represents, not the first col with the player strategies. we should also have data on the player strategies playing firaxis civ 6"), a row a player with its place on the scale of cheating, 0 at Prince to 4 at Deity; then, under its own name and over those two columns alone, what Civilization VI itself measured under computer control, the classic Firaxis AI at Lv 4 to Lv 8 and the CIVVIS AI strategies from the benchmark, a strategy from the games its victory lane played against those levels (`elo_page.seats`), and people from their hot seat games; then CIVVIS self-play, a column a setup, 6P Continents Online with Diplo off and on and each victory alone, 4P Pangaea with Diplo off and on, 2P Pangaea with Religion off and on, a level's figure there its simulator stand-in; any column sorting the table, the players' names staying at the card's edge while the columns scroll under them, a row faintly its kind's colour and a last row kept for mods of the game's AI, none rated yet; one block of rules, markup and script the pages that show it carry byte for byte, drawn from ELO Rankings' own record written into each page's `elo-data` slot by `elo_page.py` at publish; `elo_table_test.py`), screenshots of Firaxis play and CIVVIS self-play, game counts and six videos. The top row shows a single player's view starting six seconds in and 11 games in 90 seconds. Two Lv 8 Deity wins follow (France by science and Maya by culture), then CIVVIS.ai and the AI Debugger. A tile is the video's title and under it the video's picture, which gives its place to the YouTube player, playing without sound, once the tile is on screen (a visitor who asked for reduced motion keeps the pictures and presses one to play it). Every video on the site loops for as long as the page is open (`loop=1` with the video as its own playlist); YouTube's loop comes round to 0 s, so the single player's view is sent back to its 6 seconds each time round through the player's messages (`enablejsapi=1`). The two rankings that stood here moved to Win Analytics on 2026-11-22. The viewer's masthead carries the same six in the same order down its left side, with whichever of CIVVIS and AI Debugger it is showing in gold. The list is a tree that keeps its branches folded: a page's own pages are listed under it only while it is the page on screen. Charts has one, Performance (`beta/performance.html`), which Charts lists under itself and which lists itself there, in gold; the viewer (CIVVIS and AI Debugger, the two tools) lists no branch. |
| `beta/research.html` | `civvis.ai/charts/win-analytics` (and `/test/charts/win-analytics`) — Win Analytics, the third page under Charts/ (the first, and the one Charts/ opened, until 2026-11-24; the page was named Research, then Musings, then Charts, until 2026-11-22: these file names did not move, and the address was `/research` until 2026-11-23). Charts/ stands between Home and Tournaments in every page's list, with its pages, Civ AI Interpretability, Civ Analytics, Win Analytics, ELO Rankings, CIVVIS Performance, Unreviewed Gen AI Charts and Project Chronology (AI Insights stood first from 2026-11-24 to 2026-12-04; in that order since 2026-11-24, operator: "move ai interpretablity to the top of the charts/ then civ analytics, win analytics. elo rankings.. civvis performanc"; Unreviewed Gen AI Charts last since 2026-11-26), under it on those pages: charts read off the games the CIVVIS AI agents play. The page opens on the benchmark against the game's AI, across the page (operator 2026-11-23: "our primary Firaxis Civ 6 AI benchmark - win rate on each level"): two tables side by side over the finished games of the tournaments the Tournaments page lists, the games that allowed the Diplomatic victory at the left and the games played with it off at the right (the other way round until later on 2026-11-23: "put diplo victory allowed to the left of no diplo victory"), each a row per level from Lv 8 Deity down to Lv 4 Prince and a column for the last 2, 7 and 30 days and one for every game, All (operator 2026-12-11: "lets change last 30 days on our win rate tables to 'All'", then "lets change win rate table cols to 2 days, 7 days, 30 days, all"; until then the last 1, 3 and 7 days), a cell reading the win rate and its games, `14% (181)`. Under it, across the page, are the graphs, CIVVIS self-play's first and the games against Civilization VI's own AI under it, each game length split by victory type. Under self-play's, how those games end a day of batches at a time, a chart for each set of victories they are dealt (`self_play_rules`, off the reports in `docs/gene_screens/`). The two rankings that stood to their right from 2026-11-22 (the home page's until then) and the tree of build orders that stood over the benchmark on 2026-11-23 are on ELO Rankings and Civ Analytics since that evening. (Until later on 2026-11-22 the page was two equal columns, the AI's games on the left and self-play on the right.) The first is when each victory type lands, by Online-speed turn, in CIVVIS against Civilization VI's own AI and in CIVVIS self-play (every seat an agent, in the simulator), six players on Continents to 250 turns. A slider over the games against the AI picks the AI's level, Lv 4 Prince to Lv 8 Deity (the page opens on Deity; operator 2026-11-23: "ai level in charts can go from lv 4 to lv 8"), and the line of counts under their name gives CIVVIS's win rate at it. The games against the AI are three charts of stacked columns per span of turns (every victory, the AI's wins, CIVVIS's wins) and self-play is one. A small chart per victory with both kinds as lines, and the figures as tables, stood under them until 2026-11-26 and are on Unreviewed Gen AI Charts since. Each kind of game counts a window of its own, last 7 days, last 30 days or every game: self-play opens on 7 days and the games against the AI on 30; 5- or 10-turn spans. Self-play's control also offers its last 1 day and last 3 days (operator 2026-11-24: "to win analytics civvis self play, add 3 days and 1 day options please. 1 day covers last 24 hrs"): the 24 and the 72 hours before its newest game finished, counted game by game when the snapshot is taken (`research_page.py --self-play` reads each game's finish off its part of the batch: the part's last write, less the lengths of the games after it) and kept under `last` in `data/research/self_play_endings.json`; the line under the title says the hours and the moment they run back from. |
| `beta/research_page.py` | That page's figures. `publish.sh` runs it and writes the result into the page's `research-data` slot. Self-play comes from the snapshot `data/research/self_play_endings.json` (the lane's own commit's), which `research_page.py --self-play <state dir>/batches data/research/self_play_endings.json` rebuilds from the gene-screen batch rows on the machine that plays them; the Deity games come from `results.jsonl` on the `ledger` branch, each kept only when its run summary there says Online speed and a limit of at least 250 turns. The benchmark's three tables of win rates (`tournament_rates`: the games that allowed the Diplomatic victory, the games played with it off, and the Lv 8 Deity games played with the Religious victory off as well, which are not in the second, each by level over the last 2, 7 and 30 days and every game) are counted off the same result lines by the tournaments' definitions, `data/tournaments.json`, through `home_rankings.tournament_series`, so they hold the games the Tournaments page holds; which table a game stands in is read off its run summary on the ledger (its Diplomatic and Religious switches, `rate_table`). The tree of build orders (`build_orders`), which Civ Analytics shows and Win Analytics is not sent (`for_page`), counts every finished game against Deity on the ledger with one CIVVIS agent in it. A game's opening is the capital's build order, as `civ6_ladder.opening_builds` reads it off the game's events: what its production finished and, marked `:dropped`, what it put production into and dropped unfinished (operator 2026-11-24: "capital cant make a settler first - needs 2 pop": a Scout taken up on turn 1 and dropped at pop 2 is "Scout, dropped", then "Settler"), every two boards in a row compared, within a turn too (a chop finishes an item mid-turn), an item done only when the progress toward it is gone, so a bought or handed-over item (a pantheon's free Settler) is not one. The harness writes it into the run's summary (`build_order`, with `build_order_reading`, the way it was read: `civ6_ladder.BUILD_ORDER_READING`), where this script reads it when that is the way the reader reads now, and the other games are in the snapshot `data/research/build_orders.json`, which `research_page.py --build-orders . data/research/build_orders.json` fills from the event logs on the `ledger` branch (run it after `git fetch origin`; it adds the games the snapshot does not hold and whose summary carries no opening read that way, about a minute for a thousand games, and reads every game afresh when the snapshot's `reading` is not the reader's, or with `--again`). A publish reads off their logs the few openings neither holds, at most `BUILD_READ_AT_PUBLISH`. What it cannot read costs the page its figures, never the publish. |
| `beta/elo.html` | `civvis.ai/charts/elo-rankings` (and `/test/charts/elo-rankings`) — ELO Rankings, the fourth page under Charts/, after Win Analytics (operator 2026-11-23: "add that to a new page: Charts/ELO Rankings. this should be after win analytics in the ordering. at the top of this page is the player straetgies, pulled from win analytics"). At the top, the ELO Leaderboard, the table Home shows, from the same source (`beta/scoreboard/`; operator 2026-12-23: "we should use the format of the elo table on home rather than the elo table under elo rankings ... sync/link the 2 so there is no drift"). Each level's two readings, the benchmark's games against the real AI and the simulator's Difficulty dial (our stand-in agent with the level's handicap), stood beside them until 2026-11-26 and are on Unreviewed Gen AI Charts since. Under them the Elo over time (operator: "a running graph over time of the top 10 elo civvis ai agents, as well as our elo estimations benchmarks for the lv 4 - 8 firaxis civ ai"): each agent's rating at every published fit, a step a fit, and each Firaxis level a point a day, every line named at its end, a crosshair listing every line's value, and every point as a table. |
| `beta/scoreboard/` | The site's one Elo table, on Home, Tournaments and ELO Rankings: its rules (`table.css`), its markup (`table.html`) and its script (`table.js`). A page names where each goes (`scoreboard: rules`, `scoreboard: markup`, `scoreboard: script`) and carries none of them; `elo_page.py` puts them in at publish, so a change here changes every page. `beta/elo_table_test.py` holds it. |
| `beta/elo_page.py` | That page's record. `publish.sh` runs it on ELO Rankings, Home and Tournaments: it puts the one Elo table (`beta/scoreboard/`) where the page names it and writes the figures the page reads into its `elo-data` slot. The agents are the lane's own `data/strategy_elo.json` and every fit before it, `data/strategy_elo_history.json` (`tools/strategy_elo_history.py`; the rating run appends its point). The Firaxis levels are rated from the benchmark (operator 2026-11-23: "we should have our benchmarking games update our elo"): every finished tournament game at Lv 4 to 8 on `results.jsonl`, through `home_rankings.tournament_series`, each a table of our seat and five Firaxis AIs, our seat rated as the agent that plays its lane in the simulator (`TWINS`) as published when the game began; the fit is `strategy_elo`'s model, solved for each level (`fit_level`), over the last 7 days for its rating now and for each day's point. So the levels move with every finished game, whatever the rating runs do. The strategies it lists, in every table and on the graph, are the ones Civilization VI can test (operator 2026-12-12: "we should only have testable strategies in the elo rankings"): the six a seat there is rated as (`TESTABLE`, `TWINS` and the seat with no lane). The simulator's other four are left out of every reading and named under the record's `unlisted`. See `docs/ELO.md`. What it cannot read costs the page its figures, never the publish. |
| `beta/civs.html` | `civvis.ai/charts/civ-analytics` (and `/test/charts/civ-analytics`) — Civ Analytics, a page under Charts/ (operator 2026-11-23: "add another page: Civ Analytics"). One timeline of a game's decisions (operator 2026-11-24: "reflect on the top most important decisions a civ player has to make throughout the game. rank them into a list chronologically ... so the whole thing is really one logic timeline of making decisions in civ"): under the intro, an index of nine decisions in the order a game asks them, each with the turns it is open at Online speed as a bar on the game's 250 and a link to its charts (1 when to settle the capital, turns 1–5; 2 capital build order, 1–30; 3 how fast and how wide to expand, 1–50; 4 which techs to research first, 1–250; 5 which policy cards to slot, 9–250; 6 a pantheon and a religion or none, 10–60; 7 holding the land when a neighbour invades, 30–150; 8 keeping up with the leader's science, 50–150; 9 which victory to race for, 100–250; 4 and 5 since 2026-12-03, put where a game first asks them, the first research on turn 1 and the first card on turn 9 in the middle game), and the charts below stand in that order, each decision headed by its place, its turns and why it matters. The civ is set before turn 1 by the game's setup, not by CIVVIS, so its record stays at the bottom. First, one win rate per capital founding turn from 1 through 5, pooled across finished Online-speed games against Firaxis AI. Next, the tree of build orders (operator 2026-11-23: "add a tree for the early build order win rates for deity games ... sort the tree by win rates descending"): for the games against Lv 8 Deity AI, the capital's first step, best win rate first, each row a step with the win rate and its games, `5.1% (1,174)`; pressing a step lists the steps after it, the same way, and so on eight steps deep. A step is what the capital's production finished, or, marked, what it put production into and dropped unfinished (operator 2026-11-24: "capital cant make a settler first - needs 2 pop": a Scout taken up on turn 1 and dropped at pop 2 is "Scout, dropped", then "Settler"). Then, under one row of filters (games: Lv 8 Deity first picked, down to Lv 4, or CIVVIS self-play; the Diplomatic victory any, on or off; the last 7 days, 30, or all), the win rate by the turn the second city was founded and by the turn of the third, a column per span of turns (operator 2026-11-23: "a 2nd city down vs win rate graph by lv default lv 8 and 3rd city down turn win rate"), and by the cities CIVVIS held at turn 50 (beside it, its median cities against the best rival it had met and the share of games level with that rival or ahead), then the techs in the order CIVVIS really researched them (operator 2026-12-03: "add a ranking of the techs in the tree most accelerate too. which were more consistently before the others in the tree. which were really gotten first?": a row a tech, its place in the order as a bar over the middle half of the games, its middle turn, how often it came before the other techs the game had, how many places ahead of its place in the tree, cheapest first, it was taken, and the win rate of the games that had it by its middle turn and of those that had it later; sorted by any of the four) and the policy cards (operator 2026-12-03: "add a graph to civ analytics on policy cards (maybe bucketed to every 5-10 turns) by win rate descending. i want to see what policy cards help win rate the most": a row a card, its slot's colour beside its name, a column per ten turns, each cell the win rate of the games that had the card in a slot then, shaded blue or orange by how far it is over or under every game still being played in those turns, best first by any column's head, with the win rate at any turn and the edge, its win rate less those games' averaged over its spans, before the spans), the win rate with a religion founded and with none, and a list of win rates per pantheon belief, per founder belief and per follower belief (operator: "filterable by the typical stuff (lvs, etc). we should have a win rate for each pantheon belief and a win rate for each religion first belief"), and the win rate by the turn another civ first invaded CIVVIS, a column per span of turns and one for never (operator 2026-11-24: "make a chart of the win odds by the turn that a civ is first invaded by another civ and add to civ analytics"; an invasion is a major civ's attack on one of our cities or districts, or on one of our units where it or its attacker stood on our land), the win rate by CIVVIS's science at turn 100 as a share of the best rival's (beside it, the median share and the share of games at half or more), (operator 2026-11-24: "make a top chart or two that shows monitors the problem"). The win rate per victory the game's seat was set to aim for stood under the victory decision until 2026-11-26 and is on Unreviewed Gen AI Charts since; the decision keeps its place in the timeline, with a link to it. Last, the winningest civs: against Lv 8 Deity AI since 2026-11-16, and beside it the self-play seats, under a note that a civ's record is its own bonuses and how well the AI's strategy uses them (operator: "winningest civs is just due to whatever modifications and chosen for the civ and how well the ai straetgy handles that"). |
| `beta/civs_page.py` | That page's record, written into its `civ-data` slot: the tree as `research_page.research` builds it (`build_orders`), taken from that record so the two pages cannot read an opening two ways; pooled wins and games by capital founding turn 1 through 5 at Online speed (`games.capital_settlement`), and a row per finished game at Lv 4 to Lv 8 with its level, Diplomatic switch, result, day, second and third city turns, pantheon and founding beliefs (`games`), off the run summaries' `founding_marks` and the snapshot `data/research/game_marks.json` (`--marks` adds the games since from the event logs), and last the turn another civ first invaded it (`invaded`: 0 for never, -1 when nothing says), off the run summaries' `first_invasion` (`civ6_ladder.invasion_reading`) and the snapshot `data/research/first_invasions.json` (`--invasions` adds the games since), and after it the game's cities and the best rival's at turn 50, its science at turn 100 as a percent of the best rival's and the victory it aimed for (`progress`, off the run summaries' `economy_marks` and `victory_target`; -1 where no summary holds a mark, 0 for no target); the techs and the policy cards (`policy_tech`, decisions 4 and 5), counted at publish into a table for each level, set of victories allowed (any, every one, Diplomatic off, Religious off too) and window of days (7, 30, all) the filters offer, keyed `<level>/<switch>/<days>` and a repeat naming the first key with its games (`same`), each the ranking of techs (`tech_table`: per tech its games and wins, its middle turn, its place in the game's order at the quartiles, how often it came before another tech the game also had, and the games that had it by its middle turn and later with their wins; each tech's place in the tree taken cheapest first off `data/techs.json` is held once, `tree_places`) and the table of cards (`card_table`: per span of ten turns the games still being played and their wins, and per card slotted in five games or more its games and wins at any turn and span by span), off the run summaries' `policy_tech_marks` (`civ6_ladder.policy_tech_reading`: the cards in our slots on each turn's boards and the turn each tech was first ours) and the snapshot `data/research/policy_tech.json` (`--policy-tech` adds the games since from the event logs; a publish reads the newest `POLICY_TECH_READ_AT_PUBLISH` games neither holds off their logs; counted only for a page that draws them, so Unreviewed Gen AI Charts, filled by the same script, is spared them); the figures whose readers came after most of the games, off the snapshots `data/research/late_marks.json` (`--late-marks`) and `data/research/production_spent.json` (`--production`: our Production at turn 100 and what that of turns 51 to 100 went to, `civ6_ladder.production_spent`), each of which its command brings up from the event logs; the games against the rated AI mods set beside those against Firaxis's own AI (`ai_mods`, `beta/ai_mods.py`, for the Unreviewed charts); the self-play seats batch by batch (`self_play`), off the snapshot `data/research/self_play_seats.json` (`--self-play <batches_dir>` rebuilds it); and the civs as `home_rankings.civs` counts them. Since 2026-12-22 the slot holds the table of policy cards and techs the page opens on, and every other is in `tables.json` beside the page (`split`), asked for when a reader reaches for a filter: they were 86 of the page's 149 KB. `verify.py` (`rest_problem`) refuses a lane whose page asks for a file it does not have The games against an AI mod the ELO Rankings rate are never in those rows: `mods.json`, a file beside Unreviewed that its Rivals pick asks for, holds them (`set_apart`). Civ Analytics reads a third as many of their fields: they are in its slot, behind its own Rivals pick, and its Biggest levers count them (2026-12-24: every card had stopped on December 22). Their cards and techs have tables of their own, `mods/<level>/...`. |
| `beta/performance.html` | `civvis.ai/charts/civvis-performance` (and `/test/charts/civvis-performance`; `/performance` until 2026-11-23) — CIVVIS Performance, the fifth page under Charts/ in the list, and the last until Unreviewed Gen AI Charts was put after it on 2026-11-26: it stands under Charts/, set in, after Civ AI Interpretability, Civ Analytics, Win Analytics and ELO Rankings, on those pages and on itself and on no other page. How fast a complete game is played. It opens on its top chart, CIVVIS computer control: game speed over time (since 2026-11-24): how long one game takes with CIVVIS at the controls of Civilization VI itself, end to end, as four tiles (the last seven days' middle game and how many times faster than by hand that is, the same per turn, the newest day, the record's first week) and a line of each day's middle game inside the band that holds eight games in ten, for a whole game or for one turn. Then how many times faster than a game played by hand, as tables. Then each way of playing over time, and the path through one game. The speed timeline (`#perf-line`, "Civ Game Speedup - Synthetic Data Pipeline", `beta/speedup_timeline.py`) stood on the home page over the videos until 2026-11-24, then in the middle of this page, and since 2026-11-27 is this page's first part, over the computer control chart (operator: "move civ game speedup - synthetic data pipeline up to the top of civvis.ai performance"). Then the fastest game on video: the record's picture, which plays the YouTube video in its place when pressed (nothing of YouTube's but that picture is asked for before then), its time as the one large figure, and the earlier records under it. Then how long a self-play game takes (every seat an agent, six players on Continents, Online speed, 250 turns): a tile each for the 1st, 10th, 50th, 90th and 99th percentile of the games' wall-clock seconds; latest batch, last 7 days or every game. The games as columns per span of time with the five marked, game time batch by batch (the middle game as a line inside two bands, p10 to p90 and p1 to p99, with every batch's figures as a table), and the path's steps by kind stood here until 2026-11-26 and are on Unreviewed Gen AI Charts since. |
| `beta/control_times.py` | The computer control benchmark, the Performance page's top chart: every game of the verification games played to a victory, timed end to end (by the harness's own clock, `seconds` on its line of `results.jsonl`, for a run since 2026-11-24, and from the launch stamp in its tag to the stamp of its result before), as a day's three percentiles, the last seven days and the first seven. Read from the `ledger` branch when the site is published, like the home page's civ table, so a finished game is on the chart with the next publish. `docs/CONTROL_GAME_TIME.md` is the write-up; tests: `beta/control_times_test.py`. |
| `beta/performance_page.py` | That page's record. `publish.sh` runs it and writes the result into the page's `performance-data` slot (from the lane's own commit). The speed timeline is the record's `timeline` and the tables over it its `speedup`, both worked out by `speedup_timeline.py`. The computer control games' times are `control_times.py`'s, from the run ledger. **A new record video is a line in `data/performance/fastest_game_videos.json`** (its YouTube link, the seconds it shows a game played in, that time as its title words it, the day it was posted, its title): the one with the fewest seconds is the page's video. The times come from the snapshot `data/performance/self_play_times.json`, which `performance_page.py --self-play <state dir>/batches data/performance/self_play_times.json` rebuilds from the gene-screen batch rows on the machine that plays them (a game per seed, its `secs`; finished batches only). The snapshot holds the percentiles and a count of games per span of time, taken on the games themselves, not the games. The page's part on the path through one game is `data/performance/path_steps.json` (`path` reads it), and **a new reading of the path is `tools/path_steps.py --binary <release civvis> --record`** (`docs/PATH_STEPS.md`). What it cannot read costs the page its figures, never the publish. |
| `beta/random.html` | `civvis.ai/charts/unreviewed-gen-ai-charts` (and `/test/charts/unreviewed-gen-ai-charts`) — Unreviewed Gen AI Charts, the sixth page under Charts/, and the last until Project Chronology was put after it on 2026-11-28 (operator 2026-11-26: "please add another chart to the end of charts/ called random ai charts. please move all the ai generated charts that i havent approved of or we have discussed to here"). The charts an agent added to the other pages of Charts/ on its own, beside or beyond what the operator asked for, each under the name of the page it came from, in the order of Charts/: from Civ Analytics, Victory aimed for (its decision stays in that page's timeline, with a link here); from Win Analytics, each victory's timing, the figures, and each level of the Firaxis AI beside the simulator's of that name, by the games one strategy wins against five of it (`data/research/simulated_levels.json`; ratings on ELO Rankings' two scales until 2026-12-23); from CIVVIS Performance, where the steps are, the games by how long they took, and game time build by build (the batches to 2026-11-21, then a benchmark hour a day). A chart moved with its markup, its rules (each page's held to its own group by the group's class, `.rnd-civs` and so on, so two pages' rules for one class cannot meet) and its script, unchanged, and reads what it read there: the page carries the slots of the pages its charts came from (`civ-data`, `research-data`, `performance-data`), and `publish.sh` fills them with the same scripts. A group whose record did not arrive stays folded away. A chart the operator asks for goes back to its page, or to the page he names; a chart he discusses is his and goes back too. Tests: `beta/random_page_test.py`. |
| `beta/chronology.html` | `civvis.ai/charts/project-chronology` (and `/test/charts/project-chronology`) — Project Chronology, the seventh page under Charts/ and the last until General (operator 2026-11-28: "add a project chronology to charts/ at the end for now. post the important milestones along a timeline. show the progress we've made. ai capability, simulator performance, new features, other"). A row of figures, each a reading now over the reading it is set against; one row of switches (a category, and the order of the list); a timeline with a row for each category and a dot for each milestone, the few major ones named on it; and under it every milestone in words, a month a heading, each with its day, its category, a sentence or two and where to check it. A dot opens its line of the list. Three hues and the page's grey: no four hues stay apart for every common colour-vision type, so Other wears the grey, and no colour stands alone (rows, chips and figures are named in words). |
| `beta/chronology_page.py` | That page's record. `publish.sh` runs it and writes the result into the page's `chronology-data` slot from the lane's own `data/chronology.json`, the list of milestones somebody keeps by hand: the day, the category, the title, the detail and the sources of each, with `major` and a short `label` on the few the timeline names. It holds every line to its shape and words each source (a pull request, a commit, a release and a file open on GitHub, a video on YouTube; a game on the ledger is printed as its tag). Nothing is read off the ledger at publish. `beta/chronology_page_test.py` holds the file to the same shape and checks the milestones that restate a file of this repository against that file. To add a milestone, add a line to `data/chronology.json`. |
| `beta/general.html` | `civvis.ai/charts/general` (and `/test/charts/general`) — General, the first page under Charts/: how many games are played through time across six streams in order: CIVVIS self-play games (orange) with Firaxis self-play underneath (Civilization VI itself with Firaxis's own AI in every seat, what self-play could do before CIVVIS), Firaxis Single Player Benchmarking (blue), Firaxis Hotseat Testing (teal), and Dev Playtesting (violet) with Centaur Games underneath. Each card shows the count of the last 7 days, of the 7 days before, and of all time, plus a chart by UTC day. One row of switches scopes all charts ("7-day total" line or "Each day" bars; 30 days, 90 days, All). Home (`beta/landing.html`) shows all six vertically stacked under the ELO Leaderboard — with Firaxis self-play promoted above CIVVIS self-play games and Centaur Games styled as a smaller indented subrow under Dev Playtesting — with their absolute totals, short explanations, trend sparklines — plus 24 hr peaks on CIVVIS self-play games and Firaxis Single Player Benchmarking — per-game duration ranges (Firaxis self-play's is the two games timed for the speed timeline), and `@civvis` YouTube video counts in the farthest-right column, followed by a final Thought exercises / Minigames row with CIVVIS: Edge of Tomorrow, Doctor Strange's CIVVIS (tracking sets of simulations and total subsimulations), and CIVVIS: Moneyball subindented underneath from browser-local `localStorage` (`civvis-thought-exercises-v1`, written by `web/assets/app_debugger.js`), all flanked by screenshots of Firaxis Civilization VI (`beta/assets/firaxis-civ6.webp`, left margin) and CIVVIS (`beta/assets/civvis-sim.webp`, right side) illustrating the simulator's zoomed-out abstraction. |
| `beta/general_page.py` | That page's record and Home's six game-count rows: `publish.sh` runs it on both pages and writes the result into each one's `general-data` slot. `self_play` counts self-play tournaments under `docs/gene_screens` (`self_play_page`); `firaxis_self_play` (Firaxis self-play) counts finished games of Civilization VI itself with Firaxis's own AI in every seat (`civvis_seats == 0`, `firaxis_seats >= 2`, no rival AI mod) on `origin/ledger:hotseat_testing.jsonl`, where `tools/civ6_play.py --firaxis-self-play` records each one it finishes (until 2026-12-20 it counted the opposite table, CIVVIS on every seat, which is a Hot Seat test and counted as one now); `firaxis` (Firaxis Single Player Benchmarking) counts finished single-seat games on `origin/ledger:results.jsonl`; `hotseat_testing` (Firaxis Hotseat Testing) counts finished unattended Hot Seat tables with a CIVVIS seat on `origin/ledger:hotseat_testing.jsonl` (`tools/hotseat_testing_ledger.py`) combined and deduplicated with multi-seat Hot Seat tables on `results.jsonl`; `dev_playtesting` (Dev Playtesting) counts distinct `dev` games of 20+ turns on `origin/ledger:people.jsonl` plus published playtests in `data/dev_playtests.json`. Add each missing game once with its tag, YouTube ID, UTC start and end from the game log, turn and any handoff. Reuse the tag or start when importing it to the ledger. Only Playtests 4, 6 and 7 use upload dates. These extra records do not affect ELO; `centaur_games` (Centaur Games) counts the subset closed out by a CIVVIS AI (`closer` set). For each kind: `week`, `prior`, `total`, `undated`, `from`, `daily`, and `videos` (`YOUTUBE_VIDEOS`), and for the four kinds whose games are timed `time`, which Home shows as the time a game: Firaxis self-play's is read off the `seconds` of its recorded games (`firaxis_self_play_time`), and its row shows the middle game over the middle nine in ten (`nine`). Game totals are computed at build time. Update `YOUTUBE_VIDEOS` when auditing the public playlists. `beta/general_page_test.py` holds the counting rules, both pages, and the drawn charts. |
| `beta/battle.html` | `civvis.ai/steam-mod-civvis-ai-fix/` — Steam Mod: CIVVIS AI fix. Three steps for Single Player, followed by expandable settings, help and optional desktop app instructions. Links to `#windows` and `#mac` open the app section on the matching tab. Checked by `beta/battle_page_test.py`. |
| `beta/insights_page.py` | The record of AI Insights' chart, on Unreviewed Gen AI Charts since 2026-12-04 (operator: "move ai inishgt chart into unreviewed gen ai charts. scra the title and notes"): `publish.sh` runs it and writes the result into that page's `insights-data` slot, and into AI Insights' own in a lane pinned to a revision from before, which still has `beta/insights.html` at `/charts/ai-insights`; main has no such page, and its lane answers 404 there. Under `speed`, the games against Civilization VI's AI at Lv 5, 6, 7 and 8 (`LEVELS`, the switch's order): each level's every counted game, CIVVIS's wins among them, its days, the count on each turn per victory type, and `median`, the turn half of them were over by. The games are Win Analytics' own, counted by its functions (`research_page.level_groups`, `research_page.window`) off `results.jsonl` on the ledger branch, so the two pages draw the same games. |
| `beta/interpretability.html` | `civvis.ai/charts/civ-ai-interpretability` (and `/test/charts/civ-ai-interpretability`; `/interpretability` until 2026-11-23, `/charts/ai-interpretability` until it was named Civ AI Interpretability on 2026-11-24, operator: "please change AI interpretability to "Civ AI Interpretability"") — Civ AI Interpretability, the first page under Charts/ and the one Charts/ opens, again since 2026-12-04, when AI Insights, put over it on 2026-11-24, left the list; it was the first earlier that day too (operator: "move ai interpretablity to the top of the charts/ then civ analytics, win analytics. elo rankings.. civvis performanc"; it was the last from 2026-11-22, operator: "Add a new chart to the bottom of Charts/ called AI Interpretablity"), listed under Charts/ on its six pages and on no other. How a CIVVIS AI agent decides, read from both ends. Top down: the steps of one turn as a strip of squares in source order, sorted into five kinds by what a step's name says it does (read the board and plan, research and govern, spend, fill the city queues, order the units); then the plan through a game, as the seats of the newest finished tournament batch wrote it down: the share of seats in each posture per span of turns and by how far through the game, what each kind of seat aims for against what it wins by (one set of allowed victories at a time, set only against the same set of the batch before), and the middle seat's cities, science, culture and military at every 25th turn. One control picks the kind of seat (every seat, its own choice, or one of the six victories) for all of them, another the victories allowed. Bottom up: every screenable gene as a dot, by its on-less-off win rate and how sure the estimate is that it helps, with the eight best and the eight worst as tables. |
| `beta/interpretability_page.py` | That page's record. `publish.sh` runs it and writes the result into the page's `interpretability-data` slot (from the lane's own commit). The turn's steps come from `tools/codemap.py`'s reading of `take_turn_inner`, each sorted by its name (`KINDS`), with the size of the shipping Rust under `src/ai`; the genes from `GENE_HEURISTIC_RANKING.md`, and what each is worth where a Diplomatic victory is allowed and where it is off (`apart`) from the last week's reports in `docs/gene_screens/`; the plans from the snapshot `data/interpretability/self_play_plans.json`, which `interpretability_page.py --self-play <state dir>/batches data/interpretability/self_play_plans.json` rebuilds from the newest finished gene-screen batch's rows on the machine that plays them (each seat's `victory_portfolio.trace`, `player_target`, `trajectory` and result). The postures are counted twice: by turn, `SPAN` turns a column, and by how far through its game each turn is (`through`, `THROUGH` parts of every game, each seat one in every part it played through: operator 2026-11-27, "produce another the plan through a game chart where the x axis is % through the game"), and apart for each set of victories the batch dealt its games (`sets`: a seat told to aim for a victory its game does not allow plays for another); a snapshot without the second is rebuilt, not read. What it cannot read costs the page that section, never the publish. |
| `beta/tournaments.html` | `civvis.ai/charts/tournaments` (and `/test/charts/tournaments`) — the Tournaments page, the third under Charts/ in every page's list since 2026-12-20 and at `/tournaments` until then (but for 2026-11-22 to 2026-11-24, when it was Auto-Tourneys at `/auto-tourneys`, and 2026-11-25 to 2026-11-26, when it was Experiments at `/experiments`; all three forward here). A tournament is one idea played out: a set number of verification games under fixed conditions. On the left 60%, the ELO Leaderboard at the top (since 2026-12-13 the table Home shows, now one source for both, `beta/scoreboard/`: the strategies Civilization VI can test, the Firaxis AI, the AI mods and Dev, a row a player across the four kinds of game, drawn from the `scoreboard` of the `elo-data` slot that `elo_page.py` fills; it was the one table of ELO Rankings from 2026-11-28 until then) and under it the Official Benchmark (the definition marked `benchmark`, apart from the tournaments and not numbered), drawn as a running series is, with its win rate by level; on the right 40%, the ones scheduled at the top, then the tournaments in one row that scrolls sideways (operator 2026-12-09: "civvis tournaments shoudl scroll horizontally through the tournaments. default to the ongoing tournament(s), which should be on the right end of the scroll"): the finished ones in the order they began, the first at the left end, then the ones being played, at the right end, where the row opens; a card a tournament (record, a square per game in the order played, wins by victory, and for one being played its latest games), two arrows to step one at a time, and the row only as tall as the tournament in it. Until then the tournament running was a list over the finished ones in the table that stood on the home page until 2026-11-21 (operator 2026-11-27: "in tournaments, move elo rankings to left side at the top. lets put the tournament on the rigth. scheudel can stay top right. benchmark left."). Each tournament's title line is its number and its short description, "Tournament 4: 50 game series", the largest line it has; with the definition's name under it, that is the left third of every tournament in all three lists, and everything else (hyperparameters, record, squares, dates, durations, conditions, notes, result video) is on the right two thirds. The hyperparameters come first there (operator 2026-11-23: "please spell out the tourney hyperparameters for each tourney clearly"): the settings every game of the tournament was played under, a name and its value to a line, the same thirteen names in the same order for every tournament. Under the record, across the page, **Self-play tournaments** (operator 2026-12-10: "we should add our self-play tourneys to the website. add to a section in auto-tourneys for self-play, as opposed to the Firaxis play. go through our history of auto-tourneys and the changes to the genome made over time and add to that section of the website"): CIVVIS against itself in the simulator, where everything over it is CIVVIS against Civilization VI's own AI. Five figures (tournaments, games, seats played, genes in the pool, genes on by default); a chart of the default genome over time, the genes in the pool and the genes on by default as two lines over the genes turned on and off at each standard screen; the dated changes to the format; and a table, a row a tournament, newest first, the genome that ships now at its head, where a row whose genome moved opens on the genes that did. It is a section of its own and not a part of the record, so a build with no run ledger still shows it; its slot is `self-play-data`. |
| `beta/tournaments_page.py` | That page's record. `publish.sh` runs it and writes the result into the page's `tournaments-data` slot. It reads the definitions in `data/tournaments.json` (the lane's own commit's, so a tournament scheduled on `main` is listed on `/` once promoted) and counts the games off `results.jsonl` on the `ledger` branch with `home_rankings.tournament_series`, the same count the live mirror's Mode line uses. **Scheduling a tournament is adding its definition** (`name`, optional `idea`, `conditions`, `start`, `series_size`, `match`): a definition none of whose games has finished is listed as scheduled, in file order. **A result video is a line in the file's `videos`**, the tournament's number against its YouTube link: the page links it with that tournament's games (only a YouTube watch link is carried). **A tournament's short description is a line in the file's `descriptions`**, by number in the same way (or a `description` on its definition, used when the list has no line for its number): every tournament has one, so add it when a tournament is scheduled or begins. **A tournament's hyperparameters are a line in the file's `hyperparameters`**, by number in the same way (or `hyperparameters` on its definition): Games, AI level, Players, Victory types, Civ, Strategy, Map, Game speed, Turn limit, Ruleset, Played in, Game end and CIVVIS agent, put in that order (`HYPERPARAMETERS`) whatever order the file has; add them when a tournament is scheduled. A page whose slot is still `null` says it has no record. |
| `beta/self_play_page.py` | That section's record. `publish.sh` runs it after the page's other two and writes the result into the page's `self-play-data` slot. It reads nothing but the lane's own commit: every report under `docs/gene_screens/` whose `kind` is `gene_screen_analysis` (found, never listed) is one tournament, with its games, seats, table, rung, the share of its games each victory ended and, for a continuous batch, when it began and how long it played; `docs/gene_ledger.json` gives the genome that ships today and the rule's figures, and `data/evolved/best.json`, the last genome the league bred, one milestone's line. **The default genome is read from a batch's own draw** (`profile.prior`): a gene, or a family of versions, drawn on at more than half the seats was on by default when the batch was built, and the version with the largest chance is the one that shipped. The standard screens (random genomes, the standard shape, Prince) are a chain in the order played, each compared with the one before: genes turned on, genes turned off, versions changed. A probe (fewer than `SCREEN_AT_LEAST` genes drawn), a paired screen and a batch at another rung are listed and are not links of the chain. The milestones a report can date are dated by the first report that shows them; the three it cannot (the league retired, the batch rule, hysteresis) carry the day `docs/GENE_SCREEN.md` and `docs/closed/LEAGUE.md` give, and `beta/self_play_page_test.py` holds each to its sentence there, the early screens to the order their builds were committed in, and opens the filled page in a browser to read the section as drawn. |
| `beta/home_rankings.py` | The site's two rankings, on ELO Rankings and Civ Analytics since 2026-11-23 (`elo_page.py` and `civs_page.py` take them from here; Win Analytics had them from 2026-11-22 and the home page before, and a lane pinned to either is still filled into its `rankings-data` slot), and the fastest game for older home pages that still have a `home-videos` slot. The rankings: the winningest civs of the verification games (our AI's win rate as each civ against Civilization VI's own AI, best first, over the Lv 8 games that began on or after 2026-11-16: `CIVS_LEVEL`, `CIVS_SINCE`), on the left, and the Civ AI Agents by published Elo (`data/strategy_elo.json`, handles from `strategies::ROSTER`) on the right. `publish.sh` runs it against the lane's own revision and writes the result into the page's `rankings-data` slot, so nothing is committed as a copy; a page whose slot is still `null` hides the lists. The civs are the one list that is not a property of the revision: they are read from `results.jsonl` on the `ledger` branch, where `tools/civ6_ladder.py publish-run` adds a line as each game finishes, so both lanes show the record as of the build (the publish workflow's checkout fetches every branch; a clone without the branch publishes without that list). `home_rankings_test.py` holds the parse, the count and the slot. |
| `beta/speedup_timeline.py` | The speed timeline of CIVVIS Performance, in the middle of that page (the home page's, over its videos, until 2026-11-24): five ways one game of Civilization VI gets played, as the project owner named them on 2026-11-24 (Human Player (me), CIVVIS → Firaxis computer control, Firaxis self-play, CIVVIS self-play, and Parallel games on every core of an M5 Max), the time each takes and how many times faster than by hand that is, on a line of multipliers by tenfolds that runs out to 10,000,000x (the ledger's `line_to`), a tenfold past the one goal, 1,000,000x. A reading that was worked out and not timed (`worked`) is marked as such, and a stop with `line` false is kept for the tables over the line alone. With them stand the stops nothing has played yet (the ledger's `projected`: the irreducible game at ten times CIVVIS self-play and the most an M5 Max could finish at ten times that, both guesses; a reasonable local hardware scale-up at ten times the M5 Max, theoretical; and a distributed RL fleet at up to a thousand times and more, a potential), each another stop's multiplier times the project owner's figure and never the page's number. Left of CIVVIS self-play the games play many at once and a time is amortized (the ledger's `amortized`): such an entry leads with its games per second, under a game a second as past it, and has its time per game as its second measure, which says amortized (`amortize`). The goal says what renting the rest of the way to it is estimated to cost (the ledger's newest `cloud` entry, which names who made the estimate; `rented` works it out, taking a rented machine to reach the share of its cores our own every-core run reached, and the Performance page shows it as a fourth table of sums). The page's one number is the fastest stop's multiplier. The readings are `data/performance/speedup_timeline.json`, dated and oldest first, the stop that plays on every core follows the record of `data/performance/games_per_minute.json`, and the computer control stop reads the record of `beta/control_times.py` where the clone holds the run ledger (`"benchmark": "control"`; its readings in the ledger are the fallback); nothing derived is committed. `performance_page.py` writes what this works out into the Performance page's slot as the record's `timeline`, and a page whose record has none shows no timeline. A new reading is a line in the ledger: `docs/SPEEDUP_TIMELINE.md` says how each stop is measured. It also works out that page's tables from the same readings (`worked`), and under them the benchmarks processor by processor (`processors`): the processors of `data/performance/processors.json` with PassMark's single thread and multithread scores for each, the one the benchmarks were run on as measured and every other as a calculation from the scores. And it builds that page's charts of each stop over time (`history`, with the `pace` each has kept): a stop's readings, the self-play tournament's batches, and the self-play benchmark hours of `beta/self_play_hours.py`. Tests: `beta/speedup_timeline_test.py`. |
| `beta/download.html` | `civvis.ai/download` (and `/test/download`). Links `releases/latest/download/<asset>`, so it never needs republishing when a release is cut. |
| `beta/chess.html`, `beta/chess/` | Not published: Wizard Chess is set aside since 2026-11-24 (operator: "lets set aside wizard chess right now. please remove from civvis.ai"). From 2026-11-23 it was at `civvis.ai/wizard-chess`, the last name in every page's list, on a chessboard of a button. No page lists it now, `publish.sh` copies nothing of it, and `/wizard-chess/` is a 404 in both lanes. The game stays here so it can come back: chess where a move is a command, said (hold Space), typed or pointed, and the piece makes it by itself and breaks what it takes, against Stockfish held to the Elo picked (`chess/`: its scripts, and three.js and the engine under `vendor/`). `docs/WIZARD_CHESS.md` says how it is built and why, and what putting it back takes. `beta/wizard_chess_test.py` still checks the rules (perft), the commands, the vendored bytes, and a game played in a browser, from this directory. |
| `.github/workflows/release.yml` | Builds those assets for Windows (x86-64 and ARM64), macOS (both architectures) and Linux, and publishes them as the latest release: on a `v*` tag pushed by hand, or when release-auto-daily calls it with a tag and a commit. |
| `.github/workflows/release-auto-daily.yml` | Once a day (08:30 UTC) releases the program from the commit `/` serves, as the newest vX.Y.Z with its last number raised by one, so `/download` is never more than a day behind the site (from v0.6.1 on 2026-08-07 to v0.7.0 on 2026-12-09 nobody pushed a tag, and the page handed out August's program). Builds nothing when the newest release already holds that commit; only moves forward. **Run workflow** on it is "release now"; disabling it leaves tags pushed by hand working. |
| `beta/release_auto_test.py` | Runs release-auto-daily's own pick step against a small repository (`/`'s `build.json` stood in for) and holds what it releases, under which version, and what it leaves alone; and that release.yml builds, checks and tags the commit it is handed. Run on every pull request. |
| `.github/workflows/to-test-auto-30.yml` | Builds both lanes, checks them, and deploys — half-hourly behind the gate, and on demand. Without the Cloudflare secrets it degrades to a dry run, so the schedule is safe before the account exists. |
| `.github/workflows/to-prod-manual-only.yml` | Moves the `site-stable` tag to a chosen revision, then runs to-test-auto-30. One of the two ways `/` changes. |
| `.github/workflows/to-prod-auto-6h.yml` | The other: every six hours (00:12, 06:12, 12:12, 18:12 UTC) it moves the tag to the commit `/test` is serving, then runs to-test-auto-30. On for now; disabling the workflow switches it off and leaves the rest alone. |
| `.github/workflows/site-back-manual-only.yml` | Puts the build civvis.ai had before this one back in about a minute, with `tools/site_back.py`: Cloudflare serves the older deployment again, `site-stable` names its commit, and the tag `site-held` keeps to-prod-auto-6h from promoting until somebody runs to-prod-manual-only. `dry_run` only says which build it would be. |
| `.github/workflows/safari-auto-6h.yml` | Half an hour before each promotion opens `/test` in Safari's engine on one of GitHub's Macs with `tools/safari_check.py`, and is red when an element stands in the wrong place, a script fails or the game stands still. Every other check of the pages runs in Chrome. It holds nothing up. |
| `beta/promotion_test.py` | Runs to-prod-auto-6h's own tag step against a small repository (the two lanes' `build.json` stood in for) and holds what it promotes and what it leaves alone, when the half-hourly check publishes, and that the two promotion workflows take turns. Run on every pull request. |
| `.github/workflows/site-prune-auto-daily.yml` | Once a day (09:41 UTC) deletes old Cloudflare Pages deployments with `tools/site_deployments_prune.py`. A deployment is not replaced by the next one: it stays served at its own `<id>.civvis.pages.dev` address, which the run log prints, so a page taken off the site stays public there. Publishing reads none of them (both lanes are rebuilt from git on every deploy). The newest 20 are kept for the dashboard's rollback, and the newest, the one being served and the project's latest are never deleted. Run workflow only counts unless `dry_run` is unticked; `before` also deletes everything made before a time. |
| `.github/workflows/engine-profile-auto-2h.yml` | Every two hours (at 23 past) plays two games in an engine that counts which of its code runs (`tools/engine_profile.py`) and keeps the record in the Actions cache. The compiler builds each lane's engine from the newest one: the same games in 7% less engine time, from a module 13% smaller. Nothing waits for it. A compiler that has no record yet gets its first from the publish itself (to-test-auto-30, six minutes). |
| `beta/publish.sh` | Assembles one complete lane into `beta/dist/` from a named revision and from nothing else — viewer at the root, the pages that revision has beside it, each at the address it states and filled by that revision's script, every inter-page link lane-relative and landing on something the lane has. |
| `beta/addresses_test.py` | Holds every page to the address rule (the page's name in the site list), every relative link of every page to landing on a page or the viewer, and the router's table of left addresses to the publish check's and to the pages. Run on every pull request. |
| `beta/site_theme_test.py` | Holds every published page to the shared visual foundation (`theme-color`, obsidian-slate palette tokens, atmospheric canvas, header lockup, reduced-motion rules, accessible focus rings on standalone pages) and verifies static pages stay free of external stylesheet/script fetches and heavy GPU filters. Run on every pull request. |
| `beta/publish_lanes_test.py` | Publishes lanes from a small two-commit repository with `publish.sh` as it ships (the engine build stood in for) and holds the lane rule: a lane's pages, scripts, figures and data are its own commit's, and only the serving shell is the invoking tree's. Run on every pull request. |
| `beta/verify.py` | Holds a lane to the pages its `build.json` lists (each present and answering at its address, every other page a 404 there), then opens the assembled bundle in a real browser, watches it play, and walks through the password door. |
| `beta/headless.py` | The headless Chrome every browser check opens its pages in, started and ended one way: `Chrome(name, *flags, url=…)` waits for its page, says why there is none (its exit status and the last of its stderr), and leaves no process or profile behind. |
| `beta/worker_test.py` | Calls `_worker.js` directly — the forward, the password, the headers — needing only Chrome. |
| `beta/debugger_test.py` | Drives the Sim debugger's bar and its split screen (`web/assets/app_debugger.js`, as it ships) against a toy engine: each control sends the operation it is for, the two halves of a head to head are told, run, compared, copied and kept, and Autosearch plays its lines on copies of the toy engine and then plays the one it found. Needs only Chrome; run on every pull request with the other `*_test.py` scripts here. |
| `beta/forks_test.py` | Forks an engine to parallel workers (`shim.js` and `worker.js`, as they ship) against a toy engine: a fork carries on from where its engine was, each plays its own history, and a request that names a fork reaches it. An engine stopped by an error in it is replaced by the same engine from its beginning. |
| `beta/turn_ahead_test.py` | Plays the rivals' turn ahead on a fork while the person looks at the map (`shim.js`, "the next turn, played ahead"), against the same toy engine: the turn is the fork's only where the person ends it with the very request the fork was given and has ordered nothing since. |
| `beta/serve.sh` | Serves `beta/dist/` locally the way a static host would. |
| `beta/bake_openings.mjs` | Asks the lane's own engine, at publish, for the first frame's answers of 8 worlds, and for the world each of the simulator's other pages opens on (the watched one's as its first civilization sees it), so a first visit draws one while the engine downloads, and writes each file's text again in brotli beside it, which the site sends in the file's place. It bakes where a world starts and none of its play: no turn is recorded. `publish.sh` runs it; `CIVVIS_OPENINGS` sizes the bank. |
| `beta/bake_openings_test.py` | Holds that nothing in the bake or in `shim.js` records a turn or hands one over, the other pages' worlds to the requests `shim.js` posts for them, the watched page's to the eyes it is seen through, and the brotli copies to their files' text. Needs node; no browser, no network. |
| `beta/engine_delta.mjs` | Writes, at publish, what turns each engine the site has lately served into this lane's, so a browser that holds one downloads the difference in place of the engine, and what turns it into the engine's first part, on which the world plays sooner. `publish.sh` runs it; `CIVVIS_ENGINE_DELTAS=0` leaves it out. |
| `beta/engine_delta_test.py` | Holds the differences' format (read forwards by `worker.js` itself, backwards by the publisher) and the carrying of a site's engines from build to build. Needs node; no browser, no network. |
| `beta/engine_halves.mjs` | Writes, at publish, the lane's engine a second time in five parts: a first visit's world plays once the first is in, and the others are fetched behind it, each as the difference from those before. The first is in three stages in one file, and the world is made on the first of those while the rest is on its way. (A lane of an older revision gets it in one, or four parts, or three or two of whole functions.) Which code goes first is counted on the baked worlds. `publish.sh` runs it; `CIVVIS_ENGINE_HALVES=0` leaves it out. |
| `beta/engine_halves_test.py` | Holds, on a small engine of its own, that the parts answer what the engine answers (before the others are in, while they are waited for, after, and when they cannot be had) and make the engine again byte for byte. Needs node; no browser, no network. |
| `beta/slow_line.py` | A rate-limited relay to the real site, for timing a start as a slow line sees it: the site's own server decides the order, which a browser's throttle cannot show. |
| `beta/slow_line_test.py` | Holds the relay to its rate and to being one line: two downloads at once share it. No browser, no network. |

Nothing under `web/` is edited to suit the web build, and none of `src/wasm.rs`
compiles for a native target. The whole footprint on the desktop program is two
things in `src/server.rs`: the module declaration, and `process_identity()`.

That second one is not cosmetic. **`std::process::id()` panics outright on
`wasm32-unknown-unknown`**, and `Session::state()` called it — so every single
`/state` trapped while `/runtime` answered fine, and the page died at boot
reporting a `TypeError` reading `state.map`, having assigned it the `{error: …}`
it got back. It is the sort of failure that is invisible in a compile and
one line long in a panic message, which is why the module can now report its
own panics (`civvis_last_panic`) instead of dying as `RuntimeError: unreachable`
and a list of function indices.

Since 2026-12-31 the published engine's plainest crashes, an index past the end
of a list or an empty `Option` unwrapped, have no message of their own
(`tools/engine_checks.mjs`). The page then says where the engine stopped:
`unreachable at wasm-function[15626]:0x69d118, wasm-function[16088]:…`. The
number before the colon is a line of that build's `functions.map`
(`gh run download RUN -n civvis-wasm-symbols`, the run that published it).

### What a visitor lands on

An AI-only simulation on the stock opening world: six free-for-all majors on
a Small Continents planet (operator, 2026-12-06: "change civvis.ai default to
6p continents planet map"; it was four on the Tiny Tennis Ball planet), hot at
the equator and cold at the poles, with an Ancient start, Online game speed,
and every victory condition enabled.
It is the world the desktop launchers open too, and the one that asks nothing
of somebody who has just arrived. `stock_opening_params` in `src/server.rs`
describes it. The site and every server open with no speed ceiling (unpaced; a
server opened at 2 turns/s until 2026-11-15); a cap the visitor picked by hand
(10, 5, 2 or 1 turns/s, or 2, 5 or 10 s/turn) is remembered and wins, and a Tactics
battle still opens at 2 turns/s. The lobby is right there for anyone who
wants to play a seat instead.

The lower-left build marker names the pinned revision and its commit time, then
ages the exact artifact in the browser. Source and packaging time stay visibly
distinct: rebuilding the same commit tomorrow produces a fresh build without
pretending Git history changed.

The world is **different every visit**. The engine is deterministic per seed and
imports nothing, so it cannot vary on its own — the page rolls a seed per load
and hands it over with the first request. `civvis.ai/test/?game=<n>` pins one,
which is how a world worth showing gets shared.

A first visit's world is drawn **before the engine has arrived**. The engine
is ~3.2 MB of the ~4 MB a first visit fetches, and until 2026-11-27 nothing
was drawn until it had downloaded, compiled and answered. The answers the
first frame needs (the opening `/state` and `/rules`) are fixed by the build
and the seed, so `publish.sh` has `bake_openings.mjs` ask the lane's own
engine for them for a bank of 8 seeds drawn from the build's commit, writes
each world to a file of gzip in `assets/openings/`, and writes the bank into
`shim.js` (`OPENING_BANK`). A globe's grid, 55 KB of a file's brotli, is
written as which corners its cells share, 3.5 KB, and `shim.js` works the
rest out (`globeGrid`); the bake runs that very function and leaves a grid
whole unless every number comes out as the engine's. The files are gzip the page decodes itself
(`DecompressionStream`, which reads no brotli), so any static host serves
them: the desktop app's, the publish check's. On the site a browser that
reads brotli is sent a file's text in brotli in its place
(`<name>.json.br` beside `<name>.json.gz`, written by the bake and read back
there; `BANKED` in `_worker.js`), which it decodes on the way in, and the
shim reads what arrives as gzip or as its text. Gzip sees 32 KB back and a
world's file is 2.5 MB of text, which brotli writes a quarter shorter, all
of it time before the world is drawn.
`verify.py` holds each copy to its file's text and a bank to all of them or
none, and its own server sends them as the site does, so the first visits
it makes read the bytes a visitor's browser is sent. A visit that opens on the stock world, at the
pace and hold the bank was baked at, while this browser does not yet hold the
build's engine (`civvis-engine-seen`), takes one of those seeds and draws its
world from the baked answers. The engine is still asked for its world, in the
same order, so the world it builds is the one on screen, and the next turn is
its own; it is asked for the rules only if the file does not bring them. The
gene program, which one closed panel shows, is the engine's to say. So a first visit after each publish shows one of that build's 8
worlds; once the engine is in the browser's cache, every world is new again.
A visit back draws its world as soon, since the visit before had it made: eight
seconds after a world plays, a second engine on a thread of its own is asked for
the opening of a new seed, and the answers are kept in the browser
(`makeNextWorld` in `shim.js`; Cache Storage, 3.5 MB, one world). It is drawn
once, by a page of the same build on the same settings. In a browser that has no
compiled code for the engine, the memory of the second engine with that world on
it is kept as well (19 MB, `nextEngineWakes`), and the visit's own engine goes on
from there (`woken` in `worker.js`). Any other visit's engine makes that world
too, as it does with one of the bank. A visit that finds no world, since the one
before was shorter than that, waits for its engine.

**What a start waits for, and in what order.** The engine is four fifths of
a first visit's bytes and the first frame needs none of it, so the rest is
sent first and nothing on the way waits for something it does not need.
Each of these was a mistake until 2026-12-05 (operator: "civvis appears to
stall a bit on slow internet loading the simulation ... clock sometimes runs
to 2s before the sim starts"):

- **The engine is sent last, and asked for once.** `worker.js` asks for it
  at low priority. The page used to ask for it too, with a preload at the
  top of its head, at high priority: the same as the scripts and the opening
  the first frame needs, and ahead of them, so a server that honours
  priorities sent it with them or before them. Through a 3 Mbit/s line over
  HTTP/2 (`beta/slow_line.py`), with the page itself in hand, the world was
  on screen 10.7 to 11.3 s after it at high priority, once the whole engine
  was down, and 2.6 to 2.7 s after it at low, three runs of each; over
  HTTP/3, which shares a line between equals instead of queueing them, 2.7
  to 3.2 s against 2.6. The engine arrived at 11 s either way, the line
  being one line. The preload itself is gone now: a browser holds a
  low-priority request back until the head's scripts are in, by which time
  the shim has started the engine's thread and that has asked, so with it
  and without it the world was drawn at 2.5 to 2.6 s and the engine answered
  at 11.1 to 11.2 s (three first visits of each through the same line), and
  it asked for the whole engine on every visit, the ones that no longer need
  it included. A revision from before that keeps the preload it was
  published with, at low priority.
- **The engine's thread starts with the shim.** A browser asks for a
  worker's script at its lowest priority, so `worker.js` arrived after the
  engine it exists to compile: the engine was compiled only once all of it
  was down, and the page heard nothing of the download until it was over.
  `cache_bust.py` writes `worker.js` into the published `shim.js`
  (`WORKER_SOURCE`), the shim starts its workers from that copy, and the
  engine is compiled as it streams in. `verify.py` holds the copy to the
  file beside it; `worker.js` is still published, for a shim from before
  there was a copy.
- **The shim is the first thing the server sends.** The page's head names
  the viewer's scripts in preload links, and Cloudflare reads those links and
  sends them to a browser ahead of the page itself (Early Hints), so the
  scripts are asked for 0.2 s before the page's first byte. The shim had only
  its tag, so it was asked for when the page arrived, after all thirteen, and
  a server sends equals in the order they were asked for: 34 KB of shim came
  in behind 470 KB of scripts. Through the 3 Mbit/s line, three first visits
  (2026-12-06), it was asked for at 0.33 to 0.42 s and in at 1.75 to 1.78 s,
  and only then were the baked world's file and the engine asked for at all;
  the world was drawn at 2.7 to 3.3 s. `publish.sh` now names the shim in a
  preload link of its own, first in the head, `cache_bust.py` gives it the
  tag's address so it is one request, and `verify.py` refuses a page whose
  first preload is anything else.
- **The list sent ahead of the page was the build before's.** Cloudflare
  keeps the preload list from one answer to an address and sends it ahead of
  the next answer to that address (103 Early Hints), in each of its data
  centres by itself. The scripts are named by the hash of their bytes, so
  after a deploy the list kept is the old build's until somebody has asked
  for that address through that data centre again, and that first visit
  fetched every script that had changed twice over: the old one by the list,
  ahead of everything, then the page's own. Found 2026-12-06 on a first
  visit to `/test/three-fronts` through the 3 Mbit/s line (the shim in at
  1.66 s, the world drawn at 3.5 s), and then on five more pages asked for
  once each: their lists named the build before's `app.js`,
  `app_debugger.js` and `app_setup.js`, 385 KB a browser with nothing of
  the site fetches and never runs, a second of that line. Asked for a
  second time, each list was the page's own, which is why no measurement
  that visits a page twice had shown it. A list that is the page's own buys
  the time the page's answer takes after it, 60 to 110 ms. So `_worker.js`
  replaces a page's `Link` header with one link that is the same in every
  build and asks nothing of a browser (`PAGE_LINK`), which also replaces
  what Cloudflare had kept; the preload links stay in the page, where the
  browser reads them with its first bytes. `worker_test.py` holds the
  header. To see what is sent ahead of a page:
  `curl -s --http2 -o /dev/null -D - https://civvis.ai/` prints the 103 and
  its links before the 200.
- **The first frame's icons are asked for ahead of the engine.** The unit
  flags, flag plates, yield signs and wall shields are four sheets, 137 KB,
  made in a script, which a browser asks for at low priority: the engine's.
  A server was free to send 3.3 MB of engine before them, and the first
  world stood in its stand-in signs meanwhile. `web/assets/app.js` asks for
  the four at high priority. Three first visits of each through the same
  line, alternating: in by 2.3 to 2.9 s where they had come at 2.9 to 7.7 s,
  the world and its first move no later.
- **And after the world's file, when one is on its way.** `app.js` asked
  for the four sheets as it ran, when a first visit's world's file was often
  still arriving. Over HTTP/2 a server sends what was asked for first, so
  the sheets came after it and nothing was lost. Over HTTP/3, which is how
  a browser reaches civvis.ai, it shares the line among everything asked
  for at one priority: the sheets came in beside the world's file, and the
  world waited for both. The shim
  now tells the page that a world's file is on its way
  (`CIVVIS_WORLD_FILE`), and `app.js` asks for the sheets when it is in
  (`FIRST_FRAME_SHEETS`), or after 3 s on a line so slow that it is not. A
  page with no file on its way (the engine is already here, or there is no
  shim) asks as the script runs, as before. Four first visits of each to
  the stock page over HTTP/3 through a 3 Mbit/s line, alternating
  (2026-12-06, the page itself handed over off the line in both): the world
  drawn at 1.53 to 1.72 s where it was 1.65 to 2.12 s, the first move at
  1.64 to 1.79 s where it was 2.03 to 2.23 s, and the last sheet in at 1.95
  to 2.15 s where it was 1.85 to 2.02 s. The sheets are 0.1 s later and the
  simulation starts 0.4 s sooner. `verify.py` holds a first visit's world's
  file back for half a second and refuses a build whose page asks for a
  sheet meanwhile.
- **A simulator page's own script is asked for with the others.**
  `/debugger`, `/three-fronts` and the rest run `app_debugger.js` (110 KB)
  before their first frame. The front page never runs it, so its tag is
  written by a loader at the end of the page, on those pages only, and no
  link in the head names it. A browser therefore learned of it when every
  script before it had arrived and run, and it was sent behind the picture
  sheets `app.js` had just asked for: three first visits to `/three-fronts`
  through the 3 Mbit/s line, asked for at 1.46 s and in at 2.4 s, with the
  world's own file in since 1.7 s and the world drawn at 2.6 to 2.7 s.
  `publish.sh` now gives the page the script's address
  (`<meta name="civvis-script-ahead">`) and the page's head script asks for
  it on the pages that run it (`CIVVIS_DEBUGGER_AHEAD` in
  `web/index.html`), one definition the loader reads too. Three first
  visits of each to `/three-fronts` over HTTP/2, alternating (the page
  handed over off the line in both): the world drawn at 1.85 to 1.87 s
  where it was 2.23 to 2.36 s. The loader's tag takes the head's answer by
  way of the browser's cache, the script being sent to be kept (a server
  that forbids keeping it is asked twice): one request in each of fifteen
  live first visits, three of them made as the page now makes it, with the
  script still arriving when the tag was written (the world at 1.82 to
  1.84 s). `verify.py` holds the address to the loader's (another is a
  second download) and checks on a simulator page, in a browser, that the
  script was asked for from the head.
- **The browser keeps the compiled engine.** It does so only for a module
  compiled from the network's own response. `worker.js` counts the
  download's bytes on a second reading of that response (`clone()`); from
  2026-11-27 it had counted them on a stream of its own in between, so every
  visit compiled all 15 MB again. `engine_download_test.py` holds the
  compiler to the response.
- **A returning visit downloads what changed in the engine, not the
  engine.** The engine changes with nearly every build and its address
  changes with it, so a browser that held one build's engine downloaded the
  next build's whole: 3.3 MB for a file that is the one it holds with a few
  functions changed and the numbers of the rest moved along.
  `engine_delta.mjs` writes, at publish, what turns each engine the site has
  lately served into the lane's own (`assets/engine-deltas/`; in brotli on
  2026-12-23, 0.38 MB from one build to the next and 1.6 to 1.7 MB across a
  change to nearly every function, where the engine is 4.0 MB; one over half
  of the engine is left out), and
  the table of them into `shim.js` (`ENGINE_DELTAS`). The shim knows which
  engine the browser holds (`civvis-engine-seen`, the address noted when one
  last arrived whole) and tells the engine's thread before its first
  request; `worker.js` reads that engine out of the browser's cache (never
  the network), fetches the difference, applies it, and runs the result only
  if its SHA-256 is the one in this build's engine address. In Chrome on the
  machine these were measured on: 9 ms to read the old engine back, 17 ms to
  apply, 10 ms to check. Anything short of that (the old engine gone from
  the cache, the difference not there, a result that is not this build's)
  and the whole engine is downloaded as before. The world is drawn from a
  baked opening meanwhile, as on a first visit. Afterwards the whole engine
  is fetched once the page is idle, at the browser's lowest priority, so the
  visit after finds it in the cache with its compiled code; until it has,
  a visit patches again from files it already has. The publisher learns the
  older engines from the site alone: they lie beside the differences
  (`<engine>.engine.gz`, 6 MB, which no browser asks for), the last twelve of
  the front page, three days, and the last four of the test lane. A build has
  the whole differences from the newest of them, within 8 MB. An engine's file
  is the same in every build, so it is uploaded once. One that cannot be read
  back is out of that past for
  good, so it is a warning on the run. `engine_delta_test.py` holds the format
  and the carrying from build to build; `engine_download_test.py` the
  browser's half; `verify.py` that the table, the files and the index agree.
- **A visit back after an update plays on a difference to the first part.**
  A whole difference is as much to wait for as the first part below: 2.0 MB
  of either from one build of the front page to the next (2026-12-31). So
  each older engine has three more differences beside its own: what turns it
  into this build's first part (`<engine>.first.bin.gz`, 0.7 MB), what turns
  those two into the second (`<engine>.second.bin.gz`, 0.4 MB), and into an
  engine with all the rest that goes on from there (`<engine>.third.bin.gz`,
  1.4 MB). The shim's table of them is
  `ENGINE_STARTS`, and the engine's thread is given them as `start` beside
  the parts. It runs none unless its SHA-256 is the one in the table; if
  the old engine is gone from the cache or a difference is not there, the
  visit goes on as a first one. The whole engine is fetched afterwards, as
  above. A page that opens on no baked world takes the whole difference.
- **So does a visit back after days.** An engine too old for a whole
  difference has the one to the first part alone (`ENGINE_FIRSTS`; 0.9 to
  1.1 MB, where the first part is 1.7), and the visit goes on with the parts
  below. It then lacks nothing of those but the first, which is fetched once
  the page is idle in place of the whole engine.
- **A first visit plays on the first of the engine's five parts.** Its world
  was drawn in a second or two and then stood still until all of the engine
  was in, and of its code a world's first ten turns run little more than a
  fifth. `engine_halves.mjs` writes the engine a second time
  (`assets/engine-halves/`); `civvis.wasm` stays what it was. The first part
  is the engine with everything left out that no opening runs in those turns.
  Its file has three stages, one after the other, and `worker.js` reads it as
  it comes: when 0.8 MB of 1.8 are in it makes the world, at 1.4 the world
  takes its first turns, and nothing on the page starts before that. On those
  two only what an opening's page asks by itself is asked (`OPENS`); a press,
  or another page of the site, waits for the third, which is all of the part.
  The second is an engine on the memory of the first, with what the openings
  run by turn 30, and the game goes over to it, unless the third is as good
  as in: that one has whole functions, and the game stays on it for good. The
  fourth takes a baked world from turn 50 to turn 100 and the fifth has the
  rest. Each after the first is
  sent as the difference from those before it. The world plays from the
  moment the first is in, and `worker.js` puts the others in as they come. In
  Chromium, which compiles a function when it is first called, and on a computer
  that runs more than two threads, the parts are brought and compiled by a thread
  of their own, and another calls the functions a turn wants once, on an empty
  memory, so that the game does not stand still while they are compiled ("code
  made aside", `worker.js`). A
  watched world does not run ahead of them: the turns it can still take are
  spread over the time the next stage or part needs. Should something left out be
  wanted sooner (another map, a press on something no opening uses), the
  engine stops where it would be and nothing is answered: the request waits
  for the rest, and a new engine is asked everything again, which comes to the
  same place. If a
  part cannot be had, the whole engine is fetched in its place. A browser that
  has all the parts has the engine (`civvis-engine-parts`), and the next build
  comes to it as a difference like any other. Its next visit to the same build
  joins them to the whole engine again (`joined`, in Chromium), and has that
  fetched once the page is idle, as after a difference: the browser keeps
  compiled code only for a file it was sent, and from the third visit on it is
  there. Safari passes what a worker fetches through the page's own thread,
  which is drawing a map just then. So there the page reads the parts before it
  draws, or the whole engine, or the older one, and hands them to the worker,
  which joins them too (`ENGINE_FILES` in `shim.js`, `handed` in `worker.js`).
  It knows no `prefetch` either: after an update the page fetches the next
  visit's engine itself. Only a visit that opens on a
  baked world starts so, and not CIVVIS: Moneyball, which copies its engine
  before it shows a figure. `engine_halves_test.py` holds the parts,
  `shim_test.py` the page's half, `verify.py` the files.
- **A download that had to be retried is kept.** A second try for the engine
  went round the browser's cache both ways (`no-store`), so what it brought
  back was not in the cache, while the shim noted the engine as held the
  moment it answered: the next visit drew no baked opening and downloaded
  the whole engine again behind a curtain. A second try now replaces the
  cache's copy (`reload`), and the engine is noted as held when `worker.js`
  says the whole of it arrived by its address.
- **No answer waits for `build.json`.** It is the one file of the page that
  is never kept, so it is a round trip on every visit, and every engine
  answer used to wait for it, the first frame's among them. The shim now
  attaches the build's size and hour to the answers made after the manifest
  has arrived, and the build marker fills in then.
- **A page is shown no turn its own engine has not played, and the engine
  is asked for at once.** From 2026-12-06 to 2026-12-09 the build also
  recorded each baked world's first 32 turns, and the shim handed them to
  the page in the engine's place while the engine came down, under a note
  that read "First turns from a recording". The operator had it out
  (2026-12-09: "we don't want a recording. we want the simulation to start
  immediately and be blazingly fast, but nothing from a precomputed
  recording"). `bake_openings.mjs` bakes where a world starts and nothing
  of its play, the shim has no reader of a recorded frame, and the baked
  world stands still under the note of the engine's download until the
  engine answers; the first turn the page is shown is the first the engine
  plays. The recording had also stood in front of the engine: so that its
  bytes had the line first, a first visit's engine was not asked for until
  they were in (as long as 4 s after the world's file, 12 s into the
  visit). The engine's thread is now asked for the engine as the shim
  runs, behind nothing, still at low priority so that a server which
  honours priorities sends the first frame's few files ahead of its
  megabytes. Four first visits each way to the live front page on a fast
  line, the two shims alternating (2026-12-09): the engine answering at
  1.6 to 2.0 s where it had answered at 1.6 to 2.8 s, and its first turn
  on screen 0.1 to 0.2 s later; the world itself no later. `verify.py`
  holds every build to it: a lane whose bank names a recording, or whose
  folder holds one, is refused, and a first visit made with the engine
  held back has to stand still (no turn handed to the page, no recording
  asked for, the stopwatch at zero, the globe held, the note up and saying
  only that the engine is loading), and then be played on by the engine
  from the world that was drawn. `shim_test.py` holds the page's half: the
  engine asked for before the world's file is in, the watching loop's
  request waiting for it, and a bank that still names a recording read
  for its world alone.
- **The simulator's other pages draw their world ahead of the engine too.**
  `/debugger`, `/doctor-strange`, `/edge-of-tomorrow`, `/moneyball`,
  `/three-fronts` and `/at-worlds-end` open on worlds of their own, made by
  one `/new` request the shim posts before anything else, and every other
  request waited for its answer: a curtain for as long as the engine took,
  11.3 s for Doctor Strange through 3 Mbit/s. The world such a request
  makes is as fixed by the build and the seed as the stock one, so
  `bake_openings.mjs` reads each page's request out of the lane's own
  `shim.js` (`modeWorld`, between its markers), asks the engine for it, and
  bakes one world a request (about 100 KB for a played page, whose seat sees
  little of the map at turn 1; `OPENING_BANK.modes`). A page whose link
  names nothing of its own posts exactly that request, draws the baked
  world, and sends its other requests on without waiting: the engine hears
  them in the order they were posted, the world first. The page is then as
  it would be with an engine that has not answered yet: the map, the tables
  and the note of the download are up, and a played page keeps its controls
  shut until the engine says whose turn it is. With `?opening=check` the
  engine's own answer for the opening is held, whole, against the world that
  was drawn (`window.__civvisBeta.opening`; a visit leaves it packed), and
  `verify.py` opens one such page so with the engine held back and fails
  the build if they differ. A link that names its own players, map or seed
  has a world no build baked and waits for the engine, as before.
- **Three Fronts' world is baked as its first civilization sees it.** It
  is the one page of these that is watched, every civilization playing
  itself, and it watches its world as its first civilization sees it: it
  asked the engine for that view (`POST /view`) once its first frame was
  in, so a world baked from above was not the world it shows. `shim.js`
  says which pages watch so (`modeEyes`, beside `modeWorld`),
  `bake_openings.mjs` tells both of its engines whose eyes straight after
  the request that makes the world (the first major civilization, as the
  page picks it), and the shim tells the visitor's engine in the same
  place, before any read of the page's reaches it
  (`OPENING_BANK.modes.fronts.view`). The page finds the view it would
  have asked for already taken and asks for none (the world 157 KB, 118 KB
  as sent). Like the stock world it stands still until its engine plays
  it. `verify.py` opens the page with the engine held back, as it does a
  first visit: the world drawn is held whole against what the engine then
  makes, which is what says the engine was told. A browser that holds the
  engine draws nothing from the bank, and its page asks for the view
  itself, as before.
- **Live time starts when the world is being played.** A baked world is a
  picture until a turn is played on it. The stopwatch ran from the picture,
  and had counted 7.0 s on a 3 Mbit/s line before the first turn. The shim
  says the engine is awaited (`CIVVIS_ENGINE_AWAITED`) and when the world
  is being played (`civvis-engine-ready`: the engine has answered), and
  `web/assets/app_clock.js` holds the clock at zero until then.
- **The engine's loading is said at the centre of the screen, and the world
  holds still for it.** The note of the download was a line of small type
  at the foot of the window, and on the curtain the tail of its smallest
  line; the world behind it turned all the while, and read as a game that
  had started and stalled. The note is now a card at the centre of the
  screen in large type (`#civvis-engine-note`: the words and a bar of how
  much of the engine has arrived), and the curtain carries the same words
  and bar on a line of their own. The shim says the engine is loading
  (`CIVVIS_ENGINE_LOADING`, raised with the baked world and lowered when
  the engine answers), and `spinRunning` in `web/assets/app.js` keeps the
  world from turning in between. On a
  first visit of the lane's own build with the engine sent over eight
  seconds (2026-12-06): the world on screen at 1.2 s and facing one way in
  all 88 samples until the engine answered at 10.8 s, the note up from
  2.0 s reading 0% to 98% and gone in the sample the engine answered; the
  world turning in every sample after. The same visit before: turning from
  its first frame (a sixth of the way round by the engine's answer), the
  note 326 px below the centre of an 813 px window, 33 px tall.

The whole of it on civvis.ai, a first visit through a 3 Mbit/s line over
HTTP/2 with the page on the line too, three runs before and three after
(2026-12-05): the world on screen at 4.6 to 4.9 s before and 2.8 to 3.5 s
after; live time reading 7.1 to 7.8 s at the first move before and 0.21 to
0.24 s after; the engine answering at 11.6 s before and 11.7 to 11.8 s
after. On a fast line the first visit's live time read 1.85 s at the first
move before and 0.25 s after.

What is left on a slow line is the engine's own size, for a browser that
holds no engine of the site at all: 4.0 MB of brotli is about 11 s at
3 Mbit/s, during which that first visit's world stands still under the
note of how much of the engine has arrived: nothing plays a world but its
engine. A browser that holds one of the last builds' engines takes
a difference in its place, 1 to 5 s of the same line. The simulator's
other pages draw their world and wait for the engine the same way; a
played page waits for it before it takes a move (below).
Time a start through `beta/slow_line.py`, a rate-limited
relay to the real site: a browser's own throttle meters each request after
the server has sent it, and so shows nothing of the order things are sent
in. The real line has to be the faster of the two while it runs: on the
afternoon of these numbers it fell to 0.3 Mbit/s for minutes at a time, and
a run it slowed during is a run of the real line.

**A slow computer gets a lean page.** The viewer leaves out what a slow
graphics processor pays for on every frame and a reader barely sees: the
blur behind each panel (`html.lean-fx` in
`web/index.html`), and on such a page the minimap follows a turning world
once a second instead of four times and a unit's flag is stamped from a
picture of it instead of drawn in four parts. The page's head script decides before
anything is drawn (a computer that reports 4 GB of memory or less, a system
that asks for less transparency, or a visit within a week of this browser
measuring the page as slow), and `web/assets/app_setup.js` measures: two
3 s stretches running with half of their frames later than 25 ms, or four with
a fifth of them (Doctor Strange and the worlds in its boxes are not measured).
`?fx=full` keeps the full page on any computer and `?fx=lean` gives the lean one;
Display Settings, Performance options, says which it is and why. On the
4 GB laptop it was measured on (2026-12-05) the exhibition went from 6-10
frames a second to 16-21, and its first world from 12-15 s to under 8:
`docs/VIEWER_SMOOTHNESS.md`, "A slow computer". The home page keeps to the
same kind of computer in its own way: a video tile that leaves the screen
takes its picture back (`landing.html`). Tests: `beta/lean_page_test.py`,
`beta/home_videos_test.py`.

**A page shows its header and introduction at once, and the rest in one go.**
Ten pages show their parts from scripts at the foot of the page, and not in
the order the parts stand in. A slow computer painted between two of them and
the reader watched a table appear and then be pushed a screen down. What is
under the introduction is laid out and not seen until the last script has run
(`.reading`, in each page's head; `opacity`, let go on the introduction and
`<main>`, so that showing the parts does not restyle all that is in them), and
the first paint waits for the introduction and no longer (`<link rel="expect"
href="#intro-read" blocking="render">`; a browser that does not know the link
paints as it comes, and still nothing seen can move). The scroll bar's room is
kept from that first paint (`scrollbar-gutter`), or its coming would push the
header aside. A script that shows a part goes in the page, not in a file of
its own. `docs/VIEWER_SMOOTHNESS.md`, "A page that jumped while it loaded";
`beta/page_jump_test.py`.

Settings travel the same way. A URL can make the lobby's choices before the
page loads — `?players=12&map=pangaea&victories=domination` opens on that
world instead of the stock exhibition, and every world after it stays on
those settings. `shim.js` reads the parameters and posts the one `/new`
request the setup screen would have; the vocabulary is the lobby's own ids:
`players`, `map`, `shape`, `poles`, `start_position`, `world_age`, `disasters` (0 to 4),
`barbarians` (`on` or `off`), `speed`, `era`, `turns`,
`victories` (a comma-separated list of tracks), `arena` (a battlefield's
dimensions, `20x20`), and `mode` (`play` seats the visitor in the first
chair for a single-player game; `watch` leaves the world to its AIs, which
is also the stock setting). A value the engine does not recognise leaves the
stock setting standing, so a mistyped link still opens on a world. The home
page's four game quadrants and its battle picker are exactly these links:
`/debugger` is Play Civ, `/` is Watch Civ, and a picked battle travels as
`/?map=<battle>&players=2` with `&mode=play` when it is to be played.

The simulator's own pages are the viewer at addresses of their own since
2026-11-26 (operator: "maybe change the url for this to be of the form:
civvis.ai/edge-of-tomorrow. the others can be civvis.ai/debugger and
civvis.ai/doctor-strange. adopt this notatin please going forwad"):
`/debugger` (AI Debugger, once `/?mode=play`), `/doctor-strange` (once
`/?mode=strange`) and `/edge-of-tomorrow` (once `/?mode=tomorrow`), and
`/test/...` in the head lane. `beta/_worker.js` serves the lane's viewer at
each (`SIMULATOR_PAGES`), with no slash on the end so that the viewer's
lane-relative paths are the lane's; the page reads which one it is off the
address (`CIVVIS_PAGE_MODE`, set by `web/index.html`'s head script and read
the same way by `beta/shim.js`). An old `?mode=` link forwards to the new
address in a lane that has it, and a lane built before (its `build.json` has
no `simulator_pages`) forwards the new address to the old. A new page of the
simulator gets an address of this form, not a `?mode=`.

Five of them are games, and the site list keeps three of those at the foot of
its folder, Other, under the caption Thought exercises (operator, 2026-12-25:
"lets change charts/ to Other and lets move thought exercises to the bottom of
other"): CIVVIS: Edge of Tomorrow, Doctor Strange's CIVVIS and CIVVIS:
Moneyball, in that order (operator, 2026-11-28: "the order in the minigames
should be edge ..., doc...., moneyball..."). From that day until 2026-12-25
they had a folder of their own, Thought exercises/, the last name in the list.
The list starts with Steam Mod: CIVVIS AI fix, CIVVIS, AI
Debugger, Home, Other, on the pages and in the simulator, whose folder drops
the same names down (operator: "first lets have battle civvis... then civvis,
then ai debugger, then home, then other"); Civ 6, a link to the game on Steam,
came off it that day ("lets remove civ 6 link too"). The folder is
the list's, not the site's: each game
keeps the address it has above. The other two games, CIVVIS: Three Fronts and
CIVVIS: At World's End, stood under it too until 2026-12-13 (operator:
"remove three fronts and at worlds end from the thought exercises"). They
came off every list, the pages' and the simulator's own, and nothing links
them; each still opens at its address, where the simulator's list rings no
name, because the page on screen is not one it names.

`/doctor-strange` is Doctor Strange's CIVVIS, listed just above AI Debugger from
2026-11-23 (operator: "lest move dr strange civ 6 above ai debugger") and
among the thought exercises since 2026-11-28: the
played game of `mode=play` with its two timelines drawn as a
tree up the middle of the window and the two worlds under it
(`docs/SIM_DEBUGGER.md`). It opens on four civilizations on a flat Pangaea
(operator, 2026-11-25: "lets use 4p pangaea maps for doctor strange's civ 6").

`/moneyball` is CIVVIS: Moneyball, since 2026-11-27 (operator: "add
CIVVIS: Moneyball. This is a minigame where a user only looks at the stats
and tries to play the best game"), listed right below Charts/ on
2026-11-28 ("please place moneyball right below charts") and under
the thought exercises since later that day: the seat is played by the player strategy the person picks off a
board of their futures, a stretch of turns at a time, on Doctor Strange's
four-civilization Pangaea (`docs/SIM_DEBUGGER.md`, "CIVVIS: Moneyball").

`/three-fronts` is CIVVIS: Three Fronts, since 2026-12-02 (operator: "civ
mode where we watch one civ in 4p tetrahedron or whatever. game
commentary on the 3 separate battles, and any news between the others of a
battle"), under Thought exercises/ until 2026-12-13 and on no list since:
a watched game of four,
followed from one civilization, with a card for each of its three rivals,
the shape of the fighting (3 v 1, 2 v 2, 1 v 1 v 1 v 1) and the wire for
every other war (`docs/SIM_DEBUGGER.md`, "CIVVIS: Three Fronts").

`/at-worlds-end` is CIVVIS: At World's End, since 2026-12-03 (operator:
"add a minigame - CIVVIS: At World's End that plays a 4P game on a Mobius
strip. small continents / islands type map where players sail around"),
the last game under Thought exercises/ until 2026-12-13 and on no list
since: a game of four played from the first seat
on the Möbius Strip world, a band with ground of its own on both sides, with
a log of who has been seen going round to the other side
(`docs/SIM_DEBUGGER.md`, "CIVVIS: At World's End").

`/edge-of-tomorrow` is Edge of Tomorrow, the first of the thought exercises
since 2026-11-28, listed just above AI Debugger from
2026-11-26 (operator: "lets move civvis: edge of tomorrow above civvis ai
debugger in the ordering") and between AI Debugger and Civ 6
from 2026-11-25 (operator: "above civ 6 and below ai debugger add: Edge of
Tomorrow. This should be civ 6 with a jump back (like the concept from the
movie)"): the played game of `mode=play` on the Civilization VI screen, with
a jump back to the turn woken on, by hand or whenever the game is lost, and
the loops counted (`docs/SIM_DEBUGGER.md`). It opens on a Duel: the visitor and one
Civ AI on a flat Continents world, the size two seats make (operator,
2026-11-25: "2p Duel maps for edge of tomorrow ... Goal of Edge of Tomorrow is
to try to 1v1 beat an AI given a back button (which effectively reveals the
map)"). For both, a link's own `players`, `map` or `shape` still wins
(`MODE_WORLDS` in `shim.js`).

### One property worth knowing

On a socket, a spectated turn is played by a stepper thread and *delivered* to
viewers, and a great deal of machinery exists to stop a turn being simulated
before every viewer has painted the last one.

In the browser there is no stepper. A request that names the frame the page
holds **is** the step, and the viewer only issues that request after `render()`
has finished.

Left at that, a watched turn costs the engine's time plus the page's, each idle
while the other works, and in the opening turns the two are about the same
size. So at Lightning `shim.js` asks for the next frame itself, the moment it
hands the page the one before: the page's own next request, made early, so the
engine plays while the page paints. It is one frame and never two — a second is
not asked for until the page has taken the first — so the engine is never more
than one frame past the glass, and frames reach the page one at a time, in
order. The frame-per-turn contract still holds by construction rather than by
enforcement. The read-ahead is only a guess at a request: anything that changes
the world or what a state says about it (a pause, a pace, a seat to watch as, a
new game) drops it, and the engine answers what the page actually asks.
`shim_test.py` holds it to all of that against a scripted engine, and `?ahead=0`
turns it off for a side-by-side measurement.

The same file sends the viewer's opening pace and between-game hold ahead of
the page's first read, so the first state already agrees with the viewer and
nothing is posted, parsed and drawn again on the first frame; `shim_test.py`
pins those values to the viewer's own.

## Publishing

Every half hour, `to-test-auto-30` compares the published revisions with
`main`, the game ledger and the `site-stable` tag. It skips a run if all
three are current. A pending promotion or a change under `web/` or `beta/`
goes out on the next check. For other changes, including fresh game results,
the first check at least two hours after the last test build starts a new
build. This groups routine updates to save runner time. An unreadable build
time or directory comparison lets a pending update through. Manual runs
and promotion jobs skip the wait.

GitHub Actions builds both versions and checks that each plays. Wrangler
sends the finished site to Pages using
[Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/).
Cloudflare lists a [monthly build allowance](https://developers.cloudflare.com/pages/platform/limits/#builds).
Counting successful GitHub publish jobs cannot measure the remaining
allowance. The old calculation blocked scheduled test updates after 489
publishes in December 2026.

For a read-only check of recent deployments, run `site-prune-auto-daily`
with **dry_run** checked. The log counts how many retained deployments
show a Cloudflare build that started, an idle build stage, or insufficient
information. That sample excludes earlier deletions and other projects on
the account.

**Promoting** by hand: when `main` is in a state worth being the
front page: **Actions → to-prod-manual-only → Run workflow**, ref = the sha you have
been watching on `/test` (or `main`). It moves the tag and runs the same
publish job the schedule runs — one code path, no drift. The gates prove a
build is not broken; whether a whole game is worth watching is the judgement
being exercised here, usually after simply watching `/test` for a while.

**Promoting on a clock** (since 2026-11-23, for now): **to-prod-auto-6h** does
the same thing every six hours with the commit `/test` is serving, so nothing
reaches `/` that was never on `/test`. It only moves forward: it leaves the
tag alone when `/` already serves that commit, when `/test` does not contain
what `/` serves or the commit somebody last put the tag on, when `/test`
serves something that is not on `main`, and when it cannot read either lane.
If its deploy fails it puts the tag back on the commit `/` is serving, so a
commit that cannot be deployed never holds both lanes; if its deploy is
cancelled the tag stays, and the next scheduled run publishes it. Up to
four scheduled promotions run each day. **Run workflow** on it is "test to
prod now". To stop it: **Actions → to-prod-auto-6h → Disable workflow** (or `gh workflow disable
to-prod-auto-6h.yml`); manual promotion and the `/test` schedule carry on.

By hand, the equivalent of one scheduled run:

```bash
./beta/publish.sh --commit <stable-sha> --out lane-stable
./beta/publish.sh --commit <head-sha>   --out lane-test
cp -R lane-stable site                    # each lane is a whole, relative-
cp -R lane-test site/test                 # pathed site; it mounts anywhere
rm -f site/test/{_worker.js,404.html,_routes.json,_redirects,_headers}   # the shell stays at the root
./beta/worker_test.py                     # prove the routing behaves
./beta/verify.py --dist site --mount root
./beta/verify.py --dist site --mount test --no-gate
npx wrangler pages deploy site --project-name civvis
```

`worker_test.py` exists because `_worker.js` is the only part of the site a
static server never runs, so opening the bundle in a browser proves nothing
about it — and it is the part holding both the password and the domain's
whole purpose. `verify.py`'s `check_gate` covers the same ground against the
real runtime, but it needs `npx wrangler` and therefore Node; a machine
without Node skipped the check entirely and said so in one line nobody reads.
`worker_test.py` needs only Chrome: it imports the module and calls it, with
`env.ASSETS` stubbed to report which file *would* have been served. The one
place a browser is not the Workers runtime — `Cookie` and `Set-Cookie` are
forbidden header names on the web and get dropped — is handled in the harness,
and documented there.

Measured on this Mac, the published engine answers `/runtime` (which builds the
world) in about 120 ms, a whole `/state` document in about 95 ms, and a turn in
about 126 ms — four or five turns a second in a browser tab.

`publish.sh` refuses to assemble a page whose asset rewrites no longer match
the viewer, so a restructured `web/index.html` fails the build instead of
publishing a page with missing sprites. The check is *"no root-absolute
reference survives"* rather than *"exactly N were rewritten"*: an exact count
failed the build every time somebody drew a new atlas, which is ordinary work
and says nothing about whether the rewrite still works.

## Weight

A hosted build has to stay something a person can be handed over an ordinary
connection, and both halves of it grow every week. `publish.sh` therefore fails
above **33 MiB assembled** (`BUNDLE_BUDGET_BYTES` to move it deliberately), and
prints where the build sits against that. From 97% of it the publish run
carries a warning.

It was 25 MiB until 2026-12-14, when the head lane reached 26.7 MB and nothing
published for twelve hours, and 27 MiB for the day after that: a raise sized
for a week of the engine's growth as it had been (about 160 KB a day), which
two days of the growth as it now is would have used up. Between 12-13 and
12-15 the engine took about a megabyte a day, some 5 KB for each commit
merged at about 190 commits a day, and 83% of that is the engine's own new
code, not a thing to find and take out.

So the number was put where the one wall stood. **Cloudflare Pages takes no
file over 25 MiB, and the engine is one file.** With the 9.1 MB of everything
else, 33 MiB of bundle is an engine of 24.3 MiB. `publish.sh` checks the wall
by itself as well: it fails a lane with any file over 25 MiB that has to be
uploaded, in words that say so, and the run carries a warning from 80% of
it. On 2026-12-15 the engine was 17.9 MB, 68% of the wall, and at that pace
would have reached it between 12-22 and 12-25.

The engine is served the other way since 2026-12-15, and the wall no longer
stands before it. Beside the engine a lane carries `civvis.wasm.br` (3.8 MB
that day), which every browser was already sent, and `civvis.wasm.gz`
(5.9 MB), which `_worker.js` sends to everything else, said to be gzip. A
deployment that holds those two and not the engine itself answers every
request for the engine, and one that holds all three answers from the two as
well: the Worker never asks a deployment that has the gzip copy for the file
(`worker_test.py`, "the engine is served from whatever the deployment holds
of it").

For its first hours it did ask: for the file first, and for the gzip copy on
a 404. The 404 did not come. Cloudflare Pages goes on answering an address
it has served a file at with that file, for up to a week after a deployment
drops it, with a 200 and nothing that says so. On the first deployment
without the `/test` engine a request at `/test/civvis.wasm` that read neither
brotli nor gzip was sent an earlier deployment's engine (18,121,334 bytes
where the lane's was 18,204,805). Browsers read brotli and were sent the
right engine throughout, and so was the same address with a query it had not
been asked with. So what a deployment holds is asked only of what every
deployment holds, and a file that may be left out is never asked for.

That fault was found by hand, by asking the one address that had not been
asked. Everything a publish checks before it uploads, it checks on its own
disk; what a visitor is sent is decided after that, by what was uploaded, by
the Worker and by Cloudflare in front of both. So the publish now asks the
site as its last step (`live_check.py`): once the site shows the builds the
run made, each lane's engine is requested at the address its page asks for
it at and at the plain one, reading brotli, gzip and neither, and each
answer has to be the engine that was built, said to be WebAssembly. An
answer that is not fails the run by name, after the deploy, which is how it
is said (`start` and `ship` repeat a failed publish with the step it stopped
at). Whatever the script could not learn is a warning and passes: a site
that does not show the run's builds, a request that kept failing, a fault
of its own. Run against the site of that morning it names the request and
both engines in nine seconds; against the mended site it confirms all
eight.

Its first run inside a publish found the next one. Six seconds after the
deploy, with both lanes showing the new build, the head lane's engine at its
new address was the engine of the deployment before, and twenty seconds
later it was the one the address names: for some seconds after a deploy the
deployment before goes on answering some requests (two seconds of them, in
one deploy watched from one place). The Worker told a browser to keep any
answer at a versioned address for a year, so a visit in those seconds kept
the older file under the newer address, and so did Cloudflare, which keeps
such an answer for a script or a picture at its edge and sends it to
whoever asks next. A page left open across a deploy does the same the
other way round, asking the new deployment for the versions it was built
with. So each lane says what it holds: `publish.sh` ends by writing
`versions.json` (`held_versions.py`), the sha256 of every file a versioned
address can name, and the Worker says "for a year" only of an answer whose
version is the one asked for. A file the lane holds at another version is
sent with `no-store`, for that visit alone. A lane that lists nothing has
none of its files kept for a year, each answered as an address with no
version is: slower for a visitor who comes back, and no worse than before.
So the list is not something a publish fails for. Where it cannot be
written the lane gets an empty one, since a lane with no file there would
be read the one Pages kept of the lane before.

The engines are two of some fifty files a visit asks for by version, and
the check of the live site now asks for the rest as well: every address a
page or script of a lane names by the version the lane holds (the same
`versions.json`, read from the tree that was uploaded), as a browser asks,
reading brotli (a file that is gzip already, as it is). Each answer has to
be the bytes its version names. Bytes
that are not, at two askings twenty seconds apart, fail the run by name, as
a wrong engine does; and where such an answer was also told to be kept for
a year, the line says a cache holds it. The right bytes told anything less
than a year are a warning, since that is a slower visit and not a wrong
one. Last, each lane is asked for its `shim.js` by a version it does not
hold, made of the run's own stamp: an answer told to be kept for a year
fails the run, because that is the rule above not in force on the site
itself, whatever the Worker's tests say of the Worker.

Read off the site the evening the rule went live: the version asked for is
told a year and kept at Cloudflare's edge; a version not held arrives as
`no-store`, untouched, and the edge keeps none of it. One answer was still
kept that should not be. "No such file" at a script's address left the
Worker as `max-age=0` and reached the browser as four hours, because
Cloudflare lifts a lower `max-age` to the zone's own on a script, a picture
or a `.gz`, whatever the status. In the seconds after a deploy that is the
deployment before saying it has not got a file that is new, and a browser
going four hours without it. The Worker now says `no-store` of a 404 at
any address a build's file can have.

The pages are packed ahead too. Cloudflare packs a page as it passes, at
brotli's quality 4: 629 KB for the eleven pages of 2026-12-23, where the
slowest setting makes 508 KB. `publish.sh` writes each page's copy at that
setting and says so in `build.json` (`page_copies`), and the Worker sends the
copy with `no-transform`, which Cloudflare documents as leaving the packing
alone. A copy sent without that, on 2026-11-18, was packed again at quality 4.
The check of the live site asks for every such page and warns of one that
arrives larger than its copy, or that is not the page that was uploaded.

`upload_tree.py` is what leaves the engine out. The publish runs it on the
assembled site after the checks and before the upload. It takes the engine
out of `/test` every time, so that serving from copies is how a lane is
served every day and not something first tried on the day it is needed, and
out of any lane whose engine is over the limit. It does so only when the
tree's Worker serves copies and both copies decode to that engine, and it
fails the run, by name, on any file left that Pages would refuse. The kept
site (the `civvis-site` artifact of a publish run) still has both engines.

What the wall now stands before is the larger copy. At a third of the
engine's size that is some two months of a megabyte a day away, and the
budget above is reached long before: about 12-21 at that pace.

The note beside the number in `publish.sh` has the measurements, where
weight is known to be, and why the count itself (bytes on disk, not the 4.8 MB
a visitor is sent) is still the question to settle.
`tools/test_bundle_budget.py` holds every place that states the number to the
same one.

Measured on `7e681b6`, which is why two things happen at publication:

| | before | after |
| --- | --- | --- |
| engine, `wasm-opt -O3` | 9,972,139 | 8,084,494 |
| atlases, lossless WebP | 12,464,506 | 8,869,674 |
| **bundle** | **24,228,282** | **18,745,813** — 71% of budget |

- **`wasm-opt -O3`** takes a fifth off the module. `-Oz` was measured against
  it and is worth 0.3% more — 8,061,627 bytes — for a module that simulates
  whole games, so `-O3` stays. Over the wire brotli makes both about 1.74 MB,
  so this is mostly about the disk figure and the budget.
- **Lossless WebP** is pixel-identical to the PNG it replaces, and the atlases
  were the heaviest thing in the bundle — heavier than the engine. It happens
  to the *copy*: `web/assets` stays PNG, which is what the desktop build serves
  and what anyone editing the art works on. Needs Pillow; without it the
  atlases publish as PNG and the only cost is the budget.

Both steps are optional and both are the first thing to reach for when the
budget bites. After them the bundle is dominated by art, so the next real lever
is the atlases themselves rather than anything this directory does.

**A revision is promotable when all of these hold** (the schedule enforces
1–5 for the test lane on its own; promotion adds the sixth):

1. It is on `origin/main` and its CI run is green.
2. `cargo test --profile ci` passes at that revision.
3. `./beta/publish.sh --commit <sha>` completes, inside the size budget.
4. `./beta/worker_test.py` reports `the site routes correctly`.
5. `./beta/verify.py` reports `this build plays` — in both lanes.
6. A whole game is worth watching — the checks above prove it runs, not that
   it is good. Watching it play on `/test` for a while is the honest test,
   and is exactly what the test lane is for.

Each lane's `build.json` records its commit and build time, so anything on
civvis.ai can always be traced back to a revision — `/build.json` for the
front page, `/test/build.json` for the head lane.

## One-time setup

### 1. The host

Cloudflare Pages, on the free plan. It is chosen over the alternatives because
it is the only free host that can run the site's routing **on the server** —
`_worker.js` is not shipped to the browser — and because it serves the module
brotli-compressed at roughly a fifth of its size.

No machine needs wrangler or Node. The whole host-side setup is two repository
secrets under **Settings → Secrets and variables → Actions**:

| Secret | Where it comes from |
| --- | --- |
| `CLOUDFLARE_API_TOKEN` | Cloudflare dashboard → My Profile → API Tokens → Create Token → **Create Custom Token**: one permission, `Account → Cloudflare Pages → Edit`, scoped to the account. (The "Edit Cloudflare Workers" template is the commonly suggested shortcut, but Pages deploys need the Pages permission, not the Workers one.) |
| `CLOUDFLARE_ACCOUNT_ID` | The right-hand column of the account's overview page in the dashboard. |

The first deploying run of `to-test-auto-30` creates the `civvis` Pages project
itself if it does not exist, then deploys into it — which gives a working URL
at `civvis.pages.dev` before the domain is attached. Without the secrets the
workflow still builds and checks both lanes and keeps the site as an artifact,
and fails with a clear message if asked to deploy — rather than appearing to
publish and doing nothing.

### 2. The domain

`civvis.ai` is registered at Namecheap, on Namecheap's own nameservers, and
currently shows a parking page.

**The nameservers have to move to Cloudflare.** This is not a preference:
Cloudflare Pages will only attach an *apex* domain that is a zone on the same
account, because putting a CNAME on a zone apex is not legal DNS and the way
round it — CNAME flattening — only exists inside Cloudflare's own resolver. An
`ALIAS` record at Namecheap (which BasicDNS does support) is enough to point
the apex somewhere, but not enough for Pages to issue the certificate and claim
the hostname. A subdomain such as `beta.civvis.ai` *could* be attached over
external DNS with a plain CNAME — that is the fallback if the move is ever
unwanted, at the cost of the URL being the one asked for.

1. In Cloudflare, **Add a site** → `civvis.ai` → Free plan. It scans the
   existing records and gives you two nameservers.
2. Delete the scanned `MX` and SPF `TXT` records — they are Namecheap's mail
   forwarding, nothing is received through them, and they will not work off
   Namecheap's nameservers anyway. See below.
3. At Namecheap: **Domain List → Manage → Nameservers → Custom DNS**, and enter
   those two. (They replace `dns1.registrar-servers.com` /
   `dns2.registrar-servers.com`.)
4. Wait for Cloudflare to report the zone active — usually minutes, and the
   registrar's own propagation can take a few hours.
5. In the Pages project → **Custom domains** → add `civvis.ai` and
   `www.civvis.ai`. The records and the certificate are created for you.

Nothing else needs a DNS record. The apex and `www` are the whole site;
`/test` and `/download` are paths on it, not hostnames, which is why there is
no `beta.civvis.ai` to set up.

### The mail on this domain

`civvis.ai` currently publishes Namecheap's free email-forwarding records:

```
MX   10 eforward1.registrar-servers.com.  (and eforward2-5)
TXT  "v=spf1 include:spf.efwd.registrar-servers.com ~all"
```

Namecheap ties that service to *their* nameservers, so moving the zone stops it
working even though Cloudflare's scan copies the records across faithfully — the
records will be right and the service behind them will not answer. **Nothing is
received at any `@civvis.ai` address** (checked with the operator, 2026-08-01), so
this costs nothing and the records can simply be dropped.

If that ever changes, the replacement is **Cloudflare Email Routing** — free,
in the same dashboard under Email, and configured in the place the DNS now
lives.

### 3. The test lane is open

`/test` asks for nothing. It was behind a shared password while it was a thing
not meant to be found; it is now the thing the channel points people at.

Setting **`TEST_PASSWORD`** in the Pages project's environment variables
(Production *and* Preview) closes it again with no deploy. There is
deliberately **no fallback password in the code**: the old one was a literal in
this public repository, which is not a password but a speed bump with a
published height. Either the environment names a secret or there is no gate.

Everything under `/test` is still sent `X-Robots-Tag: noindex`. Open to anyone
following a link is not the same as wanting an unfinished build to be the first
search result for the project's name. The public pages are listed for search
engines in `/sitemap.xml`, which `link_preview.py` writes from the addresses the
pages state; `/robots.txt` says where it is.

A phone has no hover, so `touch_words.py` writes `web/assets/app_touch.js` into
every page that does not load it: a finger that holds a button, or taps a
figure, reads its `title`. A new page needs nothing but its titles.

The routing is a `_worker.js` rather than the more obvious Pages `functions/`
directory, and that is not a style choice. `functions/` is resolved against the
**working directory wrangler runs in**, not the directory being deployed: run
the deploy from one level up and the whole file is quietly left behind, the
upload succeeds, and the site looks like it works. That happened here once. A
`_worker.js` lives *inside* the deployed directory and cannot be separated from
it — and both checks now ask the routing rather than trusting it, including
that `TEST_PASSWORD` has not been left set by accident.

### 4. The channel

`https://www.youtube.com/@civvis`, in three places: the forward on `/`
(`CHANNEL` in `beta/_worker.js`), the landing page's first button, and the
viewer's own header link in `web/index.html`.

### 5. The downloads

`beta/download.html` links `releases/latest/download/<asset>`, which GitHub
resolves to the newest release, so the page is written once and never
republished for a release. **The asset names are therefore load-bearing and
must not acquire version numbers.** `release.yml` builds exactly those four
names; `verify.py` fails a build whose download page links an asset no release
job produces, because the alternative is finding out from a visitor's 404.

Cutting one is a tag:

```bash
git tag v0.6.1 && git push origin v0.6.1
```

The workflow's "Run workflow" button builds all four targets without
publishing anything, which is how you learn a target stopped compiling before
a tag is public.

## Limits worth knowing

- **Saved games live in IndexedDB**, as the bytes the engine produced, with what the list shows stored apart so listing never loads a game. They used to live in `localStorage`, whose few megabytes a Tiny map outgrew by about turn 130, and a save left there by an older build moves across on first use. A reload ends the game on the page, since the engine is in it, so a played game is saved as it moves on, the turns a Civ AI plays for the player included, and the page that opens next offers it back (`lookForLastGame`, `beta/comeback_test.py`). A new game's first autosave moves the last game's to `earlier-game`, and a game gone on with from an earlier turn keeps its furthest one as `later-turn`. Where the browser cannot keep an autosave, a card says so once. Clearing site data still deletes them, and they stay in the browser that made them.
- **The league roster is in the bundle**, compiled in like every other file
  under `data/`, so seats carry the same ratings they do on the desktop build.
  It was read from disk until then, and there is no disk here, so every seat
  showed the provisional 1500 that means "never heard of this player". The
  public static `/test/` site remains read-only. The installed desktop `/wasm/`
  channel has a trusted local host instead: it shares the native spectator's
  live roster, records every seated AI strategy through the native Glicko
  writer, deduplicates retries in `league.json`, and supplies the updated table
  to the module before the next game.
- **Every poll carries the whole world.** The socket build sends a tile *patch*
  — about 157 KB against 1.36 MB — because it keeps a per-viewer fingerprint of
  the map. Here the page is told the world whole every turn, which is the
  full-resync path it already has. It costs serialisation, not correctness, and
  is the first thing to do if the turn rate ever needs to be higher.
- **One tab is one world.** There is no supervisor, no handoff, and no shared
  state between visitors.
- **The module is single-threaded.** The engine's parallel paths are not used;
  a turn on a very large map costs more here than on the desktop build.
