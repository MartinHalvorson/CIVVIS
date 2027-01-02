# Single Player planner in CIVVIS AI fix

From **version 13 onward**, subscribing to [CIVVIS AI fix](https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201)
gives you the full CIVVIS AI engine running offline inside *Civilization VI*
Single Player — fast deterministic game AI (not an LLM) with no external app,
account, or API key required. After Steam finishes downloading, open
**Single Player → Create Game**, leave **Choose AI** on **CIVVIS - civvis.ai
lineup** (or pick any of the [8 named strategies](https://civvis.ai/battle-civvis-ai-in-civ-6/#strategies)),
keep opponents set to **Computer**, and after the first computer turn confirm
**CIVVIS active** under **Reports → Global** (shows **CIVVIS ready** on turn
1 before opponents move). For visual setup steps and the optional desktop app
for faster Gathering Storm turns, see
[Battle CIVVIS AI in Civ 6](https://civvis.ai/battle-civvis-ai-in-civ-6/) or
the [Workshop player guide](CIV6_WORKSHOP.md#playing).

**In plain English**
* **Full custom AI engine (not an LLM):** Runs the same deterministic CIVVIS
  deployment strategies ranked at [civvis.ai](https://civvis.ai) — choosing
  technologies, civics, city builds, fair deals, and every unit move/attack
  offline inside Single Player.
* **Zero hidden cheats & independent bonuses:** Each opponent observes only
  what it can legally see under fog of war, pays normal costs, and has every
  order checked by Civ VI. For a fair first match, open **Advanced Setup →
  CIVVIS bonuses** and pick **Lv 4 (Prince) - No bonuses** (or scale up to
  **Lv 10 (Deity+2)**; see [bonus tiers](https://civvis.ai/battle-civvis-ai-in-civ-6/#bonus-levels)).
* **Smooth between-turns & optional switches:** From version 17 onward,
  opponents finish turns without map flicker or opponent unit sounds. Advanced
  Setup also offers **CIVVIS competition tactics** (on by default for sharper
  competitive economy and warfare while keeping each opponent's victory goal),
  **Faster CIVVIS turns** (quicker late-game turns on large maps), **Hide HUD
  between turns**, **CIVVIS last sightings**, and **CIVVIS open playbooks**.

> Everything below documents how the built-in engine works under the hood and
> how maintainers verify it against the website and desktop app.

## What is shared

* The site and the live decision worker use [the deployment roster](../src/strategies.rs).
  The roster includes the adaptive plans, industrial opening and five victory
  specialists. Calibration opponents stay outside the picker.
* [The native worker](../src/bin/civvis_orders/embedded.rs) can receive the
  same board events through a memory buffer. A release build compiles this
  entry point to WebAssembly, initializes its immutable rules and translates
  it to ordinary Lua 5.1. The game gets source scripts. The Wasm module,
  native executable and compiler stay on the build machine.
  When the native worker reads through the game log, the controller
  writes percent signs as JSON escapes (`\u0025`). This keeps Civ VI from
  dropping the sign and following space in amenity penalties. Compare the
  decoded text with the in-memory event when checking the two paths.
* The engine plays by the rule set the game reports. `data/` holds Gathering
  Storm's rules. What Rise and Fall and Standard Rules do otherwise is compiled
  in from `mods/rise-and-fall/` and `mods/standard-rules/`: other trees and
  prices, the space race of three Mars modules, and units that need a source of
  Iron or Oil where Gathering Storm keeps a stock.
  `tools/civ6_older_rules_overlay.py` writes both folders from an installed game.
* Each AI seat owns its state. Code and the initial data are shared.
  The controller yields to the UI during computation. A board update after
  earlier orders can trigger a new decision in the same turn. By default,
  the built-in planner and desktop app get the same opportunities to review
  newly explored land. The same dispatcher handles orders in both modes.
* Each engine is told which strategies the CIVVIS rivals drew and which of
  their civilizations can recruit no Great Prophet, and nothing else about them
  (`table` in the request header). A rival without an assigned victory leaves
  Religion to one that plays for it, and only that one founds a religion: see
  [the Workshop notes](CIV6_WORKSHOP.md#the-full-engine-in-single-player).
* Civ VI supplies observations, validates orders and owns the final game
  state. Compare the same seat, strategy and sequence of observed events.
  Different game rules, hidden information, movement rejections and timing
  can all change what happens next. Matching planned orders alone cannot
  prove an order was executed or predict the winner of a game.

New Single Player games start with **CIVVIS competition tactics** on
under **Advanced Setup**. Rivals keep their assigned strategies and
victory goals. They use the same common rules, Hot Seat additions and
goal-specific rules as CIVVIS competition seats. Both all-rounders
use the adaptive settings. A Domination rival with a strong army may
attack an exposed city earlier.

Turn the option off to use the website’s named planners. These carry
their own expansion settings. The competition planners read expansion
rules from the live lists just like the seats in the competition. Saves
without the option keep the named profiles. The **Faster CIVVIS turns**
setting changes when a rival looks again at the board, independently
of the strategy you choose.

The mod includes both sets of rules. No connection or app is required.
If using the app, use a companion built from the same revision. Older
companions can ignore the option.

For shorter turns, use **Single Player → Advanced Setup → Faster CIVVIS
turns**. On busy turns this lets the built-in planner defer a third look
at newly explored land until next turn. A unit may miss a chance to use its
remaining movement. Combat, new contacts and idle city queues can still
trigger decisions. The game estimates round cost from the
current seat's work and the number of CIVVIS seats
(`port.costly` in `CivvisSoloEmbedded.lua`). It is off by default, including
on saves without the setting. The desktop app always keeps the full review.

The built-in planner pauses to let Civ VI draw another frame. On both
Windows and Mac the UI clock can stand still during a callback, so the
planner also checks SQLite's clock every 32 checkpoints. It aims to give
control back after 18 ms of work on fast displays and normally allows up
to 36 ms when drawing is slow.

When a quiet draw takes more than 20 ms and the camera is still, the planner
works for as long as two of those draws, at most 60 ms. On a Windows PC with
4 GB of memory, drawing had taken almost half of the time a rival spent
thinking. Rounds with nine rivals on a Large map became about 13% shorter.
Scrolling the map brings the shorter pauses back at once. This also needs a
working wall clock.

A rival reads its board by the same rule (`patient` in `CivvisSoloEmbedded.lua`): 16 ms a draw
on a fast display, two quiet draws' time on a slow one, both in its own turn and while the
turn of the one before is kept for that board (`holds`).

A large attack can run out of time waiting for the map to draw. After
24 seconds of planning, the planner can use up to 45 ms while the camera
is still. This requires a working wall clock. The average frame time and
each of the last two frames must exceed 216 ms. The planner then takes
at most a sixth of the shorter frame as its target and checks the clock
more often near that deadline.
A single step can run longer. The two-minute limit still applies.

When available, SQLite's clock also keeps slow draws out of the estimate
of AI work. Without it, the existing limits on time and work still apply.
These pauses preserve the decision and its checkpoint count for
**Faster CIVVIS turns**.

This controller is for **Single Player**. Multiplayer keeps the existing
Workshop priorities and Civ VI control of individual moves. If the planner
fails in one opponent's turn, that turn ends as it stands. The opponent has a
new planner on its next turn, which gets the whole known map as after a
load. One that fails again belongs to Civ VI and the Workshop priorities for
8 turns, then for 27, then for 64. **CIVVIS partial** says so, and the other
opponents keep their planners. If the planner cannot load, needs two minutes
for one turn or keeps the player waiting three times in a row, the mod
returns control of all opponents to Civ VI. **CIVVIS stopped** reports the
reason. Reload to try again.
A live companion present at load takes precedence. Closing it during play
does not transfer its private decision history into the built-in planner.

## Planning while you play

Most of what a rival decides rests on nothing that happens during your turn. So
the built-in planner makes a rival's first plan for the turn before that turn
opens: in small pieces while you play, and while another rival's orders are
carried out (`ahead` in `CivvisSoloEmbedded.lua`).

1. The rival's agent reads its own board (`CivvisSolo.look`). It sees only what the
   rival may see, and orders nothing. The planner fills in rested units and the
   income of the turn, takes a build with one turn to go for finished and a
   technology that is done by then for known (`foresee` in `session/ahead.rs`), and
   thinks. Civ VI's own count of turns says which (`due` in `CivvisSoloSeat.lua`): it
   knows what the last technology or civic left over. A city's next build is so chosen before any unit
   moves, as in a turn of its own; chosen afterwards, rivals trained too many
   Builders and soldiers. Orders that rest on something not finished after all are
   dropped (`premature`). The plan does not rest on a civic being done: that cost rivals
   1.5% of their score. From turn 75 on the planner adds what it would do next if one is
   (`next` in `decision/learned.rs`): the next civic, the government, the cards and a
   Governor title, and the next technology in case a Eureka completes the one under
   study, all on the board that the plan leaves. These orders have names of their own (`then_civic`, `then_research`) and are
   carried out only if the civic or technology is done when the turn opens.
2. When the rival's turn opens and its units have their moves back (it looks at every
   peek, `CivvisBoard.movesAreBack`), the agent compares what the plan rests on
   (`CivvisSolo.foresaw`): war and peace, its units and cities and their health,
   and every enemy within four tiles of them. From turn 75 on, of the enemies only
   your units count: a rival still answers what you do near it. A blow at a plot its
   enemy has left is dropped, since Civ VI would walk the unit there.
3. If that stands, the orders go out at once. Something finished, learned, met or
   offered in between then asks for a normal later look at the true board.
4. If not, the planner takes the plan back (`undo`) and answers as if it had never
   made one. A plan that was not ready in time is dropped the same way.

Every later look costs a board to read and a plan to wait for. From turn 75 on a
rival that planned ahead looks again only for what cannot wait: an offer, a belief, a
Governor title, a city that stands idle, no technology or civic under way. All else
has its orders a turn later. After an attack in any late turn it looks again only for
an idle city, as one it took, or where no technology or civic is under way (`waits`,
`leftOpen` and `standsOpen` in `CivvisSoloSeat.lua`). Where only a technology, a civic
or a Governor title is new, that look settles research, civics, government, cards,
Governors and Envoys and plans nothing else (`onlyLearned`, `decision/learned.rs`),
which takes about half the time.

From that turn on a unit that stays where it is gets no order to skip its turn or
stand guard either. The end of a rival's turn uses up all moves at once, and in a real
late game each order took Civ VI about 10 ms on a fast Mac.

A soldier with nothing to do rests ten turns at its post before it walks to the next
one (`idle-patrols-rest`, on for the rivals of a Single Player game only). Walking on
every turn, such patrols were a third of all walks from turn 80 on, nearly all with no
enemy in sight, and each walk is an order that Civ VI carries out in a draw of its own.

While the city-states and barbarians play after the last rival, the first rivals
already plan the next turn, on a board read for it (`BETWEEN`). A rival with an enemy or
barbarian within 8 tiles does not: those move first, and in simulated late turns half of
such plans were broken, of the others one in seven. Nor does any if the World Congress
meets in between.

When every rival left in a round has its plan, the scheduler looks at the plans again
while another rival's orders are carried out (`renew`). One that somebody's moves have
broken by then is taken back and made again on a new board, so that nobody waits for it
in its own turn. Each rival is checked at most twice in the turn of another.

The plan of the rival that comes next is looked at ahead of all others, as soon as the
orders of the one before it are done. If it is broken or missing, that turn is not given back
before the new board is read (`following` and `holds`, at most two seconds, and 0.3 s if the
core does not come to rest). From there on the core is at work, no board can be read, and
the rival would begin to think only in its own turn.

In your turn a plan made before it opened is looked at once: an emergency begins as a turn
does. When every rival has its plan, one is looked at every half second, each at most every
five seconds, and after each new plan twice as long after it (`recheck`), since what you do
breaks plans as well. Such a look goes on over several draws and keeps no unit of the game's from
one to the next, for it can be gone by then.

How long the planner works in a draw while another rival's orders are carried out depends on
the computer (`gap`). The interface's scripts and the core share one lock, and the core needs it
for every order. Beside 0, 6, 12, 20 and 30 ms of scripts in each draw an order took a fast
Mac 12, 17, 23, 31 and 46 ms, while the length of a draw alone made no difference. So it is
4 ms beside orders, 10 if the next rival has no plan yet, and 18 while the core only opens the
next turn. A computer that draws fewer than 50 times a second needs 50 ms for an order and 7 s
for a plan. There it is 18 ms beside orders and between turns, and while no order waits in an open
turn and the map stands still nine tenths of a draw without work, up to 36 ms. Only draws without work say how long that is: where a
draw waits for the graphics side, work in it does not show.

The work must not show in your own turn. The scheduler first measures how long a
draw takes without it, then works 1.5 to 10 ms in a draw and less as soon as draws
get slower or come late (`allowance`). Below 45 draws a second a draw mostly waits for the
graphics side, which has a thread of its own. On a processor 4.5 times as slow a draw took
39 ms with 24 ms of work in every one of them, and 36 to 39 with none. So there the planner begins
with a sixth of a draw and takes half as much again, up to 24 ms and three fifths of a draw,
until draws first take longer with it. Draws that get slower are not always its fault: that
processor went from 12 to 22 ms a draw and back every few seconds by itself. So the planner stops
for twelve draws first. If they are as slow without it, that is the new pace, and only if they
are not does its share shrink. It grows only after a stretch that used what it had: after a turn
with nothing to plan, a share nobody had tried made the next draws late. If draws get quicker with work than without, that is the new pace
as well: some processors clock up once they have some (22 ms a draw without any, 11 with 8 ms).
A line `CIVVIS_SOLO early` in an automated game's log says what each of your turns was good for.
The game core's own thread is no help: while a script runs there, the picture waits for the
lock as well (30 ms of work made a draw of 40). The planner waits half a second after your turn opens,
and does nothing while the game is busy. It works on while the map moves: all of this was measured
with a map that was panned through the whole turn. The
planner's memory grows only in a rival's turn, since that takes up to 45 ms at once. A
rival whose planner fails at this three times plans only in its own turn again.

After loading a save all rivals plan ahead from your first turn on. Their planners'
memory is made for it as the loading screen goes (`foresee` in
`CivvisSoloEmbedded.lua`), which takes 0.4 to 0.7 s for nine rivals on a fast Mac and
would show as a jerk later. A rival's first plan tells its planner who it is and the whole
map. Taken back, it leaves both there. If Civ VI refuses the memory, a rival's first plan
is made in its own turn.

In the first 20 turns of a game that first plan is only a rehearsal, and so is that of a
rival of a loaded game that is too young to plan ahead. It is made in your turn and always
taken back, so the rival decides what it would have decided without it. But its planner knows
the rules and the map by then, which make its first turn five times as long as those after
it. In four recorded games a rival's first turn took the shipped Lua code 2.7 s of thinking
without a rehearsal and 0.6 s with one, on an efficiency core of an M4 Max. A rehearsal of
later turns would gain nothing. None is begun beside another rival's orders: it would not be done in time.

Nine planners hold about 1.3 GB in Civ VI's script memory, which every clearing of that
memory reads. In one go that stops a draw for 0.13 s on a fast Mac and several times as
long on an old PC, and it used to happen once or twice a round. The draws of the rivals'
turns now share the work, in larger bites the more there is to clear (`bite` in
`CivvisSolo.lua`). A whole clearing at once is the last resort, at 512 MB.

A rival with fewer than four cities is young until turn 60 at Online speed and turn 120 at
Standard. Its turns are short, and when it kept every plan made ahead it founded its second
city half a turn later, which it never made up. So it keeps one only where nothing is new
when its turn opens: no unit, citizen, boost, build, civic or offer, and no enemy near. None
is made where a build, a civic or a citizen is due. In 20 recorded seats that left a plan
for half of the turns up to turn 20 and for next to none from turn 30 on. Of 180 such plans
170 gave the orders that the rival gave in its own turn.

Whether a plan is ready depends on how long you take, so two plays of the same save
can differ. Hot Seat, the desktop app and the Workshop priorities do none of this.

## Civilizations from other mods

A rival may draw a civilization that another mod added. The planner has no
rules for it, so on its board that seat has no abilities. The agent hands over
the seat's own units, districts and buildings by the name of what they replace,
and turns the planner's orders back into the seat's own
(`CivvisK.nameOwnKinds`). The game still applies their real strength, price and
yields; the planner reckons with the ordinary ones and picks a district's place
by the ordinary rules. A unit, building or improvement that replaces nothing is
left alone.

## Maps that end in the east and in the west

On most maps the last column is the neighbour of the first. Inland Sea, Tilted Axis
and the fixed maps of Europe, East Asia and the Mediterranean end there. The agent
asks the game which kind it is (`Map.IsWrapX`) and says so in the seat's first
message (`walled`). The planner's board then has a wall at both ends
(`WorldMap::walled`). Without it, a Scout at the edge would keep trying to walk on
to the other side of the world.

## Scenarios and other rulesets

The planner knows Standard Rules, Rise and Fall and Gathering Storm. A scenario,
the tutorial or another mod's ruleset has its own technologies, units, victories
and turn limit, so no rival there is given to the planner
(`CivvisSoloLineup` in `CivvisSoloLive.lua`), and the Workshop's priorities stay
away as well (`civvisGame` in `rivals/Observe.lua`).

## Optional game modes

The planner plans by the rules of Gathering Storm. A game with one of Civ VI's
optional modes switched on is played by the same planner, and this is what it
makes of each mode:

* **Barbarian Clans.** A soldier that has walked onto an Outpost clears it with
  the mode's own order, Disperse (`CivvisK.disperseClan` in the agent). The
  rival also treats with revealed outposts via `CivvisK.treatWithClans`:
  ransoming captured civilians, inciting clans against active war enemies when
  treasury permits, hiring clan troops during war or army shortfalls, and
  bribing nearby clans away from undefended cities.
* **Zombie Defense.** Zombies stand on its board as foot soldiers, as strong as
  the fallen ones have made them (`src/mirror/stand_ins.rs`). When visible
  zombies threaten its cities, `CivvisK.defendZombies` starts the Campus or
  Holy Site conversion projects (`PROJECT_CONVERT_ZOMBIES_SCIENCE`,
  `PROJECT_CONVERT_ZOMBIES_RELIGIOUS`) in a walled city that needs at most five
  turns for one (at Standard speed), and has Builders and Military Engineers
  on threatened approaches build Traps and Barricades. The planner's order for
  that city waits until the project is done.
* **Tech and Civic Shuffle.** It plans on the real prerequisites and live
  eligibility of every technology (`research_tree`) and civic (`civic_tree`)
  the game has revealed, without inferring hidden shuffled nodes.
* **Monopolies and Corporations.** It builds Industries. When the planner
  chooses a Corporation, the rival recruits a Great Merchant and sends that
  individual to the chosen Industry. The Merchant resumes ordinary work
  if the site is lost or the trip takes 12 turns. Civ VI checks the build
  on arrival. A city with a Corporation can make its luxury's Product when
  the project is available. The rival can move a specific copy to another
  city's empty Product slot. A transfer shares the turn's allowance for
  moving Great Works.
* **Secret Societies.** The rival spends its first free Governor Title on a
  society it has met. Domination prefers the Sanguine Pact, Culture and
  Religion prefer the Voidsingers, Science prefers the Hermetic Order from the
  Medieval Era on, and otherwise the Owls of Minerva come first. It promotes
  through all usable phases (`CivvisK.leadSociety`) and builds Vampire Castles on
  high-yield safe tiles (`CivvisK.leadSocietyUnits`). It buys no Cultists, so the
  Voidsingers' third phase, which brings only them, gets no title. Another
  player's Vampire counts as an ordinary soldier.
* **Heroes & Legends.** It claims one Hero at a time through a city's Devotion
  project, the one worth most to it if the price is right. A rival that never had
  one and knows of none still free may have its Monument tell of one first
  (`CivvisK.openHeroes` in the agent). Anansi, Hercules (both completing friendly
  districts and smashing enemy specialty districts in war), Himiko (both granting
  Envoys and levying Suzerain city-states in war), Maui and Sinbad go where their
  gift is worth most; Arthur turns weak adjacent soldiers into Questing Knights
  within six tiles of a foe; Hippolyta restores an adjacent spent ally's moves and attack; Beowulf,
  Oya and Sinbad use their strike; a Hero whose life is over is called back for
  Faith. On the planner's board a Hero is a soldier of its class and strength.
* **Apocalypse** and **Dramatic Ages.** Soothsayers (`CivvisK.leadSoothsayer`)
  trigger disasters inside active war enemies' borders and sacrifice cheap or
  heavily damaged units during Appease the Gods competitions while sparing
  Heroes, Great People, Settlers, and Corps/Armies. Policy fallback under
  Dramatic Ages (`fillPolicies`) respects `CivvisPolicy.isAvailable` and
  prioritizes lane-matched Golden Age Wildcard policies in open Wildcard slots.
  The planner does not know these cards. In the Steam mod one of them gets a
  Wildcard slot beside the planner's deck while it is on offer, and the board
  counts that slot out (`CivvisSolo.golden`).

This was read from the game's files and is tested on small models of its rules.
A game with each mode inside Civ VI is still to be played
([how to](#isolated-game-check-on-macos)).

## Later start eras and turn limits

A game that starts in a later era does not begin at turn 1. At Online speed one of
the Information era opens on turn 208, and its 250 turns count from there. The
planner counts from 1. So a rival's copy of the agent takes the start off every
turn the game names (`CivvisSolo.counted` in `CivvisSoloSeat.lua`,
`CivvisK.turnHere` in the agent), and so does the turn that the CIVVIS program
shows. What the scripts keep for each other, and the lines they write to Civ VI's
log, stay in the game's own turns.

What a later start gives lasts all game long: housing, Amenities, growth, cheaper
districts and buildings with every new city. The planner's board knows the era
(`start_era` in the seat's first message). A game without a turn limit, or one that
goes on past it, has a fifth of the speed's turns ahead of it at all times
(`host_turn_limit` in `src/mirror.rs`), or its rivals would stop building what pays
for itself later.

A Hot Seat game still counts the game's own turns.

## Building a release

Use a pinned checkout with Python, Node.js, Cargo, the Rust
`wasm32-unknown-unknown` target and `lua5.1` on the build host. Run from
the repository root. Leave room in `target/` for both release builds.

```sh
rustup target add wasm32-unknown-unknown
python3 tools/workshop_planner.py --jobs 2 --refresh > /tmp/CivvisPlannerReport.json
python3 tools/civ6_control/workshop.py build /tmp/CivvisRelease
python3 tools/civ6_control/workshop.py verify /tmp/CivvisRelease
```

Keep the report outside the mod. The separate
[Workshop staging and release procedure](CIV6_WORKSHOP.md#building-and-checking-the-item)
uses the same gate for `vdf`. The build itself never uploads anything.

### Reusing the pages tested with the site

On a manual `wasm-qualify` run on `main`, leave **Engine source** blank and
select **Keep the tested Workshop Lua**. A successful run keeps the generated
pages and reports for three days. In a checkout of that run's exact commit,
with GitHub CLI signed in to the trusted repository, replace the `--refresh`
command above with

```sh
python3 tools/workshop_planner.py --from-run "$RUN_ID" > /tmp/CivvisPlannerReport.json
```

Use the numeric Actions run ID. This checks the revision, source fingerprint,
recorded decisions, site comparison and page hashes before replacing the
local cache. A missing or mismatched artifact stops the command and leaves
the old cache alone. Stop packaging if it fails. Use the local build above
when a fresh compilation is intended. The two compilers may produce different
page hashes even from identical sources. Both paths still require the build,
verification and live site check before a Steam upload.

### Keeping those pages when only a script changed

A release branch can change `CivvisSoloEmbedded.lua` after GitHub tested the
pages. The script is among the planner's inputs, so the certificate no longer
fits, although no page is made from it. Do not build other pages for that: the
tests in Civ VI and the comparison with the site were made with GitHub's. Test
those again in the release checkout:

```sh
git worktree add --detach /tmp/CivvisTested "$RUN_COMMIT"
python3 tools/workshop_retest.py "$RUN_ID" --checkout /tmp/CivvisTested > /tmp/CivvisPlannerReport.json
```

The import above runs in the second checkout. The tool then compares every input
of the planner there and here, and stops with the names of the files if anything
but that script differs. It plays all recordings with GitHub's pages against the
native engine and the Wasm built here, and their orders must be the ones GitHub
got. For version 19 one of 3,212 inputs differed.

### What the build checks

1. Enumerate deployed planner IDs and handles from the compiled worker. Check
   that the menu and controller can address every plan.
2. Run every plan on every `live_mirror*events.jsonl` recording in
   `tests/fixtures/differential`. The points recording covers the first two
   decisions of Online turn 64 from `civvis-t91-20261229T093755Z` on the
   ledger branch. RunUpTheScore still pursues points here and queues
   Stonehenge while MoonshotFactory queues a Commercial Hub.
   The recordings also cover two battles. On turn 101 a rival goes from
   a legal target to an active enemy between decisions.
   On turns 185 and 186 a Winged Hussar lands beside
   Macedon's last city and the city falls to zero health with Religious
   Victory disabled. Two more hold the first of these battles as Rise and Fall
   and Standard Rules would report it. `tools/civ6_older_rules_recording.py`
   made them, until a game under those rules has been recorded. Compare the
   planner settings and every ordered action
   between the native process and the memory entry point, including replans.
   Test every named strategy and every distinct experimental profile. Store
   the results separately in each build receipt under `replay` and `live_replay`.
   Each profile has a settings digest and a digest of its complete sequence
   of turns, frames and order rows. This includes the acting unit, the verb,
   both coordinates and any empty frames. The companion release checks each
   unpacked platform worker against these results. A different destination
   on a single replan fails the check even if every order count matches.
   Each seat starts in a fresh Wasm instance of the same compiled module.
   The receipt's `memory_bytes` measures the linear memory reached by that
   seat across all its frames. Resetting a worker clears its game state but
   leaves the previous game's memory allocated. The 16 MiB warning marks
   where an ordinary Lua array can double. It excludes the assault, which
   already crosses that boundary. For actual Lua memory, include the extra
   space reserved for growth and the host's table allocation policy.
   These are recorded boards. The next observation comes from the recording,
   so a matched attack order alone cannot prove that Civ VI took the city.
3. Load the actual generated pages in Lua 5.1. Replay identical requests and
   compare every output byte, including the genome and frame headers. Count the
   Lua instructions between two breaks as well, since Civ VI cannot draw while
   the planner works. More than 1.5 million at once stop the build.
4. Cache only a completed run under `target/workshop-planner.zip`. The receipt
   identifies the sources and all generated pages by SHA-256. A changed input
   triggers a rebuild. A corrupt cache, unsupported instruction, missing
   strategy or mismatch stops the release. Use `--refresh` to regenerate.
5. Assemble the controller, picker, gameplay scripts, SQL, bonuses and planner.
   The in-game build ID covers the complete package. The upload checker
   compares the stage byte for byte against the checked release.
6. Before it connects to Steam, `workshop_upload.py upload` compares the staged
   scripts with the public [browser module](https://www.civvis.ai/civvis.wasm).
   It runs `workshop_parity.mjs --release` and records the site revision, browser
   checksum, source match, roster, settings and deal results in the upload receipt.
   A missing source revision, failed download or mismatch stops the upload.
   The ordinary Steam `check` command only inspects the listing.

To run that comparison without opening Steam, use
`python3 tools/civ6_control/workshop_upload.py site OUT`. For a coordinated
release before the website changes, both `site` and `upload` accept
`--site-wasm PATH` for the trusted stamped browser artifact. That receipt
identifies the supplied file by checksum. It makes no claim about the live
website. Repeat `site OUT` without the flag after deployment. A manual
SteamCMD upload cannot enforce this check. Run it first on that host.
Subscribers need no website connection, compiler or desktop app to play.

Run the focused regressions with the game's Lua version. The controller
integration tests also use `lupa.lua51` when installed.

```sh
python3 -m unittest discover -s tools -p 'test_workshop_planner*.py'
python3 -m unittest discover -s tools -p 'test_civ6_planner*.py'
python3 -m unittest discover -s tools -p 'test_civ6_workshop*.py'
python3 -m unittest discover -s tools -p 'test_civ6_solo_embedded.py'
```

### Changing the translator

`tools/civ6_control/planner/` turns WebAssembly into Lua 5.1, which has no
integers, no bit operators and no `goto`. These rules keep the result fast:

* A register is one Lua local for an i32 and two for an i64. Nothing is boxed.
  `lower.py` keeps track of how large each value can be and which low bits
  are zero, so most sums, shifts and masks need no `% 4294967296`. It learns
  from what a branch has just tested and from addresses that were just used.
* Each seat has one Lua table with a word for every four bytes. An aligned
  word is read in place as `m[a/4]`, a byte or half word as a part of it.
  The initial image is dense. A word takes 16 bytes, and Lua doubles a table
  that is full: a seat's grew from 64 MB to 128 MB on its way past 256 Wasm
  pages. In the game a seat therefore starts with a table of all the zeros it
  will need for some turns, made in one call, and Lua makes that one exactly
  as large. `M.fit` moves the seat to a larger one before a decision when
  fewer than 8 pages are left. Standard Lua refuses a call with more than
  8,000 results. There a seat keeps an ordinary table, whose pages beyond 192
  read as zero without being filled. A missing word outside that seat's
  memory still reads as `nil`.
* On a reload, `foresee` reserves tables only for living rivals. A defeated
  rival keeps its place in the lineup and its assigned strategy. If liberated,
  it gets its engine on its first turn back. At 400 pages, this avoids
  reserving 100 MiB of Lua words for each defeated rival on a host that
  supports exact allocation. A rival defeated during play retains its
  existing engine until reload.
* The board reader caches each JSON key's position separately for every
  struct. A row of 2,048 positions takes 2 KiB. Each position fits in one
  byte, with zero for an unexamined key and 255 for an unknown one. The
  ordinary JSON reader handles structs that declare 255 or more fields.
* When a table needs a larger array, Lua counts and moves all of it on a write:
  5 to 60 ms on a fast Mac, in one go. It takes a larger one only when every word in
  front of its end has a value; until then it counts again and again. So `M.grow`
  gives each of them one, step by step, waits for a rival's turn (`yield("large")`) and
  has Lua do it there. A copy of more than 128 KB asks the clock after each 128 KB
  whether the draw is over (`yield(true)`).
* A byte or half word promises nothing about the alignment of the record it is
  in. Fields 16 bytes or more from their pointer, and half words 4 or more, are
  read as if the record were aligned: `m[a/4+4]%256` instead of a remainder, a
  subtraction and a lookup. On ten recorded stretches that was right 99.7% of
  the time. A wrong guess gives an index with a fraction, which the table never
  holds, and its `__index` in `Memory.lua` puts the word together from its two
  neighbors. Only reads may guess: a write at such an index would add an entry.
* Civ VI does not run standard Lua but Havok Script, and that one gets a NaN
  wrong: it is less than, equal to and greater than every number, itself
  included, and `~=` never holds. The planner marks what it has not worked
  out yet with a NaN. So a comparison of floats is written with its opposite
  beside it, `(a<b and not(a>=b))`, which is right in both, and a check for a
  NaN is `x ~= x or x < x`. Its `math.ceil(-0.5)` is `0`, not `-0`. Every
  other number instruction gives the same result in both.
* `reuse.py` keeps `a/4` in a local of its own while the pointer `a` does not
  change, and computes it in front of a loop that never changes it.
* `emit.py` writes nested `if` and `while` blocks, with a small number that
  tells a path what to pass over. A function that would be too long for one
  chunk or nest too deeply gets a dispatch over its blocks instead.
* AND, OR and XOR of two registers are calls into `Numbers.lua`. Three of four
  calls to the OR had a zero operand, so the page tests for that itself. The same
  test in front of AND and XOR gained nothing.
* The release build keeps Wasm function names on the build machine so the
  translator can select the routines in `Natives.lua`: text searches such as
  `memchr`, `memmem` and `skip_to_escape`, comparisons and `roundf`. The
  compiler sometimes drops an argument that never changes. The routine then
  runs in ordinary translated Lua, and the build prints a warning: add the new
  signature to `NATIVE`. In December 2026 `skip_to_escape` had been lost that
  way and took 2% of the planner's time. `search_helpers` in the build receipt
  lists what was selected. Only the generated scripts go into the mod.
* The board of a turn is JSON text. `Tape.lua` turns it into numbers, one for
  most names and values, with Lua's own string search, and `src/mirror/json_tape.rs`
  reads the board from those. A name keeps its number from one board to the
  next. Both forms must write down the same numbers:
  `tools/test_workshop_planner_tape.py` and the Rust tests share their examples.

Time follows the number of instructions Lua executes: a table read costs only
a little more than an addition, a call about as much as ten of them. Compare
two builds as described in [Timing the packaged planner](#timing-the-packaged-planner).

Each rule rests on an argument about values, and a wrong one shows up only for
rare numbers. `tools/test_workshop_planner.py` therefore writes random
programs, runs them in Node and as generated Lua, and compares every answer and
the memory left behind. CI runs 40 of them. After a change, run a few thousand:

```sh
python3 tools/test_workshop_planner.py 1 4000
```

`tools/test_civ6_planner_numbers.py` and `tools/test_civ6_planner_memory.py`
cover every numeric and memory instruction one by one. Together they take
a few seconds, and they find a fault long before the recorded games do.

### Checking a build in the game

The lab requests the site settings unless you pass `--live-rules` for competition tactics. Use
`--compare-native` to check the active profile for every decision on each
seat. The trial checks the loaded setting even on a reload and refuses
to compare timings from an opening saved with a different setting.

In the private profile the trial also records the rows that enter
`applyOrders`. After the game exits, it checks the seat, turn, frame and row
sequence, including empty batches. The desktop government's anarchy guard
runs on the recorded boards separately for each seat. The remaining orders
must reach the dispatcher in exactly the same order with the same subjects,
verbs and coordinates. `replay.dispatch` reports the number of rows delivered
and the number of government switches held back. Only the lab copy contains
this diagnostic. Dispatch occurs before the game's legality checks and the
unit queue, so a matching row can still be refused by the host.

Read `replay.outcomes` to check what the next board showed. For each seat,
the replay matches the planner's verdicts to orders from every frame of the
previous turn. It checks subjects, order labels, multiplicity and the totals.
`by_kind` separates unit actions from policy settings. A verified policy
setting says nothing about whether a move landed.

- `verified` and `failed` count the planner's checks against the next board.
  A checked turn can also contain `unverifiable` rows. Orders on the last
  recorded turn remain `pending`.
- `failures` keeps the seat, turn and kind. A failed research or civic choice
  is marked `superseded` only when a later frame selected the choice seen
  on the next board and that choice got a positive verdict.
- A failed move can share a unit with a later move to a different tile.
  `redirects` reports whether the next board shows the unit at the last
  target. A missing unit gives a null result. Multiple moves in one frame
  can be a planned chain and are excluded. A redirect never cancels a failure.
* `move_signals.matched` counts individual move requests with an observed
  refusal or a step that went nowhere. It separates capture safeguards for
  builders and settler escorts, exhausted movement, zones of control and
  missing paths. The seat, turn, decision frame, unit and destination must
  pick out one earlier order. A repeated receipt counts once. Unmatched
  events are counted separately.
* `move_signals.failed` groups failed movement verdicts by the planner's
  next-board diagnosis. These counts can overlap the receipts above.
  A verdict omits the destination. A held move may be redirected, and a
  route can still succeed after a failed attempt. Keep the two counts separate.

These verdicts cover the planner's original requests, including settings and
any government order held back before dispatch. Keep their totals separate
from host return codes and queue retries. A unit's verdict omits the target
tile, so two identical labels on one unit cannot be assigned to individual
destinations from those labels alone.

The recorded frames check translation and decision output on fixed boards.
Also run a fresh in-game trial without the app. Confirm the ruleset, opened
seats, completed turns, controller status and actual host receipts. Check
a completed Single Player test with the app closed. Supply all CIVVIS
seat numbers, omitting any Firaxis opponents. For example, after six rounds
with the first three computer seats controlled by CIVVIS, run

```sh
python3 tools/workshop_game.py /tmp/CivvisRelease /path/to/Logs/Automation.log --seats 1 2 3 --turns 6
```

This checks the loaded module, every handoff and the dispatcher's counts.
A game can reject or defer an individual move even when the code matches.
Check the [site and companion artifacts](CIV6_WORKSHOP.md#compare-the-three-builds-before-publishing)
separately. A passing check on one revision says nothing about an older
copy still installed by Steam.
## Isolated game check on macOS

On a Mac with Civ VI installed and closed, run from the checkout that
built the candidate. Allow a few minutes for each launch. This command
validates the staged files, plays five rounds with three computer rivals,
then loads the penultimate autosave in another profile and plays two rounds.

```sh
python3 tools/workshop_trial.py /tmp/CivvisRelease --turns 5 --reload
```

The lab uses its game lock and fresh homes. Only the lab controller plays
the human slot. The mod keeps its real ID and all its bytes. When this Mac
subscribes to an older version, a read restriction on the child process
hides just that item from the test game. The installed copy stays in place.
The check requires the staged gameplay script path, the planner import,
the selected ruleset and lineup, and complete in-game dispatch receipts
for every CIVVIS seat. With the default lineup it compares the active draw
with the save property and requires the same assignments on reload. Only
aggregate results leave the scratch profiles.

The default needs the game seat to itself. For compatibility checks, add
`--shared-lab` to run alongside other games in the same Civ VI lab. Each
launch gets a new numbered home with its own lock. A reload keeps the
original home locked until it finishes. The usual operator, game, CPU
and loading checks still apply. Reports mark these runs with
`"shared_lab": true`. Other games can affect wall time, so use the default
for isolated timing comparisons.

For a **no-bonus trial**, use at least two rounds with CIVVIS in every
computer seat. Leave the human at Prince. Stock Prince for a computer
includes bonuses, so checking that all the players say Prince is insufficient.

```sh
python3 tools/workshop_trial.py /tmp/CivvisRelease --turns 4 --reload \
  --live-rules --no-bonuses --compare-native target/release/civvis_orders
```

The lab requests **Lv 4 (Prince) - No bonuses** (`fair4`) and hides strategies
and playbooks. It checks the game's resolved setting, the marker for the
standard opening with AI bonuses removed, and each rival's receipt for
zero attachments. On reload each rival must carry that setting from the
save. At human turn boundaries the observer checks the Prince rows and
the saved properties on every seat. A stock Prince grant also says level
zero, but leaves a level property and fails the check. Split games can
contain stock rivals and are excluded. An opening saved under different
bonus rules cannot supply a matched trial.

A passing `no_bonuses` record checks the difficulty settings and grants.
With both flags above, the private copy also reports `replay.sight` by
seat. A second reader asks Civ VI which plots that seat has revealed
and which it sees now. It checks those answers against each exported
plot, including updates on replans. For rival, city-state and hostile
units it checks both current tile visibility and the visibility of the
individual unit at that location. Missing checks fail the comparison.

The normal planner still receives other computer players' strategy
assignments and Prophet restrictions. This can determine who pursues
Religion. A no-bonus setting alone leaves that coordination in place.
To study independent opponents in the lab, add `--independent-seats` and
choose a map with multiple rivals.

```sh
python3 tools/workshop_trial.py /tmp/CivvisRelease --map-size MAPSIZE_STANDARD \
  --lineup site --live-rules --no-bonuses --independent-seats --reload \
  --compare-native target/release/civvis_orders
```

The lab keeps the saved draw but gives each planner only its own entry,
including any restriction on recruiting a Prophet. The comparison checks
that entry against the draw, then checks every request and reply against
the packaged Lua and native planner. The change applies only to the
temporary profile. `tested.independent_seats` marks the experiment so
release coverage rejects it. The live subscription and the desktop app
keep their normal lineup. This isolates one source of information. It
does not make the initial draw independent or conceal every opponent.

The same trace also reports `replay.plot_memory` by seat. `cold` counts
plots the planner first heard about while out of sight. `repeated` counts
later observations made under fog. `changed` counts those whose fields
differ from the previous packet, excluding the visibility flag.
`changed_in_fog` counts the subset where the previous packet was also
out of sight. A change alone cannot establish what a person knew or
whether a decision depended on the update.

A city can appear in a state packet without a new tile packet. The lab
therefore asks the game about each rival or city-state city on every
board. For visible cities it checks the owner and city ID at the plot.
`replay.city_memory` uses the same counters as the plot check. It compares
the owner and all city fields at each location across consecutive boards.
A change can include the loss of a field that requires current sight.

### Let rivals remember their last sighting

For a private exhibition, start a Single Player game with CIVVIS rivals.
In Advanced Setup enable **CIVVIS last sightings**. Set CIVVIS bonuses
separately. Leaving the box unchecked or loading an older save without
the setting preserves the ordinary observations. The option affects
neither the human player nor the original Firaxis opponents.

The planner withholds new details on a tile until the seat sees it
again. On first contact under fog it keeps only the initial geography,
including passability, rivers, cliffs and water. Every other field, even
one added later, requires sight.

The setting withholds a foreign city record until the seat sees
the city. Under fog the planner keeps the whole last sighting while that
player remains on the board. It will still remember a razed town until
it sees the site again. A late export discarded after the seat
hands off its turn cannot update a city sighting. Only boards accepted
for planning advance city memory. Each seat keeps its own memory. A
reload starts with empty memory.

This option also withholds each rival’s exact city count and total
population. Both can change before the seat has seen even one of that
rival’s cities. The Empire score in World Rankings combines cities,
districts, population and other contributions. The planner still sees
the score and the population of each remembered city. It keeps the
full totals for its own empire.

The City-States panel lists the city-states the player has met
(`Base/Assets/UI/PartialScreens/CityStates.lua`, `isHasMet`). The
planner keeps their individual suzerains and the seat’s own total.
It omits the worldwide total for each rival because that count can
include city-states the seat has yet to meet. The last-sightings replay
check rejects these three foreign totals even on an empty city list.

For the private lab add `--last-seen` to the command above. With a
package that has this switch the lab turns it on in the lobby, checks
the saved setting in game and audits the planner inputs without adding
a second filter. For an archived build without the switch, the lab
applies the experimental filter in its own copy. Check
`tested.packaged_memory` for `true` to distinguish a test of the saved
option. The comparison checks the recorded packets against the host's
sight counts. As with
`--independent-seats`, this requires `--no-bonuses --compare-native`.
Either experiment can run alone. Release coverage rejects both.

Counts are observations. The same tile can appear on several frames.
Zero foreign units means the recording did not exercise that check.
These checks cover plot details, individual city records and unit sightings.
Other standings and channels still need a separate review.
A computer drives the lab's human seat. Use separate, agreed exhibition
games to evaluate a challenge against people.

For a fresh game with `--lineup mixed`, `--lineup strong` or `--lineup split`,
add `--compare-native target/release/civvis_orders --reload`. After the
opening round the lab checks each active CIVVIS plan against that player's
saved strategy on every turn. It requires the same plans after loading and
compares every decision with the native worker using those strategies.
Split games skip the Firaxis seats. A lone CIVVIS rival in these three
lineups uses the adaptive strategy without a saved victory assignment.

Repeat with `--ruleset RULESET_STANDARD`, `--ruleset RULESET_EXPANSION_1`
or `--lineup split` to check the other rulesets and alternating opponents.
`--game-mode GAMEMODE_BARBARIAN_CLANS` plays with an [optional game
mode](#optional-game-modes). Give it several times to combine modes.
This check covers the opening while all computer players are alive.
Use a short run. Winning or eliminating a rival early makes the test
inconclusive.

### Try the planner in a private Hot Seat game on macOS

Use the same local game installation, lab prerequisites and matching worker
as the isolated check above. Keep Steam on the released version. Run the
following command from the repository root with your two local paths.

```sh
python3 tools/workshop_hotseat.py STAGE/content --compare-native PATH_TO_CIVVIS_ORDERS --turns 12
```

This experiment creates a fresh local table with two scripted slots. The
first uses the lab's stand-in for a person. The second plays Jack through
the staged planner in its own UI context. Both start at Prince on a Duel
Pangaea map with Online speed. Use `--seed` to repeat an opening. The check
accepts 2 to 40 rounds and requires the normal desktop and game locks.

The trial checks both seat changes every round and rejects a missed
decision, an action from the wrong seat or a fallback to the local scripts.
The planner receives only its own strategy and keeps out-of-sight plot and
city details at their last observation. The temporary home records the
decision stream so the lab can compare orders with the native worker and
verify the game's visibility, dispatch and follow-up receipts. Only the
summary leaves the temporary home.

When a scripted rival has ended its turn and a hidden diplomacy screen
still holds the game three seconds later, the lab asks that screen to
close. This is limited to its own lone reference from that turn, with no
open or queued session, a stopped transition and no other dialog. The
report lists the affected turns in `diplomacy`.

The experiment uses a synchronous planner. It cannot establish performance
for a game with people passing the keyboard.

With at least three rounds, add `--reload` to play the last two again. The
lab takes the penultimate autosave from that game and starts a second
temporary home with the same two slots. It calls the game’s Hot Seat loader,
checks the first round against the save, and repeats the observations and
order comparisons. Memory starts empty in this second home. Decisions can
differ across the transfer. Only the save digest goes into the report.

The scripts that stage the game and bridge the planner are outside the
Workshop package. The result is separate from release coverage. The
subscription's normal Hot Seat and network behavior stays unchanged.

### Check the trial set for one release

Run these checks on an idle Mac with Civ VI closed, from the checkout
that built the release. Keep a new directory for each build. For example,
set `stage` to the unpacked `CivvisRivals` directory. The first command
plays unmodified files. The remaining games also compare the actual
requests and dispatched rows against the native worker.

```sh
set -e
worker=target/release/civvis_orders
reports=$(mktemp -d)
play_civvis_trial() { python3 tools/workshop_trial.py "$stage" --turns 4 "$@"; }
compare_civvis_trial() { play_civvis_trial --compare-native "$worker" "$@"; }
play_civvis_trial --lineup split --reload > "$reports/plain.json"
compare_civvis_trial --map-size MAPSIZE_LARGE > "$reports/ranked.json"
compare_civvis_trial --map-size MAPSIZE_LARGE --live-rules > "$reports/experimental.json"
compare_civvis_trial --map-size MAPSIZE_DUEL --lineup forward --reload > "$reports/forward.json"
compare_civvis_trial --map-size MAPSIZE_DUEL --lineup siege --start-era ERA_INFORMATION \
  --map InlandSea.lua --reload > "$reports/edges.json"
compare_civvis_trial --ruleset RULESET_STANDARD --lineup siege > "$reports/standard.json"
compare_civvis_trial --ruleset RULESET_EXPANSION_1 --lineup siege > "$reports/rise.json"
python3 tools/workshop_coverage.py "$stage" "$worker" "$reports"/*.json
```

The summary requires both ranked draws, every named plan and experimental
profile, the three rulesets, both kinds of map edge, ancient and later
starts, a native comparison after reloading and an unmodified game.
It checks the hash of **all** staged files and of the worker used for
comparisons. Changing only the controller invalidates previous reports.
Keep the JSON from trusted, fresh runs. A timing run from an existing
opening cannot substitute for a new game.

The summary lists missing optional modes separately. With the DLC
installed, save one comparison per mode, plus one enabling them together,
in the same directory. Give the summary command `--require-modes` to
also fail on missing mode coverage. Each reload contributes another set
of observations. A dispatched row can still be refused by Civ VI.

## Locate a missed rival turn

Keep the affected game's Automation.log before another game replaces
it. On the computer with the log, run this command from a checkout.

```sh
python3 tools/workshop_pauses.py Automation.log
```

The command reads the local file and prints a summary. It omits board
positions, player names, paths and raw errors. Use `--trial` only for a
renamed test item. If there are no marked turn records, a native seat's
event history alone cannot explain another rival's timeout.

Check the line numbers in `notices`. A planner stop can occur after
several successful decisions. A seat-specific retry gives the earliest
turn to try again. Only a later opening decision for the same seat in
the same session fills `next_dispatch`. A fresh planner or a turn number
going backwards starts a separate session.

An `unmarked` turn opened without control passing to CIVVIS. A turn in
`still_marked` ended without returning control. An `unfinished` turn
has no matching close in this log. Check whether victory interrupted
the turn before attributing it to a stall. A missing timing record
leaves the duration unknown. Check `unreadable` for unmatched or
malformed receipts.

This report can read a partial log. Use the [complete game
check](#isolated-game-check-on-macos) to qualify a build.

## Timing the packaged planner

Each `tools/workshop_planner.py` report includes `planner_size`. It counts
the loader and generated Lua files in UTF-8 bytes, including the largest
file with Windows line endings. The build checks that size against the
largest script known to load in Civ VI. Steam's download size and the
size of the complete mod are separate measurements.

A fresh build records Lua timings in microseconds during the decision
comparisons. On macOS and Linux, `lua_cpu_us` measures CPU time. On native
Windows, Lua 5.1 uses the [Windows C runtime clock](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/clock),
so `lua_wall_us` includes time spent waiting. Find these measurements in
`workshop-reports/planner.json` from qualification or run the build command
above with `--refresh`. Each recording has one entry per Lua process.
Page loading is shared by that process's seats.
Each worker starts with the shipped Lua text (`loader: source`). Later
recordings start fresh processes with bytecode from the same Lua interpreter
and the same pages (`loader: bytecode`). Use the source samples for startup
timing. Only the temporary build directory holds the bytecode.
Each seat reports initialization, genome lookup, all decisions and its
slowest turn. A turn includes its replans. These are
short recorded samples, excluding rendering and the rest of the game.
Cache hits omit timing data. For a speed comparison, use paired runs.

Compare locally built stages on the same machine. Use a quiet host and the
same Lua 5.1 build for both scripts. On Windows put the native Lua
executable on PATH. A wrapper that starts a second process would report
only the wrapper's CPU time. Run from the root of a source checkout.

```sh
python3 tools/workshop_benchmark.py /tmp/old/content /tmp/new/content --pairs 3
python3 tools/workshop_benchmark.py /tmp/old/content /tmp/new/content --pairs 3 \
    --agent siege --events tests/fixtures/differential/live_mirror_midgame_events.jsonl
```

Each pair starts two fresh Lua processes. The first process alternates
between the old and new stage across pairs. A single changed order or frame
header invalidates the comparison. For the whole Lua process, compare
`replay_user_cpu_s` for user CPU time and `replay_wall_s` for elapsed time.
The loading, decision and turn fields end in `_cpu_s` on macOS and Linux
and `_wall_s` on Windows. The report also gives script size and median
paired savings. Positive percentages mean less time spent. Loading starts at the first
include. The first decision includes creating the seat. All observed frames
for one turn count together, including replans. A short fixture can start
or finish partway through a turn.

This isolates planner cost. The game also spends time drawing, collecting
the board, yielding between updates and executing moves. Verify the full
game separately with the [Single Player trial](#isolated-game-check-on-macos).
A replay measures decisions on recorded boards. It cannot measure a
change in win rate.

To time all computer seats on exactly the boards Civ VI sent them, save
the exchanges from a verified trial in a new private directory.

```sh
python3 tools/workshop_trial.py /tmp/old/content --turns 6 --reload \
    --compare-native target/release/civvis_orders --save-benchmark "$HOME/private-turns"
python3 tools/workshop_benchmark.py /tmp/old/content /tmp/new/content \
    --trial "$HOME/private-turns/game.jsonl.gz" --pairs 3
```

Each seat keeps its own planner in a shared Lua process. The benchmark
times seats in game order, including each replan. Both builds have to
reproduce every reply from the game. Use `resume.jsonl.gz` separately to
measure the fresh process after a reload. These files contain private
game state. Keep them local and share only the timing report.

The trial's `pace` shows both parts for every twenty turns, as the mean
seconds of one rival's turn: `board_s` up to its first board, `thinking_s`
in the planner, `orders_s` from an answer to the next board, `last_s` after
the last answer and `closing_s` from its end turn to the next player.
`work_per_s` is the planner's speed inside the game. It counts the same
work for the same turn on every computer. Trials run Civ VI's own clock at
three times its speed, and some waits end with that clock. Use `--clock 1`
for the waits of a person's game.

A rival builds its whole board again at every look of a turn, up to three
times. What would come out the same each time is kept from one look to the
next: Civ VI's names in CIVVIS's spelling, the tech and civic trees while their
rows are unchanged, and the sum of the plots in sight. A plan also ends
without beginning the next player's turn (`Game::close_without_a_next_turn`).
Before you merge a speed change, replay the recorded live games through the
old and the new program with `tools/live_decisions.py`. Every unit test can
pass while moves go missing.
