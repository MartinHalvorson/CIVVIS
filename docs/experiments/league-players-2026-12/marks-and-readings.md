# Marks written before play, and each reading

In the order written, times in PST. Corrections are left where they were made.

# Free and paid trade routes (written 2026-12-29, before any game)

Question: top CPL players run about 14 trade routes by turn 62 (a Commercial Hub first in every city,
then a Trader). Our live seat has capacity 1.3 at turn 60 and 3.0 at turn 100 (160 games). Is that worth wins?

- base  2ee2acfc7c : main at 2911ec6b47
- free  9bfd162ae1 : from turn 20 each city without Market or Lighthouse brings one slot, Traders are handed out. A ceiling, not a rule.
- paid  6359b974b1 : Currency right after Writing; every calm city claims a Hub or Harbor, then its Market or Lighthouse, before the Campus.

Maps: 300 Deity mixed (diplomatic target) from 995300000, 200 King Science from 995400000. Same maps in all arms. `--games` as in runs.txt.

Marks, set now:
- FREE is worth pursuing only at +15 of 100 wins or more on Deity or King (paired z >= 3). Under that, close the whole idea.
- PAID is a candidate only at paired z >= 2.5 on wins pooled over both tables, and then needs fresh maps before any claim.
- Read also: trade capacity and routes at t60/t100, Production, Science, population at t100, alive at t100. They explain; they do not decide.
- No reading before all three arms are complete.

## League table (added 23:25, before any game of any arm had been played)

The user's target is CPL players: ten seats, Prince, no bonuses. Commit in cpl.sha: two switches, each dealt to each seat by a coin,
`hub-for-every-city` (a Hub or Harbor claim in every calm city, before the Campus) and `currency-follows-writing`.
600 games, 6,000 seats, seeds from 995600000. One standard error of a main effect is about 0.8 of 100 (base 10).

- Fires at all: trade capacity at t60 and t100 must differ by at least 0.5 between hub on and off, or the test says nothing.
- A switch is a candidate at z >= 3 on wins, then needs a second set of fresh maps. Below z 2: closed at this table.
- Economy marks (Production, Science at t60/t100) explain; they do not decide.

## The first free arm is void (2026-12-30 00:30)

Read at 00:22 with all three arms complete. `free` had trade capacity 1.2 at t60 against 1.3 in base: it changed the seat's private
planning board, which is rebuilt every turn, so nothing reached the game. Its wins (149 to 153, 83 to 80) say nothing about free routes.
PAID did reach the game, weakly (capacity +0.1 at t60 and +0.5 at t100 at Deity, +0.5 and +1.1 at King): 232 to 237 wins of 500,
z +0.45. By the mark set above it is not a candidate.

New arm `free2`: the same rule (a slot for every city from t20, a Trader for every empty slot, at most two a turn), now in the engine.
Same maps, same base, same mark: +15 of 100 on Deity or King with paired z >= 3, else the idea is closed.
Gate before it plays: 12 maps of each table to t60 must show capacity at least 2 higher and routes at least 1.5 higher than base.

## Free arm read (2026-12-30 01:46)

free2 reached the game (capacity +4.0 at t60 at Deity, +4.2 at King). Wins: Deity 149 to 173 of 300, +8.0 of 100, z +2.40 (below the mark);
King 83 to 114 of 200, +15.5 of 100, z +4.28 (passes, just). So by the mark the idea is worth pursuing, at King, where about 4 free routes
from t20 are worth 15 of 100: about 4 a route before any cost.

Bound for a real rule, set before the census below is read: on 40 King maps to t80 the strong form (Pottery, Writing, Currency first; a hub in
every city) must add at least 1.0 route at t60 and not lower Production at t80. If it cannot, trade is closed for the paid case too.

## Strong form read (2026-12-30 01:53): below its bar, closed at Deity and King

40 King maps, same maps as base: capacity +0.9 at t60 and +1.6 at t80; routes +0.5 at t60 (bar 1.0) and +1.3 at t80; Production -0.3 at t60 and
+2.2 at t80 (z +0.5); Gold +6.5 at t80. Deity, 40 maps: routes +0.3 at t60 and +0.4 at t80, Production -1.6 at t80. The slots open late: the
hub, its Market and then the Trader take until about t70. War holds the front cities (15-24% of city-turns), and at Deity one city in seven has
no free district slot. The ten-seat table is decided by its own run.

## Strong form at the ten-seat table: pilot (2026-12-30 02:10, before any of it is played and before `cpl` is read)

Local build of `ad3f3a9690` with Currency as a goal of its own (Pottery, Writing, Currency first; patch in strong.patch). Both switches dealt by a coin
to every seat, 200 games, seeds from 995700000. It reads the economy, not wins: one error on wins is 1.4 of 100.
Go to a full run on fresh maps (z >= 3 on wins) only if, with the hub switch on, capacity at t60 is at least 0.5 higher and Production at t100
is not lower by z -2 or more. The Currency switch is read the same way on Production and Science at t100.

## Government Plaza early, priced free (2026-12-30 02:20, before any game)

Why: every top player's explained game has it as an early district ("some players delay the Gov Plaza way too much"). Our 151 recorded real
games to t100: Plaza first seen at a median t68, first building of it t107, 59 never got that building. It costs 15 Production base at Online, the Hall 75.
Arm `plaza`: the engine finishes the Plaza, then the Ancestral Hall, the turn a city may build them (district slot, civic and government still needed).

- Fires: at t60 the gifted seats must have the Plaza at least 30 points more often and a tier-one building at least 30 points more often than the others.
- Deity 300 + King 200, same maps as base. Because the real thing is cheap, the mark is pooled z >= 2.5 on wins, not +15.
- Ten-seat table, 200 games, seeds from 995800000, half the seats by a coin inside each game: z >= 2.5 on wins.
- Either one passes: write a real, paid rule and test THAT on fresh maps at z >= 3. Neither: closed.

Arm `routes` at the ten-seat table, 200 games, seeds from 995850000, half the seats: z >= 3 on wins, else trade is closed there too
unless `cpl` itself passes.

## Strong form at the ten-seat table: pilot read (2026-12-30 02:20)

200 games, 2,000 seats, output in the session log; numbers copied to cpl-strong/. See the decision under it.
- Hub in every city: capacity at t60 +0.31 (bar 0.5), so NO full run. +1.33 slots at t100, Production there +0.9 (z +0.1), wins +1.4 of 100 (error 1.5).
  t60 Science -1.1 (z -2.6).
- Currency first: capacity at t60 +0.57, Production and Science at t100 level (z -0.2, +0.4), t60 Science -1.8 (z -4.1), wins -0.4 (error 1.5).
  The written gate would let it through; I stop it by judgement, because nothing it buys shows in the economy by t100 or t150.
- So 1.3 more routes at t100 bought no Production at this table. `routes` (free, by coin) says whether even free ones pay here.
Our seat at this table: t60 6.6 cities, 100 Production, 32 Science, 3.9 slots; t100 10.4 cities, 408 Production, 136 Science, 7.7 slots.

## League table read (2026-12-30 02:47): both switches closed

600 games, 6,000 seats. Hub in every city: wins +0.16 of 100 (error 0.86, z +0.18). Currency after Writing: +0.03 (error 0.84, z +0.03).
Slots at t60 +0.44 and +0.45, just under the 0.5 the dose check asked for; at t100 +1.58 and +0.17. By itself the check at t60 is missed by a
hair, so read it with the strong pilot above (+0.31/+0.57 at t60, no gain either). Production at t100 +6.7 of 403 (z +1.9) for the hub switch,
Science -1.5. A gain above about 2 of 100 is ruled out for this form.
Winners against their own table at t60: Production +0.7 to +1.0 standard deviations for Science and Culture wins; Faith +2.8 for Religious ones.
600 wins: Science 369, Culture 141, Religious 81, Diplomatic 9; median turn 154.

## Free early Plaza read (2026-12-30 02:50): under its marks, closed

The gift arrived (Plaza at t60 0.99-1.00 of seats against 0.56-0.69; a tier-one building 0.97-1.00 against 0.00-0.44).
Deity 149 to 165 of 300 (+5.3, z +1.80), King 83 to 91 of 200 (+4.0, z +1.34), pooled +4.8 of 100 (error 2.1, z +2.24; mark 2.5).
Ten seats: 10.8% v 9.2%, +1.84 of 100 (error 1.50, z +1.23; mark 2.5). Economy up everywhere: Production at t100 +3.6 of 76, +11.4 of 137, +35 of 407.
Part of that is the gift itself, about 90 Production. The decider already claims the Plaza and its building on every lane
(`plaza-serves-the-scientist-3`, armed; self-play +1.35 of 100, z +18.6), so what is left to win is 10-20 turns of timing. No new rule.

## Free routes at the ten-seat table read (2026-12-30 02:50): passes

200 games. Slots at t40 5.8 v 1.1, at t60 8.4 v 3.6. Wins 13.7% v 6.3%: +8.31 of 100 (error 1.39, z +5.96; mark 3).
t60: Production +23.7 on 99, Science +7.8 on 33, Culture +7.7 on 32, people +4.2 on 32. t100: Production +99 on 399, Science +39 on 135.
So early routes are worth much here, about 1.7 of 100 for each; the paid form that brought +0.3 at t60 and +1.3 at t100 won nothing.
What is open is only the price: a cheaper or earlier way to the same slots.

## Lock district prices early (`CIVVIS_EXP=price`), marks set 2026-12-30 before any game

Herson places a district the turn the slot opens, then goes back to the Settler, because a district's price is frozen when it is placed and
rises with the tree (base x (1 + 9 x progress)). No rule of ours does it. Free form in the engine: a city with an open district slot pays the
LOWEST price each unlocked specialty district had since that slot opened. It is the most that placing early can save, and costs our side nothing
(the tile stays worked, no commitment to a kind or a site).
- Fires: mean price paid per specialty district by t100 at least 10% under the price of the day. Under that, closed without a full run.
- Passes: Deity 300 + King 200 pooled z >= 2.5 on wins, or ten seats 200 games (seeds from 995910000) z >= 3.
- Passes -> write the real rule (place, then return to the item in hand, same turn), fresh maps, z >= 3 to ship. Neither -> closed.

## Locked district prices read (2026-12-30 03:15): closed as a single rule

The lower price was paid (59 for 66 at Deity, 63 for 72 at King, 74 for 83 at ten seats). Deity 149 to 151 of 300, King 83 to 90 of 200, pooled
+1.8 of 100 (error 2.1, z +0.86; mark 2.5). Ten seats 11.4% v 8.7%, +2.96 (error 1.52, z +1.95; mark 3). Production at t100 +16 of 405 there (z +2.7).
It is the most early placement can save, so a real rule would give less. May be part of a package; not worth a rule alone.

## First Golden Age, and Herson's opening as a package; marks set 2026-12-30 03:30 before any game

Under league rules (12 seats, `civvis ffa`) none of our measured seats was golden at t30-t60, about 1 in 10 of the whole field. Herson plans for it
(two Scouts, villages, Pen Brush and Voice). Free form: `golden` = era score is at least the golden threshold when the Ancient era ends; the seat
picks its own dedication. Earlier: a given first Golden Age with Monumentality at Emperor, 6 players: 13 to 14 of 120; duels 31 to 50 of 200.
Arms: A `golden`; B `golden,plaza,price` (all free: his opening without the routes).
- Fires: gifted seats golden at t40 at least 60 points more often.
- A passes: Deity 300 + King 200 pooled z >= 2.5, or ten seats 200 games (seeds from 995920000) z >= 3.
- B passes: the same marks (ten seats from 995930000). B alone passing -> write the three real rules and test them TOGETHER on fresh maps, z >= 3.
- Two arms, so a pass near its mark is repeated on fresh maps before it is called one. Neither -> closed.

## First Golden Age and package read (2026-12-30 04:00): golden closed, the package passes at ten seats only

Golden alone (gift arrived: 1.00 at t40 v 0.01-0.12): Deity 149 to 162, King 83 to 79, pooled +1.8 (z +0.86); ten seats -1.43 (error 1.49). Closed: it
moves the golden age a seat gets at ~t70 anyway (0.87 of others at t80) forward, and the next one is dearer.
Package `golden,plaza,price`: Deity 149 to 159, King 83 to 93, pooled +4.0 (z +1.77; mark 2.5) no pass. Ten seats 12.6% v 7.3%, +5.82 (error 1.49,
z +3.92; mark 3): PASSES there. Sum of the three alone there: +3.4.
Next, as written: real rules. The golden part is dropped (it lost alone). The price lock costs a seat almost nothing, so it comes first; the Plaza
gift was ~90 Production, which a real rule must pay.

## Real rule `district-price-locks-early`: marks set 2026-12-30 04:20 before any game

After every production writer, a city with an open specialty slot places the scorer's best district (value over 0, tile not worked) and orders the
item in hand again. No free thing. The free gift was worth +3.0 at ten seats (z +1.95) and +1.8 pooled (z +0.86), so a pass is unlikely from
wins alone on 200 games; the ten-seat run is therefore longer.
- Fires: price paid per specialty district by t100 at least 5% under the same maps without it, and districts FINISHED at t100 not lower (z > -2).
- Ten seats, 600 games from 995940000, the switch dealt to half the seats: z >= 3 ships it (after the usual regression checks), 2 to 3 -> another 600
  fresh games and both together must reach 3, under 2 -> closed.
- Deity 300 + King 200 against `base`: must not be lower by z -1.5 or more.

## Real price-lock rule: four versions on small checks (2026-12-30 04:20)

Same 30 King and 30 Deity maps to t100, and 24 ten-seat games. Ten seats, Production at t100: v1 (scorer's best district) -93 (12 games), v2 (the
district built next) -64, v3 (waits for Currency) -52, v4 (and builds it next) -50, of ~413; all z -2.7 or worse. Prices do fall 5-11%. The slot is
spent before the Industrial Zone is known (4.7 v 5.5 a seat at t100 in v2). STOPPED at ten seats: no 600-game run.
Deity and King: v2 population +3.8 of 25 and Production +5.7 of 64 at Deity t80, Science +8.6 of 77 at King t100; v4 weaker. 30 maps, picked after
looking, so not evidence. Exploratory full arms, v2 and v4, on the 500 base maps. Two arms: pooled z >= 2.5 on wins sends ONE of them to 500 fresh
maps, where z >= 3 ships it for tables with barbarians. Else the idea is closed everywhere.

## District projects for early Great People; marks set 2026-12-30 04:35 before any game

hon (top league player): at Online a district project pays full Great Person points while Great People cost half, so it buys them ~4 times as cheaply as at
Standard. Engine, checked against logged games: a project costs 12.5 x (1 + 14p), pays floor(10 x (1 + 7p)); at p = 8% that is ~27 Production for 15
points, and a Classical person costs 30, a Medieval 60. Our ten seats started 4 projects before t60 in the one journalled game.
The question is the exchange: is Production worth more as points than as a build? Two gifts of the SAME Production, every 6 turns from t30 to t100:
- `gpp`: the points of one project, in the class (merchant, scientist, engineer) whose district stands and whose person is nearest.
- `prod`: that project's price as Production in the capital, on the same turns and by the same test.
Ten seats, 200 games each, SAME seeds from 995960000 and the same coin, so the seats pair one to one.
- Fires: gifted seats hold at least 2 more Great People by t100 under `gpp` than without.
- `gpp` against `prod`, seat by seat: wins z >= 2, or Production + Science at t100 both up with z >= 3 -> write the rule (a city runs a project when it
  brings a useful person within reach) and test it on fresh maps at z >= 3. Neither -> closed at ten seats. Deity and King only if it passes.

## Real price-lock rule on 500 Deity and King maps read (2026-12-30 04:40): closed everywhere

v2: Deity 149 to 150, King 83 to 73, pooled -1.8 of 100 (error 2.3, z -0.77). v4: 149 to 149, 83 to 85, +0.4 (error 2.4, z +0.17). Mark 2.5.
Prices fell 5-8% as meant; Science at t100 +2.5 to +8 (z 2.5 to 5), Production level, people and Amenities a little lower. No fresh maps.

## Projects for Great People read (2026-12-30 04:55): closed at ten seats

200 games each, same seeds and coin, 9,519 gifts of mean price 61 (about 9 a seat, ~565 Production t30-t100).
- Fires: 7.36 Great People a gifted seat by t100 against 4.63 without (mark: 2 more).
- `gpp` against `prod`, 1,027 seat pairs: wins 9.8% to 10.7%, +0.54 of 100 (error 0.88, z +0.61; mark 2). Production t100 -1.0 (z -0.4), Science -1.2 (z -1.2).
  Neither mark met: a project is worth what a build of the same price is worth. No rule, no Deity/King run.
- Side reading, not marked beforehand: `prod` against the seats without it -0.38 (error 1.57); `gpp` +1.62 (error 1.52).
  So ~565 plain Production in the capital over t30-t100 bought no measurable wins, and the package's +5.8 cannot be put down to its ~330 Production by amount alone.

## Free Inquiry with the doubling cards: looked at, not tested (2026-12-30 05:20)

24 ten-seat games: at t60 none has it, at t80 138 of 240 seats do. Their hubs' own bonus is 12.7, Town Charters is held by 52%. A seat without it misses ~13-16
Science and Gold a turn for the rest of one age, ~200-250 in all. The engine already pays the doubled bonus. Too small to see in wins: no run.
Magnus's Food on incoming routes: 3.2 of 3.5 routes at t60 already end at home, so ~6 Food a turn: no run.

## Where help lands: the capital or the smallest city; marks set 2026-12-30 05:20 before any game

Free routes (Food, Production and Gold in many cities from t20) win +8.3 of 100 at ten seats; ~565 Production in the capital over t30-t100 wins nothing.
Top players use internal routes to start new cities. Same gift, same turns and test as `prod`, SAME seeds from 995960000 and coin, 200 games each:
- `prodnew`: the Production goes to the city with the fewest people (the newest of equals).
- `foodnew`: as much Food goes to that city.
Each against `prod`, seat by seat. Mark z >= 2.5 on wins (two arms) AND against the seats without it at least +4 of 100 with z >= 2.5
-> where help lands is a lever: look for what the AI itself can redirect (which city its Traders start from, what Gold buys and where), marks first, fresh maps.
Neither -> this explanation of the routes' gain is closed.

## Where help lands read (2026-12-30 05:40): closed

200 games each, 1,027 seat pairs against `prod` (capital).
- `prodnew`: wins +0.10 of 100 (error 0.83); against the seats without it +1.40 (1.47). `foodnew`: -0.30 (0.80); +0.29 (1.48). Marks not met.
- The economy did move, then washed out: `prodnew` against no gift at t100 Production +33 of 410, Science +11 of 138 (z ~5); at t150 +20 of 889 (z 1.3), +20 of 429 (z 1.6).
  Production in the smallest city beats the capital by 16 Production, 6 Science and 1.2 districts a turn at t100; nothing is left of it at t150.

Side reading over the six ten-seat gifts (not marked beforehand): Production lead at t60 / wins: routes +24% / +8.3; package +15% / +5.8; smallest city +3% / +1.4;
Food +4% / +0.3; Great Person points +1% / +1.6; capital +1% / -0.4 (errors ~1.5). Next: what sets a seat's Production at t60 that the AI itself decides.

## What early Production is best spent on; marks set 2026-12-30 06:11 before any game

Only leads of +15% Production at t60 have won at ten seats, so screen on that number first. On turns 14, 20, 26 and 32 a gifted seat gets the price of a
Settler that turn (left-over carried), spent for it, with every real side effect (a Settler takes a citizen and raises the next price):
- `inv_prod`: into the capital's current build, i.e. what the AI does with it by itself.   - `inv_settler`: a Settler.
- `inv_builder`: Builders.   - `inv_build`: Monuments, then Granaries, in the biggest city that lacks one.
60 ten-seat games each, same seeds from 995930000 and coin. Read seat by seat against `inv_prod`: Production at t60, then t100.
- An arm at least 5 Production ahead at t60 with z >= 3 and not behind at t100 -> the AI spends too little on it: 200 games for wins, then a rule.
- None -> the AI's own early spending is as good as any of the three, and the opening is closed as a source.

## What early Production is best spent on, read (2026-12-30 06:26)

Against `inv_prod`, seat by seat, 60 games: Production at t60 / t100: Settlers +8.1 (z +7.0) / +24.6 (z +4.5); Builders -2.1 (z -2.0) / +2.2;
Monuments and Granaries -5.8 (z -4.5) / -7.4. Value given a seat: 322 plain, 343 Settlers, 279 Builders, 222 buildings (cities that had them all), so the last two are
read with that in mind. SETTLERS PASS the screen (mark +5 with z 3, not behind at t100). Next as marked: 200 fresh games for wins, `inv_settler` and `inv_prod`,
seeds from 995900000. Mark set now, before play: `inv_settler` over `inv_prod` in wins, seat by seat, z >= 2; the economy lead must repeat (t60 +5, z 3).

## The Settler switches we already have, at ten seats; marks set 2026-12-30 06:27 before any game

Nine switches, each on in half the seats at random, every other rule as shipped (checked), 120 games = 1,200 seats, seeds from 995890100:
off today: no-city-limit, settle-sooner, good-land-lifts-the-city-target, growth-to-settle, settler-factory-coordination, settler-before-the-navy;
on today: settler-backlog-brake, settler-brake-counts-the-wanderer, science-campus-before-repeat-settler.
Read on against off inside each table. Mark: Production at t60 +3 or more with z >= 3, and not behind at t100 -> that switch (its better state) goes to 300 fresh
games for wins at z >= 2.5. If none passes: write one new rule, a Settler in place of what the capital builds at t12-t36, on the same marks.
(no-city-limit bought no wins on six-player maps, 2026-12; it is here because the ten-seat table has more land and no barbarians.)

## Settlers against plain Production, wins, read (2026-12-30 06:53): PASSES

200 fresh games, 1,003 seat pairs: wins 13.7% to 15.8%, +2.23 of 100 (error 0.88, z +2.53; mark 2). Production t60 +7.9 (z +12.8), t100 +31.2 (z +9.7), t150 +15.0 (z +1.3);
Science t150 +31.9 (z +3.3). Value given ~343 against ~322, so ~6% of it is price. Against no gift: Settlers 15.8% v 4.2%, plain Production 13.7% v 6.3%.

## What the early cards' delay costs, priced free; marks set 2026-12-30 07:00 before any game

At ten seats Settlers take 91% of Production at t8-t14, 63% at t15-t21, 45%, 38%, 28% at t36-t42, a Settler is in a queue on 81-92% of turns: a rule could move
only the rest, worth ~+1 of 100. But ~320 Production at t14-t32 is worth +7 to +12, so look for early Production itself. Free gifts, from the turn a beeline could reach:
- `colo`: +50% of a city's Production while it trains a Settler, from t20 until the seat holds Colonization (Early Empire) itself; ends t60.
- `urban`: +1 Production a city from t10 until the seat holds Urban Planning itself; ends t60.
Arms: `colo`, `urban`, 100 ten-seat games each, seeds 995870000, coin. Logged: Production given a seat, and the turns the cards really came.
- Production at t60 against the seats without it +5 or more with z >= 3 -> look for the rule that gets the card sooner (civic order, slot order), marks first.
- Less -> that card's timing is closed at ten seats.

## The nine Settler switches read (2026-12-30 07:02): none passes

120 games. Production at t60, on against off: best science-campus-before-repeat-settler +2.5 (z +1.9, already on), settle-sooner +2.3 (z +1.8); marks were +3 and z 3.
no-city-limit: cities t60 -0.4 (z -5.5), t100 +2.3, Science t100 -12 (z -4.4), wins -3.5 of 100 (error 1.8, z -1.9): leave it off.
A Settler is already in a queue on 81-92% of turns t8-t42, so the "new rule" of the marks could move only the rest, ~+1 of 100: not written; early cards first.

## What the early cards' delay costs, read (2026-12-30 07:12): closed

100 games each. `colo` (69 Production a seat): t60 +4.8 (z +3.3), just short of +5; wins 11.8% v 8.2%. `urban` (55 a seat): t60 +5.4 (z +3.8), passes; wins 9.4% v 10.6%
(errors ~2). The pass sends it to "look for the rule". What a rule can reach, from 980 seats without a gift, t10-t48: 22 Production a seat while God King is held (most of it before
the pantheon it pays for) and 18 while another card is held, most after t30. Early Empire is known at t26 (t24-t32), Colonization held at t28. So 40 at the very most,
~+1 of 100: no rule. The card timing is closed at ten seats.

## A free seat at a table of ten: build first instead of racing for Culture (written 2026-12-30 07:20, before play)

Found in rows already played, goals dealt at random: `production` won 265 of 1132 (23.4%), `civvis` (free) 65 of 1144 (5.7%), 52 of those by Culture; in the random-genome
batch of 12-30, 22.5% of 8612 v 10.8% of 8769. Alone at its table a production seat won 33%, with one more 22%, with two more 17%.
Test: 200 fresh maps (996000000-), shipped rules, the same tables twice; only the seats dealt `civvis` play `production` instead (`--target-mix` with its first entry swapped).
Mark: those seats' paired wins at least +8 of 100 with z 3 or more -> write the rule on current main, and test THE RULE again on other maps, at 8, 10 and 12 players.
Under +4: the crowding eats it, stop.

## The rule itself: `big_table_builds_first` (written 2026-12-30 07:25, before play)

Branch free-seat-builds-first (draft #13018), on main 98ed099f6d. A free seat of 8+ players on level terms whose opening would be Culture (`culture`), or Culture or
Diplomacy (`both`), plays ProdMaxxer's plan. Both tables ten seats, maps 996100000- and 996200000-, 200 games an arm, arms off / culture / both on the same maps:
- MIXED (goals dealt evenly, ~1.25 free seats a game): is one free seat among strangers better? Mark: +8 of 100, z 3.
- OURS (21 of 28 seats free, the rest strangers with a goal): does a table of our own computers stay as hard for an outsider? The rule may crowd itself out. Mark: strangers
  must not win more than now (+2 of 100 or less). `both` is chosen over `culture` only if it beats it on MIXED by +2 or holds strangers lower by 2 on OURS.

Swap test read (07:25): 200 games, 242 free seats: 5.8% -> 21.5%, +15.7 of 100 (error 2.8, z +5.6). Every other seat 10.6% -> 8.4%. PASSES.

MIXED read (07:47, 195 of 200 games): culture 4.7% -> 20.7%, +15.9 of 100 (error 2.6, z +6.2) PASSES; `both` the same to a decimal, so `culture` stands unless OURS says otherwise.

## Other tables the rule reaches (written 07:50, before play; standard rules with barbarians, off v rule on the same maps, goals dealt evenly, 150 games an arm)
S8: 8 players 84x54 12 city-states, every victory. S12: 12 players 106x66 18 city-states, every victory. S8C and S10C: Religion and Diplomacy closed (8; and 10 on 96x60, 15).
Mark for each: free seats' paired wins above 0 by z 2 or more, or the rule leaves that lobby out. (An older test expects Culture at 8 players with both closed.)

MIXED, final (07:48): 200 games, 237 free seats: 4.6% -> 20.3%, +15.6 of 100 (error 2.5, z +6.2). Others 10.7% -> 8.6%. PASSES.
07:49: a real Civ VI game (another session's, since 07:27) is on this Mac: my local runs ours_* and s8_* are paused (SIGSTOP) and all five tables play on GitHub instead,
main 98ed099f6d against the rule's commit 5ee510e672, 200 (OURS) or 150 games each. The local part-files are not used for the verdict.

## Giving up a race at a big table: Science, not Culture (written 07:56, before play; draft #13031, never merged as it stands)
Found in rows on disk (ten seats, by the board at t125): seats assigned Science that had more Culture than Science by then 968 of 1130, 6.6% won; those still on Science 162, 54.3%
(leaders stay, so this is not the effect). Domination 1000 of 1128 on Culture, 4.4% won. `leave_a_trailing_science_race` was measured with 3-6 players; the conquest hand-over at 8 on 12-24
(Culture 49 of 266 v Science at t125 10 of 283), before Culture was made harder (#11413).
MIXED ten seats, 200 maps from 996700000, on GitHub, three commits: main 368f97d027 / `stay` 897a99b83a (Science seats stay, stalled conquest -> Science at t75) / `name75` 7becba91ac
(build-first seats name Science at t75, not t120).
Marks, on the same maps: Science seats +6 of 100 at z 3 -> they stay. Domination seats +5 at z 2.5 -> Science. Build-first seats at t75: +5 at z 2 -> repeat on new maps before believing it.
Each is judged on its own seats only. Whatever passes gets a branch of its own.

## The rule beside named players (written 09:12 12-30, before play; #13018 at cef51685c8 v main 5995926300)
Since #13000 a free seat at a table that announces its line-up opens on Diplomacy beside any named player, so the first version never fired there. gene_screen announces nothing (its rows stand for games with a person in them). The new version also takes the seats whose place deals them Culture and which the line-up sends to Diplomacy.
clock_export, field roster, ten seats, Prince, every victory open, line-up announced, same maps in both arms.
- MIX: 200 maps 997000000-, each seat drawn evenly from jack and seven named (327 jack seats). Pass: jack seats' paired wins > 0 at z >= 2.
- CHAL: 150 maps 997100000-, eight jacks and two named. Pass: the named seats win no more than 2 per 100 seats more than on main. If MIX passes and CHAL fails, the rule applies only where named players are the majority, and that needs fresh maps.
- Watch: score-at-cap endings and the mean last turn (not marks).

### Added 09:13 12-30, before any row of the named tables is back
Another session's 100 ten-seat games (~/civvis-runs/2026-12-30-veto/10-cult10-*.jsonl, line-up announced): free seats 17 -> 32 of 165 with #13000, nearly all on Diplomacy. So 19%, not 5%, is what the rule has to beat beside named players. The marks above stand: judged on the free seats' own wins, same maps, against main with #13000. If MIX fails, the named part (was_sent_off_culture) comes out and the rule keeps to tables without a line-up.
NODIP: Diplomacy closed, the other five open, 150 maps 997200000-, ten seats drawn as in MIX. Arms: main (free seats on Culture), rule (build first), science (free seats told Science from turn 1, what #13051 would do). Pass for the rule: paired wins over main > 0 at z >= 2, and not below science by more than 1 error.

### Two different ten-seat games (written 09:14 12-30, before any GitHub row is back)
The league table (gene_screen --table-mix cpl = Game::new_ffa_practice: CplPractice rules, simultaneous turns, no barbarians) was won 0 to 5 of 200 times by Diplomacy in four batches and ends about turn 155 (corrected 10:20: "140" was one game). A standard ten-seat board (clock_export) ends about turn 163 and Diplomacy wins 41 of 100. MIXED and OURS were league tables only; s8, s12, s8c, s10c, MIX, CHAL and NODIP are standard boards.
Decision rule: each kind stands on its own tests. If the standard boards fail, the rule keeps to the league's rules (BaseRuleset::CplPractice), where it passed on two sets of maps. A standard size ships only if its own batch passes.

## Result: giving up a race at a big table (read 10:10 12-30; 200 league maps 996700000-)
Science seats that stay 36 -> 59 of 281 (+8.2, z 3.3) PASS. Stalled conquest to Science 6 -> 25 of 251 (+7.6, z 4.0) PASS. Build-first naming Science at t75 65 -> 83 of 241 (+7.5, z 2.7) PASS, to be repeated.
Paid by: production seats 65 -> 37 in the stay arm (more rivals in the space race), score, diplomatic. The first two were played together. Reader: read_goal.py.

## The three together, on fresh league maps (written 10:10 12-30, before play; draft #13031)
Commits: A main 5995926300 / B rule + stay 5edddb9458 / C the same + t75 a26597a6da. All at 8 players or more on level terms. 200 league maps 996800000-, the usual mix of eight goals.
- Repeat of stay: Science seats B v A > 0 at z >= 2, Domination seats B v A > 0 at z >= 2.
- Repeat of t75: seats that build first by goal, C v B > 0 at z >= 2. Free seats C v B are read too (same plan), no mark.
- Free seats C v A > 0 at z >= 3 (they were +15.7 and +15.6 with the rule alone).
- D = C with the free entry of the mix told Science from turn 1 (it stays now). Free seats' chairs, C v D: whichever wins by z >= 2 is what a free seat should do; closer than that keeps building first. This also says how the league player (src/ffa) should open.
- Standard boards, line-up announced: C on the MIX tables (997000000-) v the main arm: the moonshot, siege and foundry seats. Each goes to standard boards only at > 0 with z >= 2; otherwise it keeps to the league's rules.

## The five tables read (10:25 12-30, all games back, rule 5ee510e672 v main 98ed099f6d)
OURS (league, 200): free 6.3 -> 10.2 (+3.9, z 7.0); strangers 20.7 -> 9.4 (-11.3, z -7.0). PASS.
S8 every victory: +1.4 (error 2.3, z 0.6). FAIL, left out. S12: 6.2 -> 16.0 (+9.8, z 4.5) PASS. S8C: 5.0 -> 20.5 (+15.5, z 5.0) PASS. S10C: 4.5 -> 15.6 (+11.2, z 3.9) PASS.
Scope from here: 8 players or more with Religion and Diplomacy both closed, else 10 or more.
S10 (written before play): standard ten-seat board, every victory open, no line-up, 150 maps 996550000-, same two commits. Free seats' paired wins > 0 at z >= 2, or a standard ten-seat table with Diplomacy open is left out (the league's own rules stay in: MIXED twice and OURS).
Seen, not tested: at standard boards of 8 and 12 a seat told to play for Diplomacy won 37-39% and 22-27%, free seats 11% and 6% (goals dealt at random).
10:27: #13018 now at b27f752fc9: from 10 players, or 8 with Religion and Diplomacy closed; only games that start before the Medieval era. MIX, CHAL, NODIP (ten seats, played at cef51685c8) and COMBO play the same under it.
10:29: arms C and D are played at 2cc1b39ef6 with --trace, which is a26597a6da plus a record of when each technology, Spaceport and launch came (reads the board only). No row of COMBO was back.

## NODIP read (10:37 12-30, 150 maps, ten seats, line-up announced, Diplomacy closed; reader read_named.py)
Free seats: main 1.1% / Science from turn 1 11.0% / rule 17.9% of 263. Rule v main +16.7 (error 2.2, z 7.6); rule v Science +6.8 (error 2.4, z 2.9). PASS on both marks. (SwingVote, whose race is closed there, chooses as a free seat: 0.6 -> 13.9.)
The Science arm still leaves for Culture as on main; the version that stays is arm D of COMBO.

## Against Science, on a main that has #13051 (written 10:38 12-30, before play)
#13051 merged at 10:26: beside a named player a free seat now opens on Science where Diplomacy is closed. main 93c37b0cd0 v the rule merged onto it 94407383e0; clock_export, line-up announced, Prince, seats drawn evenly from jack and seven named.
- N10: ten seats, Diplomacy closed, 150 maps 997300000-. N8: eight seats, Diplomacy and Religion closed, 250 maps 997400000-.
- Pass, each by itself: free seats' paired wins over main > 0 at z >= 2. A lobby that fails keeps Science beside named players (the rule then stays out where the line-up says Science), and keeps building first only where nobody announces a line-up (S8C, S10C passed there).

## MIX and CHAL read (10:49 12-30): the named part FAILS where Diplomacy is open
MIX (200 maps): free seats 24.5% -> 16.2% of 327 (-8.3, error 2.1, z -3.9). FAIL. SwingVote 20.0 -> 29.4: it takes the Congress they leave.
CHAL (150 maps): named seats 7.7 -> 6.7 (-1.0, z -0.5), free +0.2: inside its mark, but MIX decides. SwingVote alone there 2 -> 16 of 42.
So as written: beside named players with Diplomacy open a free seat keeps Diplomacy. The rule stays for seats that the line-up sends to Science (Diplomacy closed), if N10 / N8 pass.

## COMBO, standard boards read (11:09 12-30, MIX tables, all changes a26597a6da v main)
moonshot 6.9 -> 19.3 of 233 (+12.4, z 5.1) PASS; siege 0.0 -> 11.5 of 260 (+11.5, z 6.3) PASS; foundry 17.2 -> 11.0 (-6.2, z -2.3) FAIL: t75 stays off standard boards. Against the rule arm alone the same: +10.7, +11.2, -3.1.
League B alone (A not back): Science seats 24% of 252, Domination 9%, build first by goal 10%, free (build first, t120) 9%. So beside Science seats that stay, building first may no longer be the best a free seat can do: arm D decides, and #13018 waits for it.

## S10 read (11:29 12-30, standard ten seats, every victory, no line-up, 150 maps)
Free seats 6.3 -> 14.9 of 175 (+8.6, error 2.7, z 3.1). PASS. Others 10.5 -> 9.4. So without a line-up the rule holds at 10 and 12 standard, 8 and 10 with both closed, and at the league's table.
#13090 (stay, stalled conquest to Science, from ten players) at 032fd1892d: every check of a draft passes.

## COMBO C and D read (11:39 12-30, league table, 200 maps; A not back)
Free chairs, same maps: build first naming Science at t75 (C) 11.6% -> Science from turn 1 and staying (D) 19.2% of 276 (+7.6, error 2.1, z 3.7). Against build first at t120 (B) 9.4% -> 19.2% (+9.8, z 4.5).
So once Science seats stay, #13018's build-first opening is the weaker plan at the league table. It must not ship as written.
t75 (C v B), production seats 10.5 -> 15.0 of 220 (+4.5, error 2.1, z 2.2) PASS; Domination 8.9 -> 4.2 (z -3.1) and score 6.5 -> 3.3 (z -2.4) pay for it.
Space race, 305 Science wins: the first launch waits 6 turns for its Spaceport, no later one waits. Moon's technology is known 5.6 turns before the first launch lands; Mars's comes 6 turns AFTER the Moon landing. Winners learn a technology on 94% of turns 120-129, never two on one turn (engine limit not checked in the code).
Unneeded technologies before nanotechnology: 3.1, cost 639. So the order is close to right; my "33,000 of 77,250 science wasted" is learned after the deciding steps and is no gain to be had.

## OPEN (written 11:42 12-30, before any game): how a free seat should open among ten, once Science stays
Commits, all on main 390c7899dd: X cf7570f834d37b349ea82d6c5c53475689670b0c (#13090 alone: free seats open on Culture), K fa5e41db7a1ab6f88b6ec3fce2fd761a3e493968 (X + build first, name Science at t120), S fae690524fa5d1819045ab76f000fcc1f4ff2faf (X + Science from turn 1, stay).
N10/N8 were stopped before they started: their base was a Science seat that still gave up.
- MIX2: league table, 150 maps 997000000-, goals dealt evenly. OURS2: league table, 150 maps 997100000-, three in four seats free. Free seats of both pooled decide.
  S ships for the league if S v X > 0 at z >= 3 pooled and S v K >= 0. If K beats S at z >= 2 pooled, K ships instead. If neither beats X at z >= 3, nothing ships.
- S10B: standard ten seats, every victory, no line-up, 150 maps 997200000-. Same choice as the league unless the other plan beats it at z >= 2 there; that plan must beat X at z >= 2, else ten-seat standard tables keep Culture.
- N10B: standard ten seats, Diplomacy closed, line-up announced, 150 maps 997300000- (n10.json), X v K only (S = X there: the line-up already says Science). K must beat X at z >= 2, else Science stays there.
Not covered: 12 seats with Science that stays; 8 seats keep what was measured.

## EUREKA, free (written 12:10 12-30, before any game)
Our Science winners at the league table are boosted on 37.6 of 76 technologies and 21.6 of 43 civics (combo/D). Strong players get nearly all.
Commit 7e6d4c47907c2449fbce3aa2f829c30b473f1ed2 (= combo C + trace + the gift): at a table of ten or more half the seats, by coin, get every Eureka and Inspiration when the node opens. 200 league maps 997500000-, goals dealt evenly.
A rule could catch perhaps a third of what is missed. So: gifted seats +8 of 100 or more over the others at z >= 3 -> look for the cheapest missed triggers and write a rule. Between 0 and +8, or z < 3 -> CLOSED.
Also read: Science at t60 / t100, and the turn of the first launch technology.

## COMBO A read (12:10 12-30): the goal changes PASS on fresh league maps
B v A, 200 maps: Science seats 18.3 -> 24.2 of 252 (+6.0, error 2.7, z 2.2) PASS; Domination 2.1 -> 8.9 of 237 (+6.8, error 2.0, z 3.4) PASS. C v A free seats 4.7 -> 11.6 (z 3.4) PASS; D v A 4.7 -> 19.2 (+14.5, error 2.3, z 6.4).
Paid for by the seats that used to win when the others gave up: production 25.9 -> 10.5, score 12.6 -> 6.5, Diplomacy 8.8 -> 2.7. Culture seats gain (6.3 -> 16.8): fewer rivals in their race.
-> #13090 ships. t75 passed twice (z 2.7, 2.2) and only at the league's table.

## FFA75 (written 12:21 12-30, before any game): should the league player turn to the industrial plan at turn 75?
`ffa` opens on Science and calls play_industry_first at turn 75 (`stay_with_industry`), written because a Science seat could leave for Culture then. #13090 (merged 12:19, ba032ecbb9) ended that among ten.
Commit 9ee0640d44f6882969e520bc003f69580a7fdb4f: every even Science seat makes that switch under the same conditions, odd ones do not. 400 league maps 997700000-, three in ten seats Science. Even / odd seats without any switch won 22.8 / 22.7% of 1,032, so parity is fair.
Even v odd Science seats, all of them counted: z <= -2 -> propose to take the switch out of `ffa` (its owner is another session: tell it, coordinate); z >= +2 -> it stays, and try it for every Science seat among ten; between -> leave it.

## OPEN, S and K read (13:09 12-30; X not back)
League pooled, 300 maps, 1,336 free seats: K 10.3% -> S 12.4% (+2.0, error 0.5, z 3.8). MIX2 11.0 -> 20.9 of 191 (z 4.3); OURS2 10.2 -> 10.9 of 1,145 (z 1.5; most of the table is ours, so the ceiling is low), strangers there 9.3 -> 7.0.
S10B: 9.0 -> 12.8 of 188 (z 1.5). K beats S nowhere. S is the candidate; it still has to beat X.

## S12B (written 13:10 12-30, before any game): Science that stays at twelve players
12 seats were measured only for building first (6.2 -> 16.0). Main 852f373b1bc4f1d4dc1ca5825a6b3b78f3804243 v rule 1db39317128bdb74bed2b3c8b2b134cbe0417513, standard board, every victory, no line-up, 120 maps 997800000-, goals dealt evenly. Free seats: rule v main > 0 at z >= 2 -> the rule covers twelve; else it stops at ten and eleven.

## EUREKA, free: read (13:16 12-30, 200 league maps, 1,005 gifted seats and 995 others): PASS
Wins 16.3% v 3.6%: +14.1 of 100 (error 1.1, z 13.1; mark +8 at z 3). The largest gift so far (free routes +8.3). Boosted technologies 58.5 of 66 v 30.0 of 60; Inspirations 41.9 of 44 v 19.7 of 40. t100: Production +61.8 of 429, Science +20 of 169. Science seats 10.8 -> 35.2%, Rocketry turn 115.8 -> 107.5; build-first seats 3 -> 31%.
Next: record which boosts are missed, by how much and when; rank by (share of seats that miss it) x (cost saved) / (what the trigger costs); then a rule for the cheapest.

## N10B read (13:19 12-30): K FAILS, Science stays
Standard ten seats, Diplomacy closed, line-up announced, 150 maps: free seats on Science that stays 17.2% -> building first 9.8% of 244 (-7.4, error 2.2, z -3.4).

## Which boosts are missed (eureka/ledger.jsonl, 80 league maps, 307 Science, free and Domination seats, read 13:40 12-30)
A seat misses 25 turns of its own science and 28 of its culture. Lists: read_boosts.py, read_boost_turns.py.
## EUREKA GROUPS, free (written before any game)
Commit ba4da792f951baa41d015c161ba6f945659dfaa5, 400 league maps 998100000-, goals dealt evenly. Four independent bits a seat: 0 ORDER (the trigger comes within 15 turns after the node anyway), 1 UNITS, 2 BUILT (districts, buildings, farms, wonders, Great People), 3 REST (kills, contacts and all others).
A group worth +3 of 100 or more at z >= 3 gets a rule, cheapest first: ORDER costs nothing, UNITS mostly an upgrade of units that stand anyway. Below that the group is closed.

## S12B read (13:46 12-30): PASS
Twelve seats, standard board, 120 maps: free seats 3.4 -> 10.8% of 176 (+7.4, error 2.4, z 3.1). The rule covers twelve.

## OPEN read in full (13:47 12-30): S PASSES everywhere, ships
League pooled, 300 maps, 1,336 free seats: X 5.9% -> S 12.4% (+6.4, error 0.7, z 9.4); K 10.3% (z 7.3). OURS2 strangers 23.4 -> 7.0%. S10B: 5.3 -> 12.8 of 188 (z 2.7). S12B passed.

## The twelve boost rules we already have, at ten seats (written 14:09 12-30, before any game)
Main dbaa5443636d8d687c4e2f1a505127d23edf043b (both big-table changes in), 300 league maps 998600000-, each on in half the seats: off today eureka-chasing-builder-2, culture-road-earns-its-inspirations, science-road-earns-its-eurekas, build-what-cards-boost, science-feudalism-for-builders, boosted-bargain-first-2, research-parks-at-boost-line; on today chase-every-boost-2, boost-wait-research-2, civic-awaits-its-inspiration, science-road-builds-its-eurekas, boost-first-research.
Read on against off inside each table (read_switches.py), with techs_boosted + civics_inspired. A rule passes to a repeat on 300 new maps if wins move its better way at z >= 2.5, or boosts rise by 1 a seat at z >= 3 with wins not below 0. The repeat must show wins at z >= 2. The rest are closed at ten seats.

## FFA75 read (15:14 12-30, 400 league maps): BETWEEN the marks, nothing changes
Even (switch at t75) 18.7% of 605 v odd 14.4% of 589 (+4.2, error 2.2, z +1.9). t100: Science +23.7 of 218 (z 5.8), Production -47.9 of 511 (z -6.6). At t60, before the switch, the even seats already had +0.9 Science (z 1.7), which is luck. `ffa` keeps its switch; other Science seats do not get one yet.

## FOUR GIFTS, free, and a second look at t75 (written 15:19 12-30, before any game)
Commit 12c0350b78c678f0610e01496380a737af3d7245 (today's main + src/game/exp_gifts.rs + the t75 switch for even seats on Science, free seats included). 400 league maps 998900000-, two in ten seats free, two in ten Science.
Bits of the seat's hash: 0 AMENITY +3 in every city from t40; 1 BUILDERS one a city on the turn Feudalism is known (t63 by median); 2 ENVOYS one every 6 turns t12-t66, ten; 3 TITLES at t15 and t30. Herson's cities stand at +5 Amenities, he has 80-150 Builder charges after Feudalism, and the guides want five titles early.
- A gift worth >= +3 of 100 at z >= 3 -> find what of it a rule can reach. Under that the gap is closed at ten seats.
- t75: FFA75 plus this batch's even v odd seats dealt science or civvis, pooled as one: z >= 2.5, and this batch alone z >= 1 -> propose the switch for every Science seat among ten at the league's table. Otherwise closed.

## EIGHT GIFTS replace the four (written 16:13 12-30, before any game; the four-gift batch was stopped while it waited, no game played)
Commit 74da227ec65b9a9070419c615d1cd3f5e9ea0536, 500 league maps 998900000-, same mix. Bits 0-3 as above. New: 4 HOUSING +3 in every city from t30 (64% of cities stand within 2 of their limit at t60, 4.8 citizens each); 5 SCOUTS two on turn 2 (the third city-state is met at t39 + 23 by median among seats that miss Political Philosophy's boost); 6 CULTURE +3 a turn t5-t35; 7 PANTHEON its Faith on turn 8.
Read: NAMES=AMENITY,BUILDERS,ENVOYS,TITLES,HOUSING,SCOUTS,CULTURE,PANTHEON python3 read_groups.py gifts/eight.jsonl goals
- Mark as before: >= +3 of 100 at z >= 3. SCOUTS and PANTHEON cost under 40 Production to copy, so for them +2 at z >= 2.5 is enough for a paid rule on new maps.
- t75 as written: FFA75 plus even v odd seats dealt science or civvis here, pooled z >= 2.5 and this batch alone z >= 1.

## EUREKA GROUPS, what a group must be worth after its price (written 16:13 12-30, before the groups came back)
price_boosts.py on the ledger: Production for what is lacking against the Science or Culture the boost pays. Above 1 for one Production: archaeological museum 1.45, armory 1.24, airports 1.21, Feudalism's farms 1.09, walls 1.03, water mill 1.00 (all useful by themselves). Below: crossbowmen 0.85, field cannons 0.76, galleys 0.65, temples 0.58, harbors 0.53, line infantry 0.47, caravels 0.41, campuses 0.20.
So UNITS as trained units returns less than it costs: even if the free group passes, only upgrades and units wanted anyway may be tried. BUILT: only triggers paying 1 or more, or buildings the seat would build later anyway.

## EUREKA GROUPS read (16:19 12-30, 400 league maps, 4,000 seats)
ORDER +1.3 (error 1.0, z 1.2) CLOSED. UNITS +4.3 (1.0, z 4.1), BUILT +8.0 (1.0, z 8.3), REST +3.3 (1.0, z 3.2) pass the free mark. REST is kills, contacts and the like: nothing a league seat can order up.
Timing (ledger, 195 Science and free seats): Metal Casting, Replaceable Parts, Advanced Ballistics, Construction, Scorched Earth and Lasers are mostly learned BEFORE the thing their boost counts can be built (gate known first in 22, 7, 10, 7, 4 and 22% of the misses). Satellites, Advanced Flight, Composites, Economics, Nuclear Fusion leave 7-9 turns, Steam Power, Natural History, Globalization 21-28.

## BIG TABLE BOOSTS, one (written 16:25 12-30, before any game)
Commit 768858d3c104b5543e520e021208e248d2101749: src/ai/advanced/big_table_boosts.rs for even seats on Science at a table of ten; up to three short, up to four steps ahead, upgrades first, 2 Production or 3 Gold a point saved, a third of the cities at most. 500 league maps 999400000-, six seats in ten free or Science. Read even v odd seats dealt science or civvis.
- Working at all: techs_boosted + civics_inspired up by 1.5 a seat or more at z >= 3. Below that the reach is the problem: read which nodes moved before anything else.
- Wins z >= 1.5 -> the same commit on 500 new maps; ships if both together give z >= 2.5 and each is above 0. Wins below z 1.5 -> one revision allowed from the per-node record, then closed.

## THE GREAT LIBRARY'S SECOND HALF, AND THE ORDER OF RESEARCH (written 17:13 PST, 12-30, before play)

Source: the player Herson calls it one of the best Wonders for its Eureka at every rival's Great Scientist
("hundreds of science for every good Eureka", "upwards of like 10 Eurekas ... over the course of the game"); a
commentator of the season 1 final credits it with keeping Korea in the race; trinda, record Science game, takes it for the same reason.
Our seats price only its Ancient and Classical half (182 x 0.5 a missing technology, 900 needed to be
looked at) and nothing for the rivals' Scientists.

Test: 400 league maps 999900000-, commit in library/commit. Bit 8 of the seat hash gives a seat, from turn 58,
the Eureka at each rival's Scientist without the Wonder. Read: NAMES=LIBRARY FIRST=8 read_groups.py, on the seats
dealt Science or free. Mark: +4 of 100 or more at z >= 2.5 on those seats -> write a rule that values it (one
seat a table can hold it and it costs 250 Production). Below that: closed. Also read: Eurekas it paid a seat, how many
seats hold the Wonder now.

[Withdrawn 17:16, see below: played with an engine fault] Closed without a test: the Audience Chamber as first Plaza building. Another
session has 1,970 ten-player maps: wins +0.3 of 100 (z 0.7), yields +1.4%.

Order of research, from the groups batch (computed 17:10): many two-short Eurekas are lost because the technology
that opens the counted thing is learned after the technology it pays, though both are on the road to the launches,
so learning it first costs nothing: Wheel before Construction, Machinery before Metal Casting, Military Science before
Replaceable Parts, Ballistics before Scorched Earth, Construction before Games and Recreation. Gate off the
road (would cost extra): Lasers, Advanced Ballistics, Cartography, Cold War, Social Media. To be tested only if
boosts/one.jsonl passes its first mark, on top of that rule.

## EIGHT GIFTS read (17:24 12-30, 500 league maps, 5,000 seats)
Wins of 100: AMENITY +13.5 (error 0.7, z 18.1; Science seats 6.2 -> 29.8, free 6.4 -> 21.1), HOUSING +4.6 (0.9, z 5.1), SCOUTS +3.8 (0.9, z 4.2),
PANTHEON +3.0 (0.9, z 3.3), TITLES +2.5 (0.9, z 2.9), ENVOYS +1.9 (0.9, z 2.1), BUILDERS +1.7 (0.9, z 1.8), CULTURE +0.3 (z 0.4).
By the marks: AMENITY, HOUSING, SCOUTS and PANTHEON go on to a paid rule. TITLES, ENVOYS, BUILDERS and CULTURE closed.
AMENITY: production t100 +108, science t100 +78, both about a fifth. Without it a seat averages +1.8 a city at t60, +2.4 at t80, +2.8 at t100; 1%, 4% and 11%
of seats average +5. With it +4.6, +4.8, +4.9. The league pays 8% on all yields but Food from +3 and 16% from +5.
t75 switch CLOSED: even v odd +0.2 (error 1.7), Science seats alone -0.3 (2.4); needed z >= 1 here.

## THE AUDIENCE CHAMBER WAS WRONG IN OUR ENGINE (found 17:16 12-30, PR #13209)
Its Housing and Amenities went only to the city with the Plaza; the game pays every city with a Governor. The Loyalty cost was charged everywhere.
In a league game it pays 3 Housing, 1 Amenity, 3 Food a governed city (ours had the ordinary figures). So the 1,970-map result (+0.3) above does NOT close it. Reopened.

## TWELVE OLDER BOOST RULES read (17:26 12-30, 300 league maps): none passes (wins z >= 2.5, or +1 boost at z >= 3). Best: boost-first-research
+2.2 of 100 (z 1.8), +0.92 boosts (z 2.8). Worst: science-road-earns-its-eurekas -2.3 (z -1.9). All twelve closed at ten seats.

## THE HALL AND THE SPREAD GOVERNORS (written 17:26 12-30, before play)
500 league maps 1000500000-, commit in hall/commit (the corrected Audience Chamber of #13209 merged in). Two coins a seat, all goals:
HALL (bit 9) its first Plaza building is the Audience Chamber, not Ancestral Hall or the Throne; SPREAD (bit 10) once one Governor has a promotion,
titles seat new Governors until every city has one, before second promotions. The players do both together.
Read: NAMES=HALL,SPREAD FIRST=9 read_groups.py, and the four cells. Mark: both together against neither >= +3 of 100 at z >= 2.5 -> confirm on 500 new
maps, then ship what the cells say. HALL alone >= +2 at z >= 2.5 -> the same. Otherwise closed at the league's table.
The same games record Amenities by source, garrisons, cards, Arenas at t40-t120: no mark, it is for finding what is missing.

#13209 (Audience Chamber fix) merged 17:36 12-30 as 2ed8308. hall/one.jsonl queued on GitHub, run 52879696257, commit 338c504d3b.

## THE HALL AND THE SPREAD GOVERNORS read (17:54 12-30, 500 league maps): CLOSED, both marks missed
Against neither: hall alone -0.2 of 100 (error 1.4), spread alone -3.3 (1.3, z -2.6), both +1.5 (1.4, z 1.1; needed +3 at z 2.5). Main effect of the hall +2.3 (0.9, z 2.46).
Both together make the empire bigger without winning more: t100 population +9.0 (z 15.8), science +17.6 (z 5.7), culture +8.3 (z 3.8), production +3.9 (z 0.7).
Spreading costs 3-5 Science at t60 (z -7 to -11): the first Governor's second promotion comes later. The hall stands in half the seats at t60, governed cities 51% v 28%.
Not ruled out: spreading only after the first Governor's two promotions. It would be a new test with its own mark, not a second reading of this one.

WHERE AMENITIES COME FROM (neither coin, a city): t60 luxuries +2.8, base +1.0, districts +0.2, buildings +0.1, cards 0.0, citizens -2.7, total +1.7.
t80 luxuries +3.3, districts +0.4, buildings +0.4, cards +0.1, citizens -3.4, total +2.2. t100 +3.9, +0.7, +0.7, +0.4, -4.4, total +2.8.
Retainers in 1% of seats at t60, 10% at t80, 4% at t100, 2% at t120; a soldier in 3-6% of cities, with 5.1 fighters for 6.8 cities at t60, 9.5 for 9.1 at t80, 11 for 10.5 at t100.
Liberalism 4% at t80, 37% at t100. Entertainment Complex in 8% of cities at t60, 21% at t80, 34% at t100. Robber Barons (-2 a city) in 18% at t120. Treasury 216 at t80, 270 at t100.

## SWAPS AND RETAINERS (written 17:57 12-30, before play)
Found by reading: the league bars Gold in trades, so every quote is a one-for-one luxury "swap"; clear_surplus_market_deals (every second turn, three deals)
takes only "buy" and "sell", so it does nothing at the league's table. A seat makes at most one swap every six turns of its own.
500 league maps 1001000000-, commit in swaps/commit. Two coins a seat, all goals:
SWAPS (bit 11) every turn it swaps each spare luxury for a kind it lacks (same bars: 2 for us, 2 for them, no Culture or Science threat);
RETAIN (bit 12) Retainers leads its cards once known, and idle soldiers within 6 tiles garrison each city below five Amenities.
Read: NAMES=SWAPS,RETAIN FIRST=11 read_groups.py swaps/one.jsonl goals. Did it work: luxuries at t80 (trace) up by 1 for SWAPS; card:retainers in half the
seats and garrisoned cities up by 20 points at t100 for RETAIN. Mark each: wins >= +2 of 100 at z >= 2.5 -> written as a rule, confirmed on 500 new maps, shipped if both
together z >= 3 and each above 0. A coin that did its work and won less than that is closed; one that did not do its work gets one repair.
A swap also helps the partner, so the reading is a lower bound for a table that all swap. "spare" and "swaps_open" are recorded at t40-t120 without a mark.

## HERSON'S SECOND GOVERNMENT, sized and not tested (18:12 12-30)
Autocracy, one Plaza building, then Classical Republic beside Autocratic Legacy. Our seats leave Autocracy for a second-tier government between t60 and t80 (the
legacy card is in 73% of decks at t80), and the first Plaza building stands in half the seats at t60, so the step would last some ten turns; one first-tier legacy a game,
and Autocracy against the Republic showed no difference in wins on 480 maps (league_autocracy.rs). Too small for a batch.

## DUPLICATES, SECOND SCOUT, AND SWAPS AGAIN (written 18:12 12-30, before play and before the SWAPS reading)
Queued only if SWAPS is not below 0 on its first 500 maps. 500 new league maps 1001500000-, commit in dupes/commit, three coins a seat:
SWAPS (bit 11) unchanged: this is its confirmation. DUPES (bit 13) a Builder values one more copy of a luxury the seat holds as the first copy (+22 while a
city is below five Amenities), read among the seats with SWAPS on. SCOUT2 (bit 14) the capital builds a second Scout after its first (our seats open with one).
Marks: SWAPS both batches together z >= 3 and each above 0 -> ship. DUPES among swapping seats >= +2.5 of 100 at z >= 2 -> repeat on 500 maps; did its work: idle_duplicates at
t80 down by a third. SCOUT2 >= +1.5 at z >= 1.5 -> repeat on 500 maps, ship at z >= 2.5 together; did its work: scouts at t20 up by 0.6. Else closed.

## THE NEW EUREKA RULE (#13187) read (18:47 12-30, 500 league maps, Science and free seats): CLOSED
It works (boosts +2.1 a seat, z 7.5; mark +1.5 at z 3) and does not win: -0.7 of 100 (error 1.2). Science t60 -3.0 of 36 (z -8.7), t100 -22 of 215 (z -9.0);
Production t100 -34 of 518 (z -7.6). Fighters at t60 7.2 v 5.7, districts 7.6 v 8.1: it buys units for Engineering, Machinery and Siege Tactics when Production is dearest.
The one revision allowed (start after t80, or research order) is not played: it would keep about one boost of the two, an estimated +1 to +2 of 100, under what 500 maps can show.
With this every paid Eureka idea at ten seats is closed; free they are worth +14 of 100, bought they cost more than they pay.

## THE GREAT LIBRARY'S SECOND HALF read (18:51 12-30, 400 league maps): PASSES
Science and free seats +11.1 of 100 (error 2.2, z 5.0; mark +4 at z 2.5); Science alone +20.8 (3.8), free +4.2 (3.7), all ten goals +6.3 (1.0). Boosted technologies +12.2.
19 Eurekas paid a seat that has the gift; 21.9 Great Scientists a table from t58. The Wonder is built at 390 of 400 tables, by our Science or free seats at 261, and its holder is
paid 11 Eurekas on average, so it comes about half way through. The engine pays the holder by the game's rule; the AI prices the second half at nothing.
Drama and Poetry (its civic in the league) is known at t50 by the median Science seat; it costs 250 Production there and needs a Library and a tile beside the Campus.

## THE GREAT LIBRARY CLAIM (written 18:51 12-30, before play; joins the DUPLICATES batch as a fourth coin)
CLAIM (bit 15, ai/advanced/great_library_claim.rs): a seat that races for space at a table of ten, until t100, starts it in the city that ends it soonest (22 turns at most),
over a project or a head that can wait, never over a Settler. Read on Science and free seats: NAMES=CLAIM FIRST=15.
Did its work: 35% or more of the seats with the coin hold it at the end, and their holders are paid 15 Eurekas or more. About two such seats sit at a table and one can win it,
so expect about +5. Mark: >= +3 of 100 at z >= 2 -> the same on 500 new maps, ships at z >= 2.5 together with each above 0. Did its work and missed -> closed; did not -> one repair.
Amended 18:52 12-30, before the SWAPS reading is back: the batch is played whatever SWAPS shows, because the CLAIM coin needs it. The marks of SWAPS, DUPES and SCOUT2 stand.

## EIGHT WONDERS THE PLAYERS PRIZE, GIVEN FREE (written 19:10 12-30, before play)
Why: the Great Library was found by setting what players praise against what the AI never prices. In the transcripts of the league players (189, 439, 488, 443, 435, 690, 198)
the Colosseum is named most (23 times in Herson's first explained game, 18 in the season 1 final), then Oracle, Oxford, Pyramids, Forbidden City, Temple of Artemis, Mausoleum, Kilwa.
Never priced by the AI: Temple of Artemis's Amenities, Angkor Wat's citizen and Housing, Hanging Gardens' growth, Petra, Huey Teocalli, Colosseum only through its Amenities.
Eight coins a seat (bits 16-23), the whole Wonder in the capital at the turn the median Science seat could end it; the others may still build it:
Colosseum t58 (200 Production at Online, needs an Entertainment Complex and Arena, some 200 more), Oracle t48 (145), Pyramids t53 (110, flat desert), Temple of Artemis t44 (110, a camp),
Hanging Gardens t40 (110, river), Mausoleum t62 (250, Harbor), Angkor Wat t82 (355, Aqueduct), Kilwa t105 (400, coast). Forbidden City, Oxford and Big Ben come after t110 here: left out.
500 league maps 1002000000-, commit in wonders/commit. Read: NAMES=COLOSSEUM,ORACLE,PYRAMIDS,ARTEMIS,HANGING,MAUSOLEUM,ANGKOR,KILWA FIRST=16 read_groups.py wonders/eight.jsonl goals.
Mark: >= +3 of 100 at z >= 3 over all goals (or >= +5 at z >= 2.5 on Science and free seats) -> a paid claim like the Great Library's is written for it; else closed.
Also read: who builds the real ones and by when (own rows "built:" at t40-t120).

## DUPLICATES, SECOND SCOUT, SWAPS, LIBRARY CLAIM read (19:42 12-30, dupes/one.jsonl, 500 league maps)
SCOUT2: did its work (scouts at t20 +0.80, cities at t40 +0.09) and lost: -1.2 of 100 (error 0.9), Production t40 -1.1 of 44 (z -4). CLOSED.
SWAPS +0.5 (error 0.9) and DID NOT DO ITS WORK: luxuries at t80 +0.03 (mark +1). Two faults, both older than the coin: (1) may_trade_now gives a league seat the swap offers only
every sixth turn, so nothing was on the table on the other five; (2) an offer is a guess (a rival's imports are private) and the board's refusal is not remembered, so the same refused
swap is asked again; on the turn after its own trade turn a coin seat still had 1.0 open kinds at t80 (1.2 without the coin). The first batch (swaps/one) has the same faults: its
SWAPS reading is void, its RETAIN reading stands. One repair, as written.
DUPES among swapping seats +1.3 (error 1.5), idle_duplicates t80 -10% (mark a third): not a test, since its swaps never happened. Played again beside the repaired swaps; that is its last time.
CLAIM on Science and free seats +3.4 of 100 (error 2.0, z 1.7; mark +3 at z 2): MISSED by its error. Held by 32% of coin seats (mark 35; 7% without), holders paid 14.1 (mark 15),
Science t100 -1.8 (z -0.5): it costs nothing visible. Not fully at work -> its one repair: Drama and Poetry right after the first government (the median seat knew it at t50, the government at t39).

## THE REPAIRS (written 19:42 12-30, before play)
500 new league maps 1002500000-, commit in repair/commit. Three coins a seat: SWAPS (bit 11: offers every turn, a refused swap is not asked again for 10 turns), DUPES (13), CLAIM (15, civic first).
Marks unchanged. SWAPS: luxuries at t80 +1; wins >= +2 of 100 at z >= 2.5 -> written as a rule and confirmed on 500 new maps. DUPES among swapping seats: idle_duplicates down a third;
>= +2.5 at z >= 2 -> repeat. CLAIM on Science and free seats: held >= 35%, paid >= 15; >= +3 at z >= 2 -> 500 new maps, ships at z >= 2.5 over the repaired version's batches with each above 0.
Whatever misses is closed: no second repair. Recorded without a mark: asked and refused swaps a seat at t20-t120 (am:asked, am:refused).
Read: coin_work.py repair/one.jsonl BIT GOALS KEYS.

Amended 20:09 12-30, before any row of wonders/eight is back: "the others may still build it" is FALSE in that commit. Two older paths (menu.rs standing_wonders, the view's
show_standing_wonders) count a given Wonder as standing, so from the gift turn on nobody at the table can start it unless they had begun it. The contrast is then the Wonder against
no Wonder (not against the usual chance of building it), the same for every seat at a table; marks stay. "Who builds the real ones" can be read only before the gift turn.
repair/one is not touched: it deals no Wonder, and real ones never stand on their city's own tile. Two unit tests fail on both commits because they put a Wonder on the city's tile.

## THE LATE-GAME GUIDE (transcript part 226) against our Science and free seats (20:15 12-30; boosts/one 1,466 seats, dupes/one 2,027 seats)
- Its author has Industrialization by ~t68-70, ours t86 (winners t82). Not detours: 7 off-road technologies, 927 of 6,100 cost, about 2 turns. It is Science before t80: 36 at t60 (winners 43), 113 at t80 (149);
  the author has 66 at the bronze-age example and 270 at ~t72. Win rate by turn of Industrialization, fifths: 30, 16, 8, 5, 2% (strong seats are fast; not a cause).
- From t120 winners learn 9.6 technologies in ten turns, the limit is one a turn: Science after ~t115 buys little. t90-t110 they learn 5.4-6.3 in ten turns.
- Liberalism: known at t85 by all, held by 41% at t100. Holders have 9.3 cities at +3 and 3.7 at +5 of 10.5, the others 6.2 and 1.3; wins 18.6 v 14.2 (seats differ, no test). The Science plan does not
  name it, its repair waits for a deficit; the general review does measure Amenity steps, so a forced seat may also lose. New Deal and Democracy come at t139 (22% of seats): too late here, not tested.
- Republican Legacy instead of Autocratic Legacy: already measured (league_autocracy.rs, 480 maps a lane): wins level, Autocracy +8% Production. Closed.
- Wisselbanken with every route to an ally: 5 of 8 routes stay home at t100; the switch is worth ~+3 yields a route, ~2% of a seat's yields. Too small to test.

## LIBERALISM, AND THE PRICE OF EARLY SCIENCE (written 20:15 12-30, before play)
500 league maps 1003000000-, commit in early/commit. Bit 24 LIB: Liberalism leads the deck once known while three cities would stand below +5 without it, over any Economic card but Rationalism and Five-Year Plan.
Bit 25 SCI: twelve Science a turn t40-t80 (~490, about a quarter of what a seat makes then). Records: every district and building a seat holds at t20-t120 (n:NAME).
LIB mark: wins >= +2 of 100 at z >= 2.5 over all goals -> a rule, confirmed on 500 new maps; did its work: card:liberalism in 80% at t100. Else closed.
SCI is a price, not a rule: >= +5 of 100 at z >= 3 on Science and free seats -> look for the cheapest way to that Science in the records (Campus, Library, University by turn); below +3 -> no rule that only
hurries Campuses is tried again.
Read: coin_work.py early/one.jsonl 24 all win am:card:liberalism@100 am:at3@100 am:at5@100 trace:science@100 trace:production@100 ; coin_work.py early/one.jsonl 25 science,civvis win trace:science@80 trace:techs@80

## THE REPAIRS read (20:37 12-30, repair/one.jsonl, 500 league maps): ALL THREE CLOSED
CLAIM on Science and free seats +0.1 of 100 (error 2.0; mark +3 at z 2). Held by 34% of coin seats (mark 35), paid 14.0 (mark 15), boosted technologies +3.5, but Science t80 -4.7 of 116 (z -2.7),
Production t80 -6.9 of 247 (z -2.5), Science t100 -6.5 (z -1.7): the Wonder and the earlier civic cost about what the Eurekas pay. Both versions together about +1.7 (error 1.4). CLOSED.
SWAPS +0.5 (error 0.95; mark +2 at z 2.5). It works, but less than its mark: luxuries t80 +0.42 (mark +1), t100 +0.61; cities at +3 t100 +0.53 (z 3.9), at +5 +0.40; Production t100 +5 of 473 (z 1.3).
Asked 15.3 swaps by t100 and 9.7 were refused; without the coin 5.4 asked, 3.2 refused. So three asks in five are refused even now. CLOSED as a way to win; the faults are real and small.
DUPES among swapping seats -1.7 (error 1.45), idle_duplicates t80 +0.10: does nothing. CLOSED.
What is left of paid Amenities: RETAIN (swaps/one), Liberalism (early/one), and the Wonders that pay them (wonders/eight: Colosseum, Temple of Artemis).

## RETAINERS WITH GARRISONS read (20:40 12-30, swaps/one.jsonl, 500 league maps): CLOSED
Did its work: card:retainers in 72% of coin seats at t80 and 65% at t100 (mark half; 9% and 3% without), garrisoned cities at t100 3.3 v 0.5 of 10.5 (+26 points, mark 20). Wins -0.1 of 100 (error 0.94; mark +2).
Cities at +3 t80 +0.82, t100 +0.54, at +5 t100 +0.35. SWAPS here -0.5 is void (no offers on five turns of six).
A yardstick from this: count city-steps (cities at +3 plus cities at +5). The free gift (+3 everywhere) fills nearly all 21 at t100 where a seat has ~8.5, about +11 steps for +13.5 of 100, so a step is worth
~1.2 of 100 at most. Retainers and swaps add ~0.9 steps each, ~+1 of 100: below what 500 maps can show (error 0.95). A paid Amenity rule is worth a test only if it adds 3 steps or more at t100.
Liberalism holders have ~5.5 steps more than the others at t100 (not a test), so early/one is the one that can reach it.

## EIGHT WONDERS read (20:49 12-30, wonders/eight.jsonl, 500 league maps)
COLOSSEUM PASSES: +6.2 of 100 (error 0.9, z 7.0); Science and free seats +12.5 (1.85, z 6.8), 10.2 -> 21.2. City-steps t100 +4.4 (cities at +3 5.9 -> 8.4, at +5 1.2 -> 3.1), Production t100 +42 of 488,
Science +21 of 191, Culture +17. Herson and the season final's players name it most, rightly.
ORACLE +2.0 (z 2.2), Science and free +5.1 (error 2.0, z 2.5): reaches the second mark by a hair; with sixteen readings one such is expected to be luck now and then.
Missed: Angkor Wat +1.9 (z 2.1; Science and free +3.1), Hanging Gardens +1.8 (+2.4), Temple of Artemis +1.7 (+3.5, z 1.8), Pyramids +1.7 (+1.2), Mausoleum +0.5, Kilwa +0.5. CLOSED one by one.
Who builds them now (repair/one, 500 tables): the Colosseum stands at 0% of tables at t60, 52% at t80, 99% at t100, 74% by Science and free seats; its holders win 24%, the others 8% (no test).
Its civic is known at t46 and an Arena stands in 33% of Science and free seats at t60, 93% at t80. Oracle 3%, 64%, 98%.

## CLAIMS BY ONE SEAT A TABLE (written 20:49 12-30, before play)
A fault in the Library test: two seats a table had the coin on average and one can own the Wonder, so half its cost was coin seats racing each other. In the league one seat is ours. So from here a Wonder rule is
dealt to ONE Science or free seat a table (gene_screen deal_one_wonder_each): one gets COLOSSEUM, a second ORACLE, a third LIBRARY, the rest are controls.
COLOSSEUM: from the turn Games and Recreation is known, the city whose three builds (Complex, Arena, Wonder) reach most cities and end within 30 turns; over anything but a Settler or a build two turns from done.
ORACLE: until t80 in the city that ends it soonest (22 turns at most). LIBRARY: as before with its civic first.
500 league maps 1003500000-, commit in claims/commit. Read: read_claims.py claims/one.jsonl (inside the table, Science and free seats).
Marks: COLOSSEUM and ORACLE >= +4 of 100 at z >= 2 -> the same on 500 new maps, ship at z >= 3 over both with each above 0. Did its work: Colosseum held by 60% of its seats at t100 and by 40% at t80.
LIBRARY was closed twice (+3.4, +0.1), so it needs >= +6 at z >= 3 here to come back; else it stays closed for good.

## ARENAS BY PAYBACK (written 21:12 12-30, before play)
Why: the payback list prices Amenities by the standard game (+10%, +20%; Complex and Arena together +3). The league pays 8% and 16% and the two bring +4 (district 2, Arena 2), which lifts a city with +1 or +2 by both levels.
Our Science and free seats have an Arena in 0.4 of 7.1 cities at t60, 2.2 of 9.2 at t80, 4.1 of 10.6 at t100; two levels pay about 4, 7 and 12 Production a turn in a city then, for some 150 Production.
Against it: Herson (part 439) says the only reason for a Complex in the first 60 turns is the Colosseum, and that one with a Zoo is enough later. The rule therefore waits until the pair pays within 30 turns.
Rule (bit 26, any goal, half the seats): one city a turn starts its Complex or Arena when that pays sooner than every other priced build and within 30 turns, over a head that may wait; not after t115.
500 league maps 1004000000-, commit in arenas/commit. The three Wonder claims of claims/one are dealt here too, so this also repeats them on new maps.
Read: coin_work.py arenas/one.jsonl 26 all win am:arena@80 am:arena@100 am:at3@100 am:at5@100 trace:production@100 trace:science@100, and the same on science,civvis.
Mark: >= +2 of 100 at z >= 2.5 over all goals -> 500 new maps, ship at z >= 3 over both with each above 0. Did its work: city-steps at t100 up by 3 or more. Steps up by 3 and no wins -> paid Arenas CLOSED; steps up by less -> one repair of the rule.

## CLAIMS BY ONE SEAT A TABLE read (21:23 12-30, claims/one.jsonl, 500 league maps)
COLOSSEUM +3.0 of 100 (error 2.6, z 1.2): MISSES its mark (+4 at z 2). It did its work: held by 60% of its seats at t80 and 65% at t100 against 8% and 10%, city-steps +2.8 at t80 and +2.3 at t100, Production t100 +24 (z 2.7), Culture t80 +9 (z 4.4). Only 6% have it at t60.
A fault of the mark: with an error of 2.6 a true +4 could not have reached z 2. The next test plays 1,000 maps and deals this claim alone, so that three seats a table compare.
ORACLE -2.6 (z -1.1) though 90% held it by t60: CLOSED. LIBRARY +3.5 (z 1.3) with 51% held: below its +6 at z 3: CLOSED for good.

## COLOSSEUM CLAIM, one repair (written 21:23 12-30, before play)
Given at t58 it won 12.5 of 100; the claim ends it at about t70 and loses the race in four of ten games. Players have it at t39 to t50: civic first, the Complex where the Wonder reaches most cities, Woods chopped into it.
Repair: (1) Games and Recreation right after the first government; (2) Builders within six tiles clear Woods into the Wonder once it is begun, worked tiles included. Not Corvee: 15% of 200 Production is less than Urban Planning pays in those turns.
First a look, not a test: 60 maps 1005000000-, commit in colosseum/commit, only to see when each step ends (col:civic, complex, arena, wonder_begun, wonder) and what holds it up. No win rate is read from it.
Then the test on 1,000 maps 1006000000-. Mark: >= +4 of 100 at z >= 2.5 on Science and free seats -> ships after a repeat on 500 more, each above 0. Below that the Colosseum claim is CLOSED: no second repair.
The first version is repeated in arenas/one (dealt there already); that reading is only for the record.

## LIBERALISM and EARLY SCIENCE read (21:34 12-30, early/one.jsonl, 500 league maps)
LIB +0.8 of 100 over all goals (error 0.9, z 0.8), Science and free seats +2.3 (error 2.0, z 1.2): CLOSED by its mark. The card stood in 69% of its seats at t100 (36% without; the mark asked 80%) and added 1.05 city-steps, Production +9 of 470. In line with the yardstick (one step, one win), too small to see.
SCI -1.3 of 100 on Science and free seats (error 2.0), +0.6 over all goals (error 0.9): some 480 Science given t40-t80 brought 1.1 technologies more at t80 and 0.2 at t100, and no wins. CLOSED: no rule that only hurries Campuses.
So the winners' lead at t80 (1.1 Campuses and 1.0 Universities more than the others) is a sign of a strong empire and not what makes it win; Amenities, which raise every yield for the rest of the game, are.
Buildings a Science or free seat holds: t60 Campus 0.7, Commercial Hub 4.4, Industrial Zone 0.8; t80 Campus 3.0, University 1.7, Industrial Zone 3.9, Arena 2.2; t100 Campus 5.9, University 5.0, Industrial Zone 7.0, Factory 4.9. The guide has Campus, Library and University by about t70; ours are ten to fifteen turns later, and SCI says that alone costs nothing.

## COLOSSEUM, the look read (21:52 12-30, colosseum/look.jsonl, 60 maps; no win rate read)
Median turn each step ends: civic t45, Complex t51, first Arena t56, Wonder begun t66, Wonder t69 (tenths: t60 to t79). Chops work: once begun it takes 6 turns. Held at t60 13%, t80 68%; begun and lost in 5 of 60, never begun in 10.
The hole is between Arena and Wonder: 5 turns at the median, 9 or more in three of ten. Cause: the choice between cities went by reach alone once a Complex was begun, counted a Complex still being built as reaching nothing, and waited behind a Settler without weighing it.
Mended before the test, as written above (the look was for this): every city is weighed by 4 turns for each city reached less the turns until its Wonder stands, a Settler's turns included. Commit in colosseum/commit.
The test stands as written: 1,000 maps 1006000000- (two runs of 500), mark >= +4 of 100 at z >= 2.5 on Science and free seats, then 500 more; else CLOSED.

## THE END OF THE SPACE RACE (written 22:12 12-30: sizing from games already played, then a look; no rule yet)
Source: transcript 435, trinda's CPL record: "a Spaceport in as many of his cities as possible", last ship on t92, laser stations and Builders' chops, landed t95: 3 turns of flight. Ours (1,500 league tables, 382 of 500 end so): satellite t119, Moon t125, Mars t137, last ship t142, landing 6 turns later (tenths 5 to 10).
Worth of a turn, one seat alone sooner (8,881 Science and free seats, win 14.7 of 100; model: a losing seat lands 6 turns after its last ship or 12 after Mars): 1 turn +4.8, 2 +11, 3 +15, 5 +23. In 22 of 100 such seats the last ship is in flight when somebody else wins.
Known so far (boosts/one): Offworld Mission before the last ship: flight 5; one to three turns after it: 7; four or more: 10. Mars comes 5 turns after Nanotechnology, the last ship 5 after Smart Materials. Spaceports are capped at 3, or 4 from eight cities.
Look: 100 league maps 1007000000-, commit in space/commit, a record of every turn from Rocketry on (sp{t}:NAME: pads, what the pad cities make, what is left of the launch, stations, Builders' charges, woods, what the other cities build). No win rate read. It decides which of these is the largest hole:
(a) pads or stations too few when the ship leaves, (b) Offworld Mission late, (c) the launch city weak or busy while Mars or the last ship waits, (d) the other cities' Production not turned into charges, chops or pads.

## ARENAS BY PAYBACK read (22:41 12-30, arenas/one.jsonl, 500 league maps): CLOSED
Wins +0.6 of 100 over all goals (error 0.9, z 0.7), Science and free seats 0.0 (2.0). Arenas +0.24 at t80 and +0.29 at t100, city-steps +0.5 at t100 where 3 were asked, Production and Science level.
The mark allows one repair. Not taken: with the league's own Amenity figures the pair paid sooner than everything else in one city of thirty only, so the payback list had not been undervaluing it; a wider rule would have to build what pays later. That agrees with Herson, who builds one Complex early and only for the Colosseum.
For the record, the first Colosseum claim on these new maps +1.2 (error 2.6); both batches, 1,000 maps: Colosseum +2.1 (1.84), Oracle -2.5 (1.69), Great Library +3.7 (1.86, z 2.0; its mark was +6 at z 3, stays CLOSED).

## OXFORD UNIVERSITY AND TWO TECHNOLOGIES (written 23:12 12-30, before play)
Found in the technology turns of boosts/one (1,326 seats that launched the last ship): Mars needs 59 of 77 technologies; between Rocketry (t113) and Nanotechnology (t136) a seat learns 19 to 21, every one needed, in 21 to 24 turns: one a turn, the most research can give. So the count left, and not Science, sets the date. This is why 480 free Science at t40-t80 won nothing.
Players say the same (parts 439, 226, 435, 443): one technology a turn is the "soft cap"; Oxford's two free technologies "cheat the one tech return limit", "an insanely good wonder", done at t71 to t81 in their games.
League: Oxford 1,450 Production (725 at Online), civic Urbanization (our median t105), a University and a free tile by its Campus. Our AI prices a free technology at 1/77 of a won game; near the end one is worth a turn, by the model above ~5 of 100.
Two Science or free seats a table (gene_screen deal_one_wonder_each): TWO TECHS, two technologies from the engine on t110, a price; OXFORD, the claim: Urbanization as soon as the Enlightenment is known, then the city that ends the Wonder soonest (22 turns at most, until t135), over a head that can wait, Builders clearing Woods into it.
1,000 league maps 1008000000- (two runs of 500), commit in oxford/commit. Read: read_claims.py with C=exp_oxford,exp_two_techs.
Marks (Science and free seats): TWO TECHS >= +5 at z >= 3 -> whole technologies are the lever, every source of one is looked at; below +3 -> the one-a-turn account is wrong and the end-phase plan is thought over.
OXFORD >= +4 at z >= 2.5 -> 500 more maps, ships at z >= 3 over all with each batch above 0. Did its work: held by 60% of its seats at the end, median turn before 118. Works but misses: one repair (earlier civic or Production), as the Colosseum had.

## CORRECTION to the section above (written 00:13 12-31, before any Oxford row)
"The count left, and not Science, sets the date" holds only from about t120. Technologies learned per ten turns by the 1,036 Science and free seats that launched: t60-70 5.0, 70-80 3.9, 80-90 7.7, 90-100 6.1, 100-110 4.8, 110-120 6.7, 120-130 9.3, 130-140 8.9. So before t120 Science is the limit, and one technology a turn does NOT explain why the 480 free Science at t40-t80 won nothing (1.1 technologies more at t80, 0.2 at t100: unexplained).
Players at t81: 44-51 technologies known, 700-880 Science; ours 22 and about 115-135. At t70 353 Science against our 70-82. The gap is made before t80.

## WHERE DISTRICTS STAND (written 00:13 12-31, before play)
Why: every paid rule comes out level, so look at what costs no Production. Players show Industrial Zones at +5 to +7, Commercial Hubs and Harbors summing to +32, and the late-game guide (226) says a point of Industrial Zone adjacency becomes four Production later. Ours was never measured.
Batch sites/one.jsonl: 500 league maps 1009000000-, goals dealt as before. Coin bit 27 POINTS: two points more for every district its neighbours pay, doubled by the cards. Recorded for all seats: points of each district on the turn it is founded, the best other site on the city's own ground, the best within three tiles that no other city owns (site:FAMILY:n/got/own/near, sums), standing districts and what they earn at t60, 80, 100, 125 (am@:ad:FAMILY:n/now), friends, allies and alliance levels (am@:friends/allies/levels). No other gift or claim in this commit.
Marks: value of a point = effect over all goals / 2. Room = mean (near - got) a district among seats without the coin.
value x room >= +3 of 100, and POINTS at z >= 3 -> ONE placement rule is written. Otherwise placement is CLOSED at ten seats.
'near' ignores what the plot costs and the worked tile it takes, so it is an upper limit.

## WHERE THE FREE EARLY SCIENCE WENT (read 00:14 12-31, early/one.jsonl coin 25, 1,949 Science and free seats; a look back, not a test)
Twelve a turn, t40-t80: technologies +1.34 at t60 (z 17), +1.11 at t80, +1.27 at t90, +0.23 at t100, +0.07 at t125. Eurekas earned over the game -1.45 (error 0.36, z -4.0): the technology is learned before its Eureka is. The seat's own Science falls too: -2.2 at t60 (z -4.5), -4.4 at t80 (z -2.5), while Production rises +2.5 at t60 (z 2.1): what the early technologies open is built instead. Lost Eurekas (~200 Science) and the lower Science (~200) are about what was given.
So a lead in technologies does not keep by itself; Eurekas have to come forward with it.

## COLOSSEUM CLAIM, final version read (00:50 12-31, colosseum/a.jsonl and b.jsonl, 1,000 league maps, one Science or free seat a table): PASSES its first mark
Wins +4.82 of 100 (error 1.64, z +2.9); halves +2.67 and +6.95. Held t60 8%, t80 64%, at the end 69%; city-steps +2.97 at t100; Production t80 +4.3, t100 +16.2 (z 3.4); Science t100 +8.3 (z 2.8); Culture t80 +5.6. Great Library held at t100 -3.3 points.
Steps, medians: civic t45, Complex t53, Arena t58, Wonder begun t66, done t70.
Repeat as planned: 500 more maps 1010000000-, same commit 4eb3068957 (colosseum/c.jsonl). Above 0 -> ships. Not above 0 -> CLOSED.

## THE COLOSSEUM RULE AS IT SHIPS, every Science and free seat with it (written 00:54 12-31, before play)
#13332: the tested version without the coin. There several seats at a table race each other. 200 league maps 1011000000-, played on main (colship/base) and with the rule (colship/commit), goals dealt as before.
A check, not a second price: the rule must fire (wonders and Amenities of Science and free seats up at t80) and wins of Science and free seats together must not fall (z above -2, paired by map). A fall holds the pull request.

## WHAT HOLDS THE COLOSSEUM UP (written 01:10 12-31, before play; a look, no win rate read)
colosseum/a and b, 995 seats: civic to Complex 7 turns, Complex to Arena 5, Arena to the Wonder begun 6 (three of ten 12 or more), begun to done 6. 166 seats have an Arena and never begin. Seats that wait 10 turns or more hold 1.71 Complexes at t60 against 1.39. Won: done by t62 31.7 of 100 (123 seats), later 22 to 27, never 12.1. Given free at t58 it was worth 12.5, the claim 4.8.
Look: 60 maps 1012000000-, claim dealt to one seat (colosseum/why.jsonl). Each turn with an Arena, the Wonder standing nowhere and begun nowhere: no legal tile (and what stands around the Complex), attacked, or a tile and what heads the queue (col:why:*).
Then ONE change for the largest reason, dealt against the shipped claim, marks before play. The shipped rule and its repeat stay as they are.

## THE END OF THE SPACE RACE read (01:24 12-31, space/look.jsonl, 100 league maps, 228 seats launched the last ship, 80 landed first)
(a) Spaceports: 4 when the ship leaves; no hole. All four build stations once Offworld Mission is known (1.85 stations a turn = what they make). (b) Offworld Mission: 1 turn after the launch in the median winner; flight 6 turns, middle eight of ten 5 to 10. (c) The launch city is the best city and works from the first turn; Mars, the last ship and the Moon take 5, 4 and 5 turns from ready to done. (d) IS THE HOLE: 17 woods in the pad cities and 24 Builder charges when the ship leaves, and 0.5 woods cleared from the Moon to the last ship. The woods stand under Lumber Mills: no clearing is offered under an improvement (the host refuses it too). RemoveImprovement costs the turn and no charge.
Worth of a turn at each launch for the last ship: Moon 0.06, Mars 0.4 (its technology is the later in 89%), last ship 1.0.
Correction: Royal Society and Builder feeding (royal-society-feeds-the-launch) are on at these tables; how often the building stands in time is not known yet (recorded now: royal, fed).

## THE WOODS GO INTO THE LAST SHIP (written 01:31 12-31, before play)
Rule (src/ai/advanced/last_chops.rs, coin exp_last_chops, one Science or free seat a table): from Nanotechnology on Builders take posts on the woods of the pad cities (up to 12 tiles away, the launch city first), take the mill off once Mars is done and Smart Materials known, clear when the city is at the last ship or a station. No wood for the Moon or Mars. Size by hand: a Forest 75, a rainforest 37 before the city's bonus; 4 woods a pad = 1 turn off the last ship and a station more in each pad = 1 turn off the flight. By the model 2 turns = +11 of 100 (a model).
1. Look, 60 maps 1012000000- (colosseum/why.jsonl, together with WHAT HOLDS THE COLOSSEUM UP): the dealt seats that launch must have cleared at least 300 Production into the last ship and the stations in the median. Less: repair once. No win rate read.
2. Test, 1,000 maps 1013000000- (chops/ab.jsonl): SHIP at +4 of 100 or more with z 2.5 or more, then 500 new maps above 0. Else CLOSED (one repair if the last ship does not leave sooner). Also read: last ship and landing turns, dealt against other seats of the same goals.

## THE COLOSSEUM CLAIM, REPEAT read (01:42 12-31, colosseum/c.jsonl, 500 maps 1010000000-): PASSES (above 0)
+2.59 of 100 (error 2.21, z 1.2); held at t80 61% against 7%; city-steps t80 +2.4, t100 +2.3. All 1,500 maps: +4.07 (error 1.32, z 3.1), Production t100 +2.4%, Science t100 +3.2%. The repeat alone, which nothing was picked by, says 2.6. The safety check (colship) decides.

## ALL ROUTES TO PINGALA'S CITY (written 02:12 12-31, before play)
Source: transcripts 349 ("90% of civilizations": Magnus internals or Moksha), 439 (Herson: every Trader to the Pingala city, "science for every trade route"), 690 ("double internals with Magnus and Pingala"). In the league rules Pingala's second-tier title domestic_trade pays each arriving own route +3 Science and +1 Food, and opens the Space Initiative. Our order puts it last: Researcher, Grants, then Magnus with two, Moksha, then the Campus buildings, the Space Initiative, domestic_trade.
Ours (colosseum/c, 2,029 Science and free seats): routes 1.1 at t40, 4.2 at t60, 6.8 at t80 (1.8 foreign), 8.1 at t100 (3.1). By hand +12 Science of 36 at t60, +20 of 113 at t80, +20 of 213 at t100, against the Campus title's 3 + 5 and doubled Great Person points in one city.
Rule (coin exp_hub, one Science or free seat a table): Researcher, domestic_trade, Grants, Campus buildings; from Rocketry on the Space Initiative right after domestic_trade.
Against it: free Science before t80 (+20%) won nothing in early/one.
1. Look with the 60 maps of colosseum/why: the title held at t60 by 8 of 10 dealt seats, and more routes into one city than others. 2. Test with the chops, 1,000 maps (chops/ab): SHIP at +4 of 100 and z 2.5, then 500 new maps above 0. Else CLOSED.

## ROUTES TO AN ALLY WITH WISSELBANKEN (written 03:14 12-31, before play)
Source: guide 226 ("I still switched entirely to external trade routes upon completing Diplomatic Service ... the clear point at which external trade routes completely outscale internal ... switch all of your trade routes to run to an ally"); Herson 439 ("in a normal multiplayer game you would form a research alliance with your neighbor and send trade routes to them using policy cards like Wisselbanken"; the Pingala hub is what they do when nobody can ally). League games allow one friend or ally a player; our tables do not limit it.
Ours (colosseum/c, 2,029 Science and free seats): Merchant Confederation at t80 72%, Wisselbanken 10%. Routes at t80 6.8, 1.7 foreign; t100 8.2 and 3.0; t125 10.2 and 7.6 (colship/base). The card is not on the Science list, and the base deck prices it by the routes already on the road. The AI's price of a destination (trade_route_yields_from) leaves out every card, the government (Democracy in the league +5 Food, +2 Production, +4 Gold to an ally or own city-state) and the city-states' bonuses; the city is paid all of them. The live seat reads the host's price and is not affected.
Rule (src/ai/advanced/allied_routes.rs, coin exp_allied, one Science or free seat a table): the exact pay prices a destination; Wisselbanken leads and Merchant Confederation steps back while the card would bring more, each Trader choosing anew; no 12-turn wait to ask for an alliance while there is none.
1. Look, 40 maps 1012500000- : the card held at t80 by half of the dealt seats or more, and more routes to a partner at t100 than the others. Else one repair (the likely one: the alliance or its civic comes too late; spcivic:* and ally:* are recorded). No win rate read.
2. Test with the hub and the chops, 1,000 maps from 1013000000- (chops/ab), one racer a table left without a rule: SHIP at +4 of 100 and z 2.5, then 500 new maps above 0. Else CLOSED. The exact price alone may ship as a correction if the rule is level.
The hub and this rule want the same Traders. If both pass, they are played against each other before either ships.

## WHERE DISTRICTS STAND read (04:15 12-31, sites/one.jsonl, 500 league maps)
POINTS, two adjacency points more a district: +10.82 of 100 (error 0.83, z 13.0) over all goals, +17.82 (1.91, z 9.3) for Science and free seats; there Science t80 +35 of 113, Production t100 +86 of 512, t125 +113. The strongest free gift so far.
Room by a better plot among what stands today: 0.26 a district (got 2.48, best near 2.74); times 5.4 a point = 1.4 of 100, for Science and free seats 0.26 x 8.9 = 2.3. Below the mark of 3: choosing better plots is CLOSED.
What that did not measure: building the neighbours. Zones earn 2.3 points at t80, 2.9 at t100, 3.1 at t125; players show 5 to 7. Aqueducts stand in 2.2 of 9.2 cities at t80 and 4.5 of 10.6 at t100, Dams in none. The more Aqueducts a city, the more points a zone (2.1 to 3.1).
Allies: 2% of Science and free seats have one at t60, 99% at t80 (2.9 each); the ally is not what keeps the routes at home. League lobbies allow one friend or ally a player, our tables give 5 to 7 friends: a difference in the rules, noted.

## OXFORD UNIVERSITY AND TWO TECHNOLOGIES read (04:15 12-31, oxford/a and b, 1,000 league maps): CLOSED
TWO TECHS +2.07 (error 1.69, z 1.2), below 3: the account "one technology a turn sets the date" is wrong in size. OXFORD +1.86 (1.71, z 1.1), below 4; held by 70% of its seats, median turn 110, so it did its work. The one repair is not taken: the gift caps what an earlier Oxford could bring at about 2.

## ZONES AND AQUEDUCTS LAID OUT FOR EACH OTHER (written 04:15 12-31, before play)
Source: 443 (trinda: "I'd carefully position nearly all of my cities so they can get intercity aqueduct setups for maximum industrial zone adjacency ... 300 production per turn by turn 55"), 189 (Herson: "aqueduct here, aqueduct here, and then two industrial zones between them ... super important"), 226 (Aqueducts, Quarries and strategic resources beside the zones; Craftsmen doubles, the coal plant pays the points again).
Found in our code: the payback list (production_first/returns.rs) has no entry for a Dam and counts an Aqueduct at 3 Production when Housing is tight, else not at all; what either gives the zone beside it is nowhere. An Aqueduct costs about 80 at Online and gives 2 points x 2 (card) x 1 to 2 (coal plant) = 4 to 8 Production a turn.
Rule (coin exp_setups, one Science or free seat a table): a zone goes on the city's plot with the most adjacency, counting 2 for each Aqueduct (one a city, neighbours' cities too) or Dam that could still stand beside it; an Aqueduct or Dam goes where it serves the most zones; and is built when it pays within 30 turns and sooner than anything else (production_first/setups.rs, Game::exp_setup_item).
1. Look, 40 maps 1015000000- (setups/look.jsonl): dealt seats' zones earn at least 0.7 points more than the others' at t100 AND have more Aqueducts and Dams beside a zone (zone:held). Else one repair by what the records say (zone:open = supports still missing, exp_setups_moved, exp_setups_begun). No win rate read.
2. Test, 1,000 maps 1016000000- : SHIP at +4 of 100 and z 2.5, then 500 new maps above 0. Else CLOSED (one repair if the points do not rise).

## THE COLOSSEUM RULE AS IT SHIPS, read (04:26 12-31, colship, 200 maps 1011000000- both ways): PASSES
Fires: Wonders t80 +0.34 a table (z 3.9), Amenity balance t80 +2.59 (z 6.5). Games won by a Science or free seat 66.3 -> 62.3 of 100 (error 3.4, z -1.2; 27 games lost, 19 won), above the mark of -2. The estimate is below zero: the rule helps a seat against others that lack it, the group does not gain. Ships as written.

## LOOK AT THE HUB, THE LAST CHOPS AND THE COLOSSEUM'S DELAYS read (04:33 12-31, colosseum/why.jsonl, 60 maps)
CHOPS: PASSES. 21 dealt seats launched; median 916 Production cleared into the last ship and stations (mark 300), 237 into the last ship alone. Goes to the test (chops/ab).
HUB: MISSES both marks. Title held at t60 by 34% (mark 80%), t80 95%; most routes into one city t80 1.7 dealt, 1.8 others. Causes: (1) Magnus and his two titles come first (97% at t60) and a seat has 5.2 titles then: t60 is not to be had without slower Settlers; (2) a city sends one route to each destination and its Trader comes home to it, ours move only for a Wonder or a launch, so two Traders of one city cannot both serve the hub.
COLOSSEUM: 50 claim seats; turns waited with a legal tile but a busy queue 179 (unit 55, building 53, district 40, settler 31), with no legal tile more; 22 seats held up 6 turns or more, 14 of them by the tile. By hand 3 turns sooner in half the seats = about 1 of 100: too small for any test we can play. CLOSED without a test.

## THE HUB'S ONE REPAIR (written 04:33 12-31, before play)
An idle Trader moves (TransferTrader, one turn) to the own city whose best route is worth 15% more than the best from here, no other Trader waiting there (src/ai/advanced/hub_transfers.rs, coin exp_hub). The title's date stays: the t60 mark is dropped because (1) makes it unreachable, not because of any win rate (none was read).
Look, 60 maps 1012500000- (allied/look.jsonl, with the allied routes): routes into one city at t80 at least 3.5 in the dealt seats' mean (1.7 before) AND Food + Production + Science of the routes at t80 above the others'. Else the hub is CLOSED.

## ROUTES TO AN ALLY, a fault found before play (04:33 12-31)
The look at 7f67fb20 never started. In it a seat's view already quoted each open route (player_view/route_quotes.rs), without cards or government, and that quote went first, so the exact price would not have been used when a Trader departs; and the card was weighed on the view, which hides a rival's districts. Now, by the coin, the quote itself is the whole pay, and a seat with every Trader on the road still reads it. Marks unchanged. Seeds as planned, 60 maps instead of 40.

## A FAULT IN THE ZONES AND AQUEDUCTS RULE, found by its own test before play (04:45 12-31)
plot_fits_placement answers no for every Aqueduct and Dam ("nobody asks for them"), so a zone's plot would never have counted a future one. Now asked as district_sites asks it (Game::exp_takes_a_support), and a test compares the two plot by plot. Marks and seeds unchanged.
All looks and the test from here on are played on a main that has the Colosseum rule (#13332) in every Science seat; exp_colosseum is no longer dealt.

## HOUSING, looked at again (05:13 12-31)
Science and free seats, 5,980 of them: 5.0 citizens a city at t60, 6.4 at t80, 8.5 at t100 (players 10 to 16 at t60 to t70); 67% of cities within 2 of their Housing at t60, 45% at t80. Winners stand above their table by 0.46 sd in citizens a city at t60 and 0.69 at t80 (Production 0.90 and 1.09). Free +3 Housing from t30 was +4.6 of 100 over all goals (gifts/eight), +5.7 Science, +6.6 free. Granaries stand in 1.0 of 4.7 cities at t40, 4.5 of 7.0 at t60, 7.6 of 9.2 at t80. No rule of ours pays for it yet.

## THE REPUBLIC'S CARD INSTEAD OF AUTOCRACY'S (written 05:13 12-31, before play)
Source: 226 ("Republican Legacy which grants plus one amenity and plus one housing to every city with a specialty district is one of the most powerful cards in the entire game ... I keep this policy card in for nearly the entire game"); Herson 189 (Autocracy first, later Classical Republic "because it is just a bit better"); 198.
Ours: gov_autocracy held by 94% of Science and free seats at t80, 98% at t100, gov_classical_republic by none. #13037 compared the governments (Autocracy +8% Production at t100, wins level), not the cards: the Republic's card is on no list of ours and loses its seat to any listed card.
By hand from the free gifts (a third of +3 Amenities and of +3 Housing): t100 about +36 and +9 Production, +26 and +9 Science, against Autocratic Legacy's about +16 Production, +16 Food, +6 of the others.
Rule (src/ai/advanced/league_republic.rs, coin exp_republic, one Science or free seat a table): Autocracy until the Plaza is begun, the Republic on the next civic, its card among the first of the deck.
1. Look, 40 maps 1017000000- (republic/look.jsonl): the card held by at least 80% of dealt seats at t80 AND t100, and Amenities (amenity_balance) at t100 above the others'. Else one repair. No win rate read.
2. Test, 1,000 maps from 1018000000-, together with the zones and Aqueducts if those pass their look: SHIP at +4 of 100 and z 2.5, then 500 new maps above 0. Else CLOSED.

## FOUR LOOKS READ (05:42 12-31; no win rate read)
- HUB (allied/look.jsonl, 60 seats): 3.83 routes into one city at t80 (mark 3.5, others 1.75); Food + Production + Science of routes 51.7 against 33.2. PASSED. exp_traders_moved reads 0 because it is counted on the seat's own view, which is rebuilt each turn; routes start from 5.27 cities against 2.79, so the Traders do move. exp_setups_begun is lost the same way.
- LAST CHOPS: median 914 Production cleared into the last ship and its stations (mark 300). PASSED again.
- ZONES AND AQUEDUCTS (setups/look.jsonl, 40 seats): 3.92 points a zone at t100 against 2.97 (mark +0.7); Aqueducts and Dams beside a zone 0.86 against 0.35. PASSED.
- ALLIED ROUTES (56 seats): Wisselbanken held by 41% at t80. The mark was half: MISSED. Routes to a partner at t100 3.86 against 1.97: met. The card's civic, Diplomatic Service, is learned at a median of t78 (tenths 74 to 87), which I had not looked up when I set the mark at t80; at t100 70% hold it. DEPARTURE FROM THE PLAN: it goes into the test as it is, because each rule now has its own coin and a fourth rule costs no games. That uses up its one repair: below the mark in the test it is CLOSED.
- THE REPUBLIC'S CARD (republic/look.jsonl, 40 seats): held by 72% at t80 (mark 80%): MISSED; 98% at t100; amenity_balance +3.2 at t100. Policies pay +10 Amenities, but the seat then builds fewer Arenas and Entertainment Complexes and has fewer luxuries. Production -27 at t80 (z -3.0) and -58 at t100 (z -2.4), Science -17 and -33: my estimate by hand (+36 Production) was wrong. 68% had left Autocracy by t40; the first building stands in 62% at t60.
  Its one repair: change only while the Plaza's first building is being built. Second look, 40 maps 1017100000- (republic/look2.jsonl): the card held by at least 80% at t100, AND Production and Science at t80 and t100 none below the others' by z -2. Else CLOSED. If it passes: 1,000 maps of its own.

## THE TEST OF FOUR RULES TOGETHER (written 05:42 12-31, before play)
1,000 league maps, 1020000000- and 1020500000- (five/a.jsonl, five/b.jsonl), commit bee91e1c165115b8b7fc9b9fdc3a596fed7caf54. Each Science or free seat holds each of HUB, CHOPS, ALLIED, SETUPS by a coin of its own, read by five/read_five.py inside each table. It replaces chops/ab.txt and setups/ab.txt, which are not played.
About half of all such seats hold each rule, so the expected error is about 1.2 of 100 against 1.6 with one seat a table. Mark for each: +3 of 100 AND z 2.5 (it was +4, set for the larger error), then 500 new maps above 0 before it ships. Else CLOSED. Read once, when both halves are in.
HUB and ALLIED both want the same Traders: if both pass and the term for both together is worse than minus the smaller of the two, only the better one ships.

## THE REPUBLIC'S CARD, second look read (06:22 12-31; no win rate read)
republic/look2.jsonl, 40 maps, 40 dealt seats of 163. Science at t80 -13.6 (z -2.3): below the limit of z -2: CLOSED, its one repair is used. Production -14.6 at t80 (z -1.8), -36.5 at t100 (z -1.9); Culture at t80 -16.2 (z -2.5); citizens -4.5 at t100 (z -2.4). The Amenities do not come: +3 at t100 (z +1.3).

## CLOSED BY SIZE THIS HOUR
- HOUSING AS A PAID RULE: free +3 is +4.6 of 100, and the Granary and Aqueduct claims for a capped city already run at league tables (granary_claims_the_bound_queue.rs, aqueduct_claims_the_capped_queue.rs).
- PANTHEON BY THE LAND: #13141, 1,530 maps, about 4% yields, +0.8 of 100.
- INDUSTRIALIZATION EARLY: already on the road (production_first.rs).

## THE LEAGUE'S WONDERS WERE NOT THE LEAGUE'S (found 12-31)
Our league rules lacked what 16 Wonders do in 7.5.1 (Sankore: +1 route, +1 Science and +2 Gold on every route; Great Zimbabwe +2 routes and 2 Traders; Chichen Itza and Mont St. Michel pay the whole empire; and others). The generator only counted such rows. All batches up to and including five/a and five/b are played without them. PR #13394 corrects the rules. Whatever passes in five/ is confirmed on 500 new maps WITH the corrected Wonders.

## NEXT, PRICED FREE BEFORE ANY RULE (marks to be written before play)
Late Culture (+40 a turn from t75), a third-tier government at t100, Sankore at t80 and Forbidden City at t90 as gifts, each by a coin of its own.

## THE LEAGUE'S BUILDINGS WERE NOT THE LEAGUE'S EITHER (06:45 12-31)
PR #13397: Water Mill +1 Production on every Farm of the city, Bank +2 Gold on each route out and +1 to senders, Stock Exchange +4 and +2, Harbor +1 Housing, Neighborhood +2 Food, and others. Nothing in our AI reads these effects, so a Water Mill is priced at its own 1 Food and 1 Production.

## THE AI READS WHAT THE LEAGUE'S BUILDINGS PAY (coin exp_mills, written 06:45 12-31, before play)
Rule: in the ordinary building score and in production_first's arithmetic, a building is also worth what its farm, coast, fishery and route effects would pay in this city today (Farms counted up to its citizens). Dealt by a coin of its own to each Science or free seat, on the corrected rules.
1. Look, 40 maps 1021000000- (mills/look.jsonl): Water Mills standing at t60 in dealt seats at least 1.3 times the others', and Production at t60 and t80 not below the others' by z -2. Else one repair. No win rate read.
2. If it passes it goes, with every rule that passes five/, into 500 new maps on the corrected rules. It is a correction of a price, so it ships unless it costs: wins above -2 of 100 AND Production at t80 above the others'. No claim of a gain in wins is made from it unless z 2.5.

## NUCLEAR PROGRAM FOR THE RESEARCH LABS (coin exp_labs, written 06:53 12-31, before play)
Found by the row check: in the league Nuclear Program (after Ideology alone, 1,715 Culture before speed) gives every Research Lab +3 Science. It was missing from our rules and is on no list of our AI. Science winners know 33 to 38 civics at t125 and need 28 for it.
By hand: 9 Labs = +27 Science, about 35 with the city's percentages, some 5% from t125 on: under one turn sooner, about +3 of 100. Too small to claim from any test we can play.
Rule: a Science or free seat aiming at Science with a third-tier civic (or 8 card slots) and 4 Labs takes it before the Space Race civics.
Treated as exp_mills is: a corrected price, played by its own coin in the 500 maps on the corrected rules; ships unless it costs (wins above -2 of 100 AND Science at t125 above the others').
Both coins are dealt in the look at 1021000000- (06:56, before play). LABS' marks there: seats with the coin know Nuclear Program at the end at least 30 of 100 more often than the others, and Science at t125 not below theirs by z -2. Else one repair.

## FOUR LATE GIFTS, PRICED FREE (written 07:02 12-31, before play; 500 league maps 1022000000-, corrected rules, late/one.jsonl)
Why: league players praise Culture, early third-tier governments, Sankore and the Forbidden City. Our Science seats make 33/102/119/180 Culture at t60/80/100/125 and only 14% have a third-tier government by t120.
In the league Communism pays 1 Production a citizen in every city with a Governor and 10% Science in cities with a Campus. The way to it is 28 civics, 17,650 Culture before speed and Inspirations.
Each to a Science or free seat by a coin of its own: CULTURE 40 a turn from t75; THIRD the civic Class Struggle at t100; SANKORE at t80 and FORBIDDEN CITY at t90 in the capital.
Mark on wins of Science and free seats: +5 of 100 at z 3 -> a paid rule is written (THIRD and CULTURE: the civic path; the Wonders: a claim). Below that CLOSED, no second look at other seeds.
First read whether the gift did its work: THIRD's seats govern by a third-tier government at t110 at least 50 of 100 more often than the others; else that reading is void and gets one repair.

## A SCIENCE SEAT FILLS ITS MUSEUMS (coin exp_digs, written 07:15 12-31, before play)
Why: Herson (part 439) calls Archaeologists "insanely good": 6 Culture an Artifact in the league, 18 a Museum, 36 themed. Only a Culture seat of ours trains one (-10,000 for the rest), (the Museum counts first written here were wrong, see the correction below).
Their Culture: 100 at t80, 119 at t100, 181 at t125. An Archaeologist is 200 Production at Online, under half a turn of the empire's 507 at t100.
Rule: culture_digs_every_site as it stands, for a seat whose goal is Science. No other change.
1. Look, 40 maps 1023000000- (digs/look.jsonl), dealt with exp_mills and exp_labs: the others own fewer than 1 Artifact at t120 (else the premise is wrong and it is CLOSED), dealt seats at least 3 more at t120, Production at t100 and t120 not below by z -2. Else one repair. No win rate read.
2. Its worth is bounded by the CULTURE gift (40 a turn from t75): two full Museums are about 36 a turn from t115. If that gift gives under +5 of 100, this can only ship as a cheap correction: in the 500 maps, wins above -2 of 100 AND Culture at t125 above by z 3.
CORRECTION (07:16, before play): the museum counts above were misread (rows hold tenths plus 10,000). Right: Science and free seats own 0.2/0.9/1.7 Theater Squares and 0.0/0.14/0.33 Archaeological Museums at t80/100/120 (26% have one at t120). So few Museums stand empty; what they lack is Theater Squares. The look's marks stay: they do not rest on the wrong number, and the rule also asks for the first Museum where a Square stands. Expected effect is now small.

## WHERE THE CIVICS GO (a look with no rule, 07:19; rows of digs/look.jsonl, spcivic:NAME = the turn each civic was known)
Herson (439): "we're ignoring these leaf civics ... rushing down the middle" to Ideology and a third-tier government, which stands before turn 80 at 320 Culture a turn. Ours: 28 civics lie on the way to Class Struggle, the median Science seat knows 27.5 civics at t100 and 34 at t125, yet 15% govern by a third-tier government at t120.
Question: how much Culture goes to civics off that way before Class Struggle is known, and how many turns sooner would it come without them? If the median seat could have it at least 8 turns sooner, a rule "down the middle" is written (its worth bounded by the THIRD gift); else CLOSED.

## THE LOOK AT exp_mills AND exp_labs read (08:07 12-31, mills/look.jsonl, 40 league maps, 169 seats; no win rate read)
MILLS PASSES BY THE LETTER: Water Mills at t60 0.27 a seat against 0.17 (1.6 times, mark 1.3), but that is noise (+0.06, error 0.13): almost nobody has one at t60. Production t60 -0.7 (z -0.2), t80 +9.8 (z +1.3).
What it does: Banks at t100 +1.4 (z 5.3), Stock Exchanges +1.0 (z 5.5), net Gold t100 +78 of 137 (z 4.1), Production t125 +66 of 770 (z 2.6, error of the two-rule fit), Science t125 -17 of 494 (z -0.7). Water Mills t100 +0.4 (z 1.2). To watch in the 500 maps: Science.
LABS PASSES: Nuclear Program known at the end 91% against 2% (mark +30), median t129; Science t125 +12 (z +0.4).
Both go into the 500 maps on corrected rules with whatever passes five/.
Seen beside it: Class Struggle is known by 95% of the others at the end, median t130 (quarters t124 to t134), so a third-tier government governs some 18 of 148 turns.

## WHY SCIENCE SEATS' CULTURE STANDS STILL FROM t80 TO t100 (08:10 12-31; 498 Science and free seats, league rules, no win rate read)
Culture 32 as the second age begins (t61), 66 ten turns on, 104 as it ends (t83-84), 94 five turns later, while districts go 19 to 32. It fell from t80 to t90 in 297 of 498 seats.
Reading: this fits Pen, Brush and Voice (+2 Culture a specialty district) ending with the age. The rows do not record the dedication, so this is inferred, not measured.
The players take the same two dedications (Pen, Brush and Voice first; Free Inquiry second with good hubs). The AI already prices both by what they pay: NO RULE for dedications.
What the players have and we do not is lasting Culture under it: Theater Squares, 0.2 a seat at t80.
IF THE CULTURE GIFT PASSES (late/, mark unchanged): the paid rule is a Theater Square with Amphitheater and Archaeological Museum begun before t84, so its Culture arrives as the age's ends. IF NOT: CLOSED with it.

## THE 1,000-MAP TEST OF FOUR RULES read once, both halves in (08:55 12-31; 997 tables with a Science or free seat, 3,957 seats)
Marks: each +3 of 100 AND z 2.5. Wins of the others about 15 to 17 of 100 (a tenth is an equal share).
HUB     +4.69 (error 1.46, z 3.2): PASSES. Science t80 +12.0 (z 8.6), t125 +36.6 (z 5.8); Production t100 +27 (z 5.4); citizens t125 +6.8 (z 10.4).
SETUPS  +4.02 (error 1.51, z 2.7): PASSES. Production t100 +28 (z 5.4), t125 +42 (z 6.2); Science t125 +18 (z 2.7).
CHOPS   +0.30 (error 1.54, z 0.2): CLOSED.
ALLIED  +1.02 (error 1.53, z 0.7): CLOSED. (HUB and ALLIED together +0.4, error 2.9.)
Played on the league rules BEFORE the corrected Wonders, buildings and free resources.
NEXT: HUB and SETUPS on 500 new maps on the corrected rules, each above 0, or CLOSED. exp_mills and exp_labs are dealt there too, by their own marks.

## THE LOOK AT exp_digs AND THE CIVIC ORDER read (08:56 12-31, digs/look.jsonl, 40 league maps, 162 seats)
CIVIC ORDER: CLOSED. 143 of 162 seats learn Class Struggle, median t127. Culture spent off its way before that: median 8% (Mysticism, Military Tradition and Training, Theology, Exploration, Mercenaries, Divine Right). Without it 4 turns sooner (quarters 4 to 5); the mark was 8. The gap to the players is Culture income, not order.
DIGS: MARK MISSED. Artifacts at t120 0.79 against 0.16 (mark +3); others below 1, so the premise holds. The limit is the museum: 0.5 a seat at t120, 1.7 Theater Squares. Production t100 z -0.6. Its one repair would be the museum itself, which is the Theater rule: it waits for the Culture gift and is closed with it. Not dealt in the confirmation.

## THE CONFIRMATION (written 08:57 12-31, before play): 500 new league maps 1024000000- (confirm/one.jsonl), commit b650fd18733ecce8888d50ba27ed30c4b44f4d71, corrected Wonders, buildings and free resources, main of today
Each Science or free seat holds each of HUB, SETUPS, MILLS, LABS by a coin of its own; read once by COINS=exp_hub,exp_setups,exp_mills,exp_labs five/read_five.py when all 500 are in.
HUB, SETUPS: wins above 0 = SHIPS; at or below 0 = CLOSED.
MILLS, LABS: the marks written before (wins above -2 of 100 AND Production t80 above the others' for MILLS; as written for LABS).

## DISTRICTS PLACED FOR THEIR NEIGHBOURS TOO (coin exp_together, written 09:11 12-31, before play)
Source: 439 (Herson: "I want to boost the adjacency bonus on this from two to three. So I put another district next to it"), 189 (the Plaza where two Campuses can touch it and each other: +3 each), 148 (Holy Sites placed to feed Harbors).
Ours: a plot is ranked by what the new district earns there. Only Aqueduct, Dam, Canal, Neighborhood (a capped nudge) and the Plaza count what they give. It costs no Production.
Rule (Game::exp_together_item): an order for a Campus, Theater Square, Commercial Hub, Harbor, Holy Site, Industrial Zone, Plaza or Diplomatic Quarter goes to the city's plot where its own points plus what it adds to our districts beside it are highest, if that is at least 1 more. Gold and Faith points count half. Never onto coastal lowland it was not on.
Size: POINTS gave 2 a district for +17.8 of 100, so +3 of 100 needs about +0.35 a district.
1. Look, 40 league maps 1025000000- (together/look.jsonl), dealt with exp_setups by separate coins: points a paid district at t100 (am100:ad:*, all families together) at least +0.35 for dealt seats AND Production t80 and t100 not below by z -2. Else one repair; if points rise by less than +0.15 no repair: CLOSED by size. No win rate read.
2. If it passes: 500 new league maps by its coin, +3 of 100 at z 2.5 -> ships; else CLOSED.

## THE FOUR LATE GIFTS read once (09:18 12-31; 497 tables, 1,957 Science and free seats, corrected rules)
Mark +5 of 100 at z 3.
THIRD (Class Struggle at t100)  +9.50 (error 2.17, z 4.4): PASSES. Did it work: a third-tier government rules 92% at t120 against 25% (the rows have t100, t120 and t140, not the t110 the mark named). Science t125 +46 of 536 (z 5.0), Production +48 (z 5.1), citizens +6.3 (z 6.7). Civic known at t101 against t125.
SANKORE (free at t80)           +6.83 (error 2.08, z 3.3): PASSES. Science t100 +21 (z 5.0), t125 +38 (z 4.1).
CULTURE (+40 a turn from t75)   +4.69 (error 2.20, z 2.1): BELOW THE MARK, CLOSED; with it the Theater Square rule and exp_digs.
FORBIDDEN CITY (free at t90)    +2.87 (error 2.15, z 1.3): CLOSED.
Next by the marks: a rule for the civic path to a third-tier government, and a claim for the University of Sankore.

## THE WAY TO A THIRD-TIER GOVERNMENT, SIZED (09:22 12-31, no games): NO RULE
Class Struggle 24 turns sooner is worth +9.5, so about 0.4 of 100 a turn. What can bring it sooner: off-path civics 4 turns (free); Inspirations missed on the way (boosts/one, 2,940 seats): Scorched Earth 215 Culture, Nationalism 180, Natural History 156, Mobilization 151, Humanism 115, 817 in all or some 6 turns, for two Field Cannons, a formal war, a museum with its district, three Corps and an Artist. Together at most +4 before paying, some +2 after. The rest is Culture income, and +40 a turn free missed its mark. CLOSED by size.

## THE LEAGUE'S ROUTE AND LAND WONDERS PRICED RIGHT (coin exp_wonders, written 09:22 12-31, before play)
Found: the AI gives no value to a Wonder's extra Trade Routes, free Traders, Sankore's pay on every route, Chichen Itza's Rainforest and Mont St. Michel's Floodplains across the empire. Great Zimbabwe (+2 routes, 2 Traders) stood in 38 of 100 tables at t120 (five/), with a Science or free seat in 5; Sankore in 43 and 15.
Sankore free at t80 was worth +6.8. A claim like the Colosseum's kept a third of the free worth (12.5 -> 4.1), so about +2 here: too small to see alone. So it is a corrected price, not a claim.
Rule (add_league_route_and_land_wonders): a route more is worth what the seat's routes pay now; Science and Gold for every route; worked Rainforest and Floodplains; a Trader as a free unit.
1. Look, 40 league maps 1026000000- (wonders2/look.jsonl): dealt seats hold Great Zimbabwe or Sankore at t120 at least twice as often as the others and by 5 of 100 more; Production t100 not below by z -2. Else one repair. No win rate read.
2. Then 500 new league maps with what else is due: ships as a correction unless wins are below -2 of 100 or Science t125 is below by z -2. A gain is claimed only at z 2.5.

## THE CONFIRMATION READ (once, 09:51 12-31; confirm/one.jsonl, 498 tables, 1,995 seats, corrected rules)
HUB +4.65 of 100 (error 2.01, z 2.3): above 0, PASSES, ships as #13422. Science t125 +33 of 522, citizens +6.3. With the 1,000 maps before: +4.7 (error 1.2, z 4.0).
SETUPS +1.55 (error 1.94, z 0.8): above 0, PASSES by its mark, ships as #13425; alone it proves nothing. Production t125 +52 of 821 (z 6.0). With the 1,000 maps before: +3.1 (error 1.2, z 2.6).
MILLS -1.48 (error 2.03), Production t80 -4.6 (z -1.6): its mark asked for Production above the others'. CLOSED.
LABS -2.35 (error 2.05): below -2. CLOSED.

HUB merged as 7dbed25 (#13422), SETUPS as 1481fff (#13425), 12-31 by 10:06. League batches from main after these hold both rules in every Science seat of the league at ten.

## COINS LEFT OFF THE ROWS (found 10:16 12-31, before either look was read)
exp_together and exp_wonders are not in the list readings.rs writes. The deal follows from the seed alone: coins.py computes it again, and agrees with all 16,146 recorded coins of confirm/, late/ and mills/. Both looks are read with coins.py; marks unchanged.

## THE TWO SHIPPED RULES AT OTHER TABLES (written 10:16 12-31, before play; draft #13434)
#13422 and #13425 answer only for a Science seat at a league table of ten. Standard rules pay a zone the same 2 for an Aqueduct, Dam or Canal, and other goals build zones too. The shipped code itself, armed by coins: exp_zones for every measured seat, exp_hub for Science and free seats under the league's rules. Three batches of one commit:
A. league rules, 8 seats, no Barbarians, 400 maps 1030000000-
B. standard rules, 8 seats, 400 maps 1030400000-
C. the league table of ten, 300 maps 1030800000-, read for the six goals that are not Science or free (those hold both rules already)
ZONES: passes the first step if wins over A, B and C together (each regressed inside its tables) are above 0 at z >= 2.5. Then it goes on for each table where its own wins are above 0 and Production t100 is up at z >= 2, on 500 new maps a kind, and ships there if above 0 again. By goal it is only looked at.
HUB (A, Science and free seats, some 1,280): goes on to 500 new maps if wins >= +3 of 100 at z >= 1.5 and Science t80 is up at z >= 3.

## DISTRICTS PLACED FOR THEIR NEIGHBOURS TOO, look read (10:16 12-31, together/look.jsonl, 40 maps, 166 seats, no win rate read): CLOSED BY SIZE
Points a paid district at t100 +0.02 (error 0.09; mark +0.35, floor +0.15), t125 +0.03. Production t80 z -1.0, t100 z -1.0.
Did it act: yes, a little. When ordered, a district had 2.20 points (own and given) against 2.69 on the city's best plot; with the rule 2.25 against 2.65, so it took 0.09 of the 0.49. What is left is mostly gains under the one point the rule asks for (inferred). No repair, as written: even all of 0.49 at the order is not what stands at t100.

## WHY FREE HOUSING WINS, AND FOOD AT A DISTRICT SLOT (written 11:14 12-31, before play; 500 league maps 1027000000-, growth/one.jsonl)
Source: transcript 390, Herson's midgame guide: never build Banks; chop cattle, wheat, rice, sheep and marsh first, because the citizen it brings opens the next district slot at today's price (6 to 7, 9 to 10), and a harvest passes the Housing penalty. No Builder of ours ever harvested a resource. A harvest pays about 29 Food at t60, near one citizen at 5 to 6 (27 to 33).
Read again from gifts/eight.jsonl (2,025 Science and free seats): free +3 Housing +9.4 of 100 (z 4.9) with +3.6 citizens at t60, +5.0 at t80, but Science t80 +21.6 of 155 (z 8.1), t100 +44. The Food gift (where/foodnew) gave as many citizens at t80 (+4.7) and Science +3. So citizens do not explain it. Guess: with Housing free the claims for Granaries and Aqueducts stay quiet and Campuses stand sooner.
Three coins a Science or free seat, main of today (hub and zone layout in all of them), corrected rules:
- exp_housing: +3 in every city from t30. A diagnosis: n:granary, n:aqueduct, n:campus, n:library at t60 to t100 and Science. The guess is right if Granaries and Aqueducts fall and Campuses at t80 rise at z >= 2.
- exp_no_rush: the two claims (granary_claims_the_bound_queue, aqueduct_claims_the_capped_queue) stay off. Wins >= +3 of 100 at z >= 1.5 -> 500 new maps, ships at z >= 2.5 over both with each above 0. Else CLOSED.
- exp_slot_food: the Food of one harvest on t42, 48 ... 84 to the city whose next citizen opens a district slot. A price: >= +5 of 100 at z >= 2.5 -> write the paid harvest. Else food harvests are CLOSED.
Read once: COINS=exp_housing,exp_no_rush,exp_slot_food five/read_five.py growth/one.jsonl, when all 500 are in.

## THE LEAGUE'S ROUTE AND LAND WONDERS read (11:15 12-31, wonders2/look.jsonl, 40 maps, 158 Science and free seats: 78 dealt, 80 not)
Great Zimbabwe or Sankore at t120: 6.4 v 5.0 of 100 (the mark: twice as often and 5 more). Zimbabwe in no Science or free seat, dealt or not; other goals 17 of 242. Production t100 498 v 529 (z -1.6). MARK NOT MET.
Why: these seats hold about 1.6 Wonders each at t120 and the most common are Colosseum 37, Great Library 30, Etemenanki 28, Pyramids 28. A better price moves few of their choices.
The one repair would have to be a claim, and a claim for Sankore was sized at about +2 of 100 before play: too small to see in 500 maps. CLOSED BY SIZE, no repair, no 500 maps.

## LIANG'S CITY PARKS, FREE (written 11:17 12-31, before play; 500 league maps 1028000000-, parks/one.jsonl)
Source: transcript 349, Herson on Governor titles: of the first five titles three go to Liang for City Parks, and she moves from city to city; "those extra amenities and housing are the secret behind the phenomenal scaling of this build". In the league's rules a Park is 3 Science, 2 Culture, 1 Amenity and 2 Housing, one a city, and stays when she leaves.
Ours: Liang in 4% of 1,995 Science and free seats at t100, so next to no Park. Titles spent: median 5 at t60, 9 at t80, 11 at t100; the later ones are Moksha's connoisseur and Magnus' surplus_logistics, vertical_integration, black_marketeer. Free +3 Housing won +9.4 of 100, free +3 Amenities +13.5.
Coins: exp_free_parks: one Park every fifth turn to the largest city without one that has open flat ground, from t70 (titles seven to nine; no title, no Builder charge taken). exp_parks_soon: the same from t50 where both are dealt (Herson's timing). Quarter soon, quarter late, half none.
Marks, Science and free seats: LATE against none >= +5 of 100 at z >= 2 -> write the paid rule (Liang after Pingala's route title, her two titles, round the cities, a Builder charge each). SOON against none >= +8 at z >= 2.5 and above LATE -> the paid rule puts her before Pingala. Neither -> CLOSED. Did its work: exp_parks_given >= 4 at the end in 80% of the dealt.
Read once when all 500 are in.

## LIANG LAYS THE CITY PARKS HERSELF (coins exp_liang, exp_liang_soon; written 12:13 12-31, before play)
Rule (league_parks.rs), Science and free seats of the league at ten: three titles for her (appointed, reinforced_materials, parks_and_recreation) once Pingala has domestic_trade, or with exp_liang_soon once Magnus has provision and industrialist; she goes to the largest city with room for a Park and none yet, and on when it stands; the nearest Builder is sent ahead.
1. Look, 40 league maps 1029000000- (liang/look.jsonl): am:parks at t100 >= 3 and at t120 >= 5 in the seats with exp_liang, 0 to 0.3 in the others; Production t100 not below by z -2. Else one repair. No win rate is read.
2. 500 new maps ONLY IF the free Parks pass (parks/one: LATE >= +5 of 100 at z >= 2, or SOON >= +8 at z >= 2.5). Mark then: wins >= +3 at z >= 1.5 -> 500 more, ships at z >= 2.5 over both with each above 0.
Dropped the same hour: planning the opening round the district discount (Russian guide 727): 35% of a district's price on perhaps a third more of 28 districts by t100 is about 300 Production of some 20,000; 565 Production free in the capital won nothing.

## LIANG'S ROUND, look read (13:02 12-31, liang/look.jsonl, 40 maps, 160 Science and free seats: 88 with the rule, 72 without; no win rate read)
Parks in the seats with the rule: t80 1.6, t100 3.1 (mark 3), t120 3.4 (mark 5): MISSED. Others 0. Production t100 +0.1 (z 0.0). So one repair is due, after the cause is known.
Beside the marks: Science t80 +9 of 121 (z 1.5), t100 +22 of 234 (z 1.5); Culture t100 -12 of 128 (z -2.2), t125 -33 of 205 (z -2.1): the titles come out of Moksha's connoisseur. Soon looks no better than late (46 and 42 seats).
Next: 12 maps 1029000040- with readings of what stops her (room left in cities without a Park, her stay, the nearest Builder). A diagnosis, not the repair. The repair is made only if the free Parks pass.

Cause found by reading the engine (13:03), so the 12 maps are not needed: a Builder lays nothing over an improvement, and park_ground counted a Farm as open ground, so Liang waited for good wherever all flat ground was farmed. THE ONE REPAIR: the Builder takes the Farm away first (a turn, no charge). Second look, liang/look2, 40 maps 1029000100-, same marks, only if the free Parks pass; missed again -> CLOSED.

## WHOSE POINTS WIN, AND CITY SITES CHOSEN FOR THEM (written 13:11 12-31, before play; 500 league maps 1032000000-, points/one.jsonl)
Why: two points more a district won +17.8 of 100 for Science and free seats, the strongest free gift. The shipped layout rule took zones from 2.9 to 3.8 points at t100 (confirm/one) and has 0.4 supports a seat left to build; players show 5 to 7. Campuses stand at 2.5, Commercial Hubs at 3.7. trinda and Herson choose where they found cities by this; our site score counts it at half weight, 24 points at most.
Coins, each Science or free seat by its own: exp_points_campus, exp_points_zone, exp_points_gold (Commercial Hub and Harbor): two free points for that family alone. exp_sites: the site score counts district points four times as much (share 2.0 for 0.5, cap 96 for 24).
Marks: the three prices are descriptive: a family below +3 of 100 for two points gets no rule of its own; the next rule aims at the dearest. SITES: goes on to 500 new maps if wins >= +3 of 100 at z >= 1.5 and cities at t60 are not below by z -2; its work: points a district at t100 up by 0.15 or more over Campus, zone and Hub. Points up but no wins, or no points -> CLOSED, one repair only if the points do not move.
Read once when all 500 are in: COINS=exp_points_campus,exp_points_zone,exp_points_gold,exp_sites five/read_five.py points/one.jsonl.

## LIANG'S CITY PARKS, FREE, read once (13:27 12-31, parks/one.jsonl, 498 tables, 1,992 Science and free seats: 994 none, 523 late, 475 soon; 9.6 Parks each, 95% have 4 or more)
SOON (one every five turns from t50) +10.44 of 100 (error 2.69, z 3.9), above LATE by 6.3 (z 2.0): PASSES. Science t80 +13 of 128 (z 5.5), t125 +61 of 565; Culture t100 +17 of 127 (z 7.3).
LATE (from t70) +4.14 (error 2.51, z 1.6): below +5 at z 2: MISSED.
So the paid rule puts her before Pingala, as written. Its first form (after Pingala's route title) is dropped.

## LIANG LAYS THE CITY PARKS HERSELF, final form and second look (written 13:29 12-31, before play)
Two orders of titles, by coin among the seats with exp_liang: HERSON (Magnus, his title for Settlers, then her three; Parks from about t58) and FIRST (exp_liang_first: her three before Magnus; about t46, when Games and Recreation is known). Changes since the first look: a Farm is taken away first; her city trains a Builder where none is within nine tiles; what she waits for is counted each turn t40-t120 (exp_park:*). The order after Pingala is dropped with LATE.
1. Second look, 40 league maps 1029000100- (liang/look2.jsonl): am:parks at t80 >= 3 and at t120 >= 6 in one of the two orders, Production t100 not below by z -2 there. No win rate is read. An order that misses is dropped; both miss -> CLOSED.
2. Then 500 new maps 1029001000- with what is left: wins >= +3 of 100 at z >= 1.5 -> 500 more, ships at z >= 2.5 over both with each above 0.

## WHY FREE HOUSING WINS, read once (13:50 12-31, growth/one.jsonl, 499 tables, 2,000 Science and free seats)
HOUSING (+3 a city from t30) +8.15 of 100 (error 2.15, z 3.8); before: +9.4. Diagnosis PASSES: Granaries t60 -2.46 of 3.25, Aqueducts t80 -2.76 of 1.82 (mean of both arms), t100 -2.33; Campuses t80 +0.66 of 3.30 (z 8.7), t100 +0.99 of 6.45 (z 9.7), Universities t100 +1.05; population t80 +6.5 of 65; Science t100 +46 of 254 (z 9.2).
NO_RUSH (both claims off) -0.32 (error 2.18, z -0.1): CLOSED. Without the claims the seats build as many Granaries and Aqueducts by t80, so the claims are not what costs.
SLOT_FOOD (Food to a city short of its next district) +2.79 (error 2.13, z 1.3), mark +5 at z 2.5: CLOSED, no paid harvest.
Next question: Housing that costs no Production (cards, Farms and pastures, fresh water).

## THE MEDINA QUARTER CARD (written 13:52 12-31, before play; a third coin, exp_medina, in Liang's 500 maps 1029001000-)
Why: +3 Housing a city won +8.2 and +9.4 of 100. In the league's rules this card houses one citizen for each specialty district (2.05 a city at t80, 2.96 at t100, 3.6 at t120). 16% of Science and free seats hold it at t80 and 17% at t100, because its rule (medina-quarter-houses-the-districts) is on for some lines of rules only.
Rule: a Science or free seat holds it from one and a half districts a city on, in the slot of Urban Planning, Town Charters, Serfdom, Caravansaries, Colonization, Triangular Trade or Public Works; never of a Science card or Liberalism.
Marks: its work: held by 60% or more at t100 with the coin. Wins >= +3 of 100 at z >= 1.5 -> 500 new maps, ships at z >= 2.5 over both with each above 0. Else CLOSED BY SIZE.

## WHOSE POINTS WIN, read once (14:05 12-31, points/one.jsonl, 496 tables, 2,005 Science and free seats)
Two free points: CAMPUS +9.94 of 100 (error 2.12, z 4.7), GOLD (Hub, Harbor) +6.52 (2.10, z 3.1), ZONE +5.69 (2.15, z 2.6). All above +3. Campus is dearest: 1.2 more Campuses at t80 (3.24 mean) and 1.1 Libraries, 0.6 fewer zones and hubs; Science t80 +19 of 141, t100 +50 of 257; Production t100 -18, t125 -64.
SITES (district points count four times in the site score) +3.44 (2.14, z 1.6), cities t60 0.00; its WORK MISSES: points a district t100 +0.01 (mark +0.15) in every family. Its wins cannot come from what it does. One repair allowed; not queued before the Campus question is answered.

## BOTH SHIPPED RULES AT OTHER TABLES, read once (14:05 12-31, wider/, 1,100 tables)
ZONES (layout rule for every goal): 8 players league +0.84 (1.34), 8 players standard +0.48 (1.37), together +0.67 (0.96, z 0.7; mark z 2.5): MISSES. Ten players, the other six goals +0.83 (1.17). It stays with Science and free seats at the league's table of ten. Production t100 +23 of 375 (z 4.6) and +5 of 205.
HUB (Traders to one city) at 8 players league, Science and free -2.08 (2.19, z -1.0), Science t80 +9.4 of 96 (z 4.5): MISSES, stays at ten.
At those tables the World Congress decides 203 of 400 and 188 of 400 games (t122 or t142; t162 standard): an economy a tenth larger does not move it.

## A CAMPUS COUNTED HIGHER THAN IT PAYS (written 14:07 12-31, before play; 500 league maps 1033000000-, count/one.jsonl)
Why: two free points a Campus won +9.9 of 100, and the seats answered with 1.2 more Campuses and 1.1 more Libraries at t80. Part of the gain may be that answer. This gives nothing: the seat counts the points on its planning copy and the game pays none.
Coins, each Science or free seat by its own: exp_count_campus (2 points counted), exp_count_campus_more (2 more, only with the first), exp_count_gold (2 points counted for a Commercial Hub and a Harbor).
Arms for the Campus: none / two / four. Marks: work: Campuses t80 up by 0.6 or more in an arm. Wins >= +3 of 100 at z >= 1.5 in an arm -> 500 new maps with the better arm, ships at z >= 2.5 over both with each above 0. exp_count_gold: the same with Hubs t80 up 0.3. Else CLOSED: then the free points win by what they pay.
Read once when all 500 are in.

SITES, no repair, CLOSED (14:11 12-31): the best Campus plot in a city is worth 2.43 points without the rule and 2.50 with it, and the seat gets 2.33 and 2.38 of it; zones, Hubs and Harbors do not move. Among ten the land fills up, so a stronger wish finds no better ground.
CITY-STATES checked 14:11: the league's versions (Geneva, Kumasi, Mexico City, Nan Madol, Jerusalem, Hattusa, Cardiff and others) are in the engine with tests (city_state_unique_tests/league.rs). No gap.
WHAT GOES WITH WINNING (winners/what_wins.py, 5,997 Science and free seats, same table, same economy at t60; a pattern, not a test): at t80 a Factory +5.7 of 100 per sd, cities at +5 Amenities +5.1, Campus points in all +4.7, Universities +4.5, luxuries +4.0; Urban Planning still held -2.8.

## SCIENCE COUNTED FOR MORE, SOONER (written 15:12 12-31, before play; two more coins in count/one.jsonl, 500 league maps 1033000000-)
Why: at t60 a Science or free seat has 4.26 Commercial Hubs and 1.02 Campuses (4,005 seats, points and growth), Science t60 39. The payback list (production_first.rs) counts a point of Science or Culture at 0.3 Production until t50, 0.6 until t120 and 1.2 after. Those weights were chosen on Production at standard tables (336 maps, docs/PRODUCTION_FIRST.md: 0.05 Campuses at t50 for 0.38); a league race ends near t148, so the last weight comes about 25 turns before the end. All league seats run this list. Pattern, given the seat at t40: at t60 one Library more +6.1 of 100, one Campus +4.1, one Hub +3.6 (5,997 seats).
Coins, each Science or free seat by its own, independent of the three before: exp_learn_mid (1.2 from t50 and not t120), exp_learn_early (0.6 for 0.3 before t50). A rule as it would ship: nothing is given.
Marks: MID: work: Campuses t80 up 0.5 or more; EARLY: Campuses t60 up 0.3 or more. Wins >= +3 of 100 at z >= 1.5 -> 500 new maps, ships at z >= 2.5 over both batches with each above 0. Else CLOSED. No repair: these are two numbers, not a mechanism.
Expected against: EARLY may cost Settlers (its reason for 0.3) and Production t60, which wins at ten seats; read cities t60 beside it.
The batch bdzl2taxx (commit 2a162aa319) was stopped before any map was played, so all five coins share the same 500 maps. The counted points and MID both add Campuses: read their product too (descriptive).

## LIANG'S SECOND LOOK, read once (15:30 12-31, liang/look2.jsonl, 40 maps, 157 Science and free seats: 75 without, 38 HERSON, 44 FIRST; no win rate read)
Parks t80 3.8 and 3.7 (mark 3: met), t120 5.3 and 5.5 (mark 6: MISSED, both orders). Production t100 -39 of 576 (z -1.5) and -14 (z -0.5). So by the marks: CLOSED, the one repair is used.
Beside the marks: Science t60 -4.3 and -5.4 of 38 (z -2.1, -2.9), not above at t80, t100 or t125; Culture t80 -15 (z -2.7) with FIRST. She stands about 24 turns settling and 20 to 27 on the move of 80: at most one Park every seven turns, against one every five in the free gift (9.6 a seat), and three titles are missing from Pingala, Moksha and Magnus.

## THE MEDINA QUARTER CARD MOVES (written 15:31 12-31, before play)
Liang is closed, so exp_medina does not wait for her maps: it is the sixth coin of count/one.jsonl (500 league maps 1033000000-). Its rule and marks stay as written at 13:52: held by 60% or more at t100 with the coin; wins >= +3 of 100 at z >= 1.5 -> 500 new maps, ships at z >= 2.5 over both with each above 0; else CLOSED BY SIZE. The maps 1029001000- are not played. The batch bggmu41pg was stopped while it waited; no map was played.
Six coins read once together: COINS=exp_count_campus,exp_count_campus_more,exp_count_gold,exp_learn_mid,exp_learn_early,exp_medina. With six looks at wins one passes z 1.5 by luck about 1 time in 3, which is why each needs its 500 new maps.

## THE PLAN TURNS TO SCIENCE BEFORE TURN 100 (written 16:11 12-31, before play; two more coins in count/one.jsonl, 500 league maps 1033000000-)
Why: a Science seat's plan reads Expansion while it holds fewer cities than it wants, until 40% of a 250-turn clock = t100 (science_specializes_earlier.rs; a third, t84, on small maps). The league race ends near t148. Of 4,005 Science and free seats (points, growth) the phase turns at t100 in 3,579; the plan first reads Science at median t92, and at t100 or later in 1,388. Expansion counts a beaker at 1.2 and not 4.2, names the Commercial Hub its district and the Merchant its Great Person, keeps two soldiers a city. That fits 4.3 Hubs and 1.0 Campus at t60. Pattern, not proof (stronger seats reach their city target sooner): seats whose plan reads Science by t70 have 297 Science at t100, those after t100 223.
Coins, nested: exp_commit: the phase opens at t75 (half of the real race); exp_commit_sooner beside it: t50 (a third). Settlers follow plan.desired_cities, which does not change. A rule as it would ship, nothing given.
Arms: none / 75 / 50. Marks: work: the plan first reads Science at a median 10 turns sooner or more, and Science t80 or t100 above by z >= 2. Guard: cities t100 not below by more than 0.5. Wins >= +3 of 100 at z >= 1.5 in an arm -> 500 new maps with the better arm, ships at z >= 2.5 over both with each above 0. Else CLOSED, no repair.
Eight coins now share the maps, all balanced and independent but for the two nested pairs; the batch bumuzm6q3 was stopped while it waited, no map was played. NO MORE COINS are added to this batch.
COINS=exp_count_campus,exp_count_campus_more,exp_count_gold,exp_learn_mid,exp_learn_early,exp_medina,exp_commit,exp_commit_sooner. With eight coins at z 1.5 the chance that at least one passes by luck alone is about 4 in 10: each passer needs its 500 new maps.

NEXT CANDIDATE, not written yet (16:12 12-31): builds are valued to turn 250 (remaining_turns in advanced.rs:21771, production_compounding.rs:172), about 100 turns past a league race's end. Most uses are caps (done before the end), so first measure what a Science seat begins from t110 on that cannot pay back by t148; only then a rule.

## WHAT LATE PRODUCTION AND GOLD GO INTO, AND WHO GETS THE SPACE PEOPLE (written 17:14 12-31, before play; a look, 40 league maps 1034000000-, ledger/look.jsonl, no coin dealt, no win rate read)
Why: of 500 league tables half end by t145. After t100 a Science or free seat (2,000 seats, growth/one.jsonl) still adds 6.5 Sewers, 5.9 Zoos, 3.7 Stock Exchanges, 3.5 Banks, 1.2 Stadiums; Production is 595 a turn at t100 and 877 at t125, Gold 652 a turn at t125. Only the launch city's Production moves a ship, so the rest wins only as Science or as a Great Person.
Players (transcripts 30, 54, 72, 226): cities with nothing left to build run district projects; at Online 44% of the Production comes back as Great Person points beside 15% as Science; "the most overlooked option". Von Braun and Kwolek double every space project, Korolev gives 750 and Sagan 1,500 Production at Online, Goddard 20%.
Our rule space_people_call_the_projects is on, but only from Rocketry (median ~t113) and only for a person on offer. World era at league tables: Industrial t103, Modern t123, Atomic t143.
Questions: (a) share of the Production made after t100 and t120 by kind, and how much of it goes into what cannot return by t145 (Sewer, Zoo, Stadium, Bank, Stock Exchange, walls, soldiers, museums); (b) how much goes into district projects now; (c) which of the five space people are ever on offer before t145, from which turn, at what price, and who takes them; (d) what Gold buys after t100.
A rule is worth writing only if: a space person is on offer by t130 in at least half of the tables and our racers take under half of them, and the waste after t100 is at least the price of what they lack (points missing / 0.44). Else projects are priced as Science only: 15% of the waste, and if that is under 3% of the Science made after t100, CLOSED without a test.

## THE EIGHT COINS, read once (17:30 12-31, count/one.jsonl, 500 league maps 1033000000-, 2,044 Science and free seats; count/arms.py for the nested arms)
Wins per 100 (mean 16.7), error about 2.0 to 2.6: CAMPUS counted +2 -0.9, +4 -1.8; GOLD -0.2; LEARN MID +2.1 (z 1.0); LEARN EARLY -2.8 (z -1.3); MEDINA -2.5 (z -1.2); PLAN at t75 -2.4, at t50 -1.5. NONE reaches +3 at z 1.5: ALL EIGHT CLOSED, no repair, as written before play.
Work: Campus arms: Campuses t80 +1.3 and +2.0 of 4.5 (mark met), Science t80 +10, t100 +19 and +16, nothing left at t125; Production t100 -28 and -55 of 527. GOLD: Hubs t80 +0.47 (met). MID: Campuses t80 +1.47 (met), Science t100 +29 of 257 (z 6.4), technologies t125 +1.7, Nanotechnology 1.9 turns sooner (z -4.1), but 1.1 Industrial Zones fewer at t80, Production t125 -52 of 790, last ship only 0.6 turns sooner. EARLY: Campuses t60 +0.93 (met), cities -0.20, Science t80 -6 and t125 -23: early Campuses cost more Science than they bring. MEDINA: held by 29% at t100 with the coin, 24% without (mark 60%: MISSED). PLAN: median first turn 97 -> 77 -> 52 (met), Science t80/t100 z 1.3 at most (MISSED), Production t100 -16 and -26.
What it says: moving Production between Campus, Hub and Zone by one to two districts a seat moves wins by less than about 4 either way. The free Campus points (+9.9) won by what they pay, not by the extra Campuses they called for. The payback list's balance is not where the gap to the players lies; "Science is weighed too low" and "the plan stays on Expansion" described the seats correctly and did not explain their losses. Do not test district weights at the league again.

## LEAGUE TABLES ARE TOO PEACEFUL: ONE FRIEND A PLAYER (written 18:12 12-31, before play; a look, 40 league maps 1035000000-, onefriend/look.jsonl; no win rate read)
Found in rows already played (count/, points/: 1,000 tables): the seat's first war falls at median t131-133 for every goal; Domination seats (956) took 0.09 cities each and won 1.8 and 3.0 of 100; seats with three or more captures are 119 of 10,000. Friends a seat: 3.1 at t60, 5.2 at t80, 7.0 of 9 at t100, allies 2.9. Domination seats plan a conquest at t60 in 30%, at t80 in 6%, then Science.
Players: "limited to one friendship per player" (transcripts 198 and 690, both league games), one alliance in another league (488); "in a normal FFA I would just stick to one friend" (690). The guides call the tank and artillery push after Combustion (about t75 to t90) the strongest move of the game (226, 439). The Multiplayer Helper mod can only switch friendships off, so the limit is a house rule.
Change: engine only (exp_one_friend): a friendship or alliance needs both sides free of another. Every major of the table has it; the AI is unchanged.
Read, against ledger/look.jsonl (same commit but for this, other maps): (1) friends a seat at t80 <= 1; (2) share of Domination seats whose plan reads conquest at t80 (6% now); (3) share of seats with a war before t100, median first war; (4) cities taken a seat by t100 and by the end, for Domination and for all; (5) what ends the games and when.
What follows: cities fall by t100 (Domination >= 1.0 a seat) -> league batches move to this table and conquest is priced there. Wars but under 0.3 cities -> our siege at the league is the hole: study it on lab boards. No wars before t100 in more than three quarters of the Domination seats -> the planner is the hole. In every case the two shipped rules (Traders, zones) must be checked again on this table before more is built on peaceful ones.

## THE LEDGER LOOK, read once (18:18 12-31, ledger/look.jsonl, 40 maps, 157 Science and free seats; no win rate read)
(a) and (b): a seat makes about 40,000 Production after t100. District projects already take the largest part (Campus Research Grants 22% of t101-t120 and 28% after, the three main ones about 35%), buildings that cannot pay back 12 to 18%, space projects and pads 10 to 18%. (c) The space people ARE on offer in time and are taken in nearly every table: Goddard 39 of 40, Korolev 38, Kwolek 38, Sagan 37, von Braun 23, median t105 to t133; Science and free seats (4 of 10 seats) take 68% of them, Korolev 92%. The mark asked for under half: NOT MET, no rule. My premise was wrong: our seats do run projects and do get these people. Great Scientist points pile up unspent (1,635 held at t125, next price about 4,100).
(d) Gold after t120, 13,300 a seat: upgrades 24%, Builders 20%, Stock Exchanges and Banks 10%.
Projects as Science only: see the size below; a rule that gave +11% Science at t100 (LEARN MID) won +2.1 (z 1.0), so a few percent after t100 cannot be seen in wins: CLOSED BY SIZE.
What it does say: after t100 Production is in surplus outside the launch city. 15% back as Science is the best use the seats know. An army is the use they never try: this joins the one-friend look.

## THE ONE-FRIEND LOOK, read once (18:49 12-31, onefriend/look.jsonl, 40 maps against ledger/look.jsonl; no win rate read)
(1) friends a seat at t80 0.9, never above 1 (5.3 before): the rule works. (2) Domination seats planning conquest at t80 18% (3% in the other look, 6% in the large batches). (3) A war before t100: all seats 7% (1%), Domination 24% (3%); first war median t126 (t134). (4) Cities taken by t100: 0.00 a seat for every goal; by the end 0.20 (0.12), Score seats 1.54 (0.52), Domination 0.09. (5) Median end t147 in both; science 30, culture 9, religion 1 (35, 2, 3).
By the marks: more than three quarters of the Domination seats (76%) fight nobody before t100 -> THE PLANNER IS THE HOLE, not the friendships. The friend limit alone moves the first war by eight turns.

## WHAT A WON WAR IS WORTH (written 18:50 12-31, before play; 500 league maps 1036000000-, one friend a player, conquest/one.jsonl)
Why: our planner never fights early (one-friend look). Before building one, price its best case. After t100 Production is in surplus outside the launch city (ledger look), and three more cities would be a third more empire.
Gift (engine, exp_take_cities): the three cities nearest to the seat's capital, of the nearest rival that is no Science or free seat and has six or more, never a capital, by the game's own capture (citizens lost, loyalty pressure, grievances, Emergencies). No army is paid for and no siege damage is done, so this is an upper bound.
One Science or free seat a table takes them on t80 (exp_conquest_soon), another on t105 (exp_conquest_late), by lot; the others compare.
Did its work: three taken in >= 80% of the dealt, and cities at t100 (SOON) and t125 (LATE) up by 2.0 or more; else loyalty gives them back and the price is of that.
Marks: wins >= +10 of 100 at z >= 3 in an arm -> an early conquest is worth a planner; next the army's price, paid in Production, in the same form. An arm under +10 -> that war is CLOSED for Science and free seats, since an army of twelve (about 2,400 Production at t80) must still come off it.
Reader: COINS=exp_conquest_soon,exp_conquest_late PYTHONPATH=. python3 five/read_five.py conquest/one.jsonl

## CAN OUR SEATS USE AN ARMY AT ALL (written 19:11 12-31, before play; a look, 40 league maps 1037000000-, one friend a player, army/look.jsonl; no win rate read)
Read in old rows first: of 33 Domination seats in the one-friend look 13 leave conquest on turn 75 exactly. That is the rule hopeless_large_table_conquest_leaves_early / idle_conquest_leaves_early, measured right (11 of 441 against 50 of 477 wins at Immortal) for seats with nothing under way. So the exit is not the fault; having no army by then is. Players attack at t75-t90. Science and free seats have 1.7 walled cities at t80 and 8.4 fighters, so targets are soft.
Plunder, worked out from the league's tables (20 a Science layer, 40 and 35 Gold, half at Online, +50% with Raid): at t85 a six-city rival holds about 1,900 Science (11 turns of our own) and 2,400 Gold (all we spend to t100). Players pillage before they capture (397, 405). Our Domination seats: 2.9 pillages a game in the one-friend look (I had first written "near 0"; corrected 19:13, before play).
Gift (19:20: spread over its cities, the rest by t74, as only six found room at the capital in the test): each Domination seat gets 5 Cuirassiers and 4 Bombards on t66 and 42 Gold a turn to t110 (their upkeep). Nothing in the AI changes.
Read for Domination seats against onefriend/look.jsonl: army given (9 of 9 in >= 90%); conquest plan at t80; a war before t100; cities taken by t100 and at the end; pillages; soldiers left at t100.
Marks: taken by t100 >= 2.0 a seat -> our siege play works and only the army and its time are missing: price the army in Production next. 0.5 to 2.0 -> both. Under 0.5 -> our planner cannot use an army: that is the hole, and it is worked on at lab boards before any league test of conquest.
Also read, all seats: turn of Ballistics, Steel, Combustion (new readings), to know how long neighbours stay without Steel.

## THE LAST TWO BATCHES, CHANGED BEFORE PLAY (19:43 12-31; the operator asked this work to end)
No game of conquest/ or army/ had been played: both waited in the shared queue. They now go as one batch (last/runs.txt, commit a8498031ee, which differs from 2fdbc841fc only in the given army and nine technology readings). The price of a won war is played on 300 maps in place of 500 (1036000000-1036000299): the error of an arm is then about 2.8 of 100, enough for the mark of +10 at z 3. Marks are unchanged. Nothing is tested after these two, whatever they say.

## READERS FIXED BEFORE THE LAST ROWS WERE READ (20:13 12-31)
A review found that last/read_won_war.py and army/read_army.py told the dealt seats by whether the counter's key is on the row, and every row holds every counter, zeros too (readings.rs write_onto). Both now ask for the value: dealt = counter > 0, delivery = exp_conquest_taken >= 3 (not cities_taken, which counts wars too), army = exp_army_given >= 9. Tried on old rows with zeros written everywhere and a known deal: 40 and 39 dealt by hand, 40 and 39 read. Marks unchanged: wins +10 of 100 at z 3; three given in 80% of the dealt and cities +2.0 (t100 for SOON, t125 for LATE); army 9 of 9 in 90%, then 2.0 and 0.5 cities by t100. The batch is the same one, run 53084252564.

## WHAT A WON WAR IS WORTH, read once (21:03 12-31, conquest/one.jsonl, 300 league maps 1036000000-, one friend a player; 298 tables with a Science or free seat, 1,185 such seats; run 53084252564, clean build a8498031ee): BOTH ARMS MISS, CLOSED
Delivery: all three cities given in 298 of 298 (t80) and 286 of 286 (t105), but the seat has only +1.29 cities at t100 (SOON) and +1.67 at t125 (LATE): the mark of +2.0 is MISSED. Loyalty takes them back (+1.33 and +1.07 revolts a seat), not war.
Wins, inside each table: SOON +2.2 of 100 (error 3.4, z +0.7), LATE +0.8 (error 3.3, z +0.2), mark +10 at z 3: MISSED. 95% ranges -4.5 to +8.9 and -5.7 to +7.4: a gain of 10 is outside both, one of 5 is not ruled out. The error came out at 3.4 and not the 2.8 I had put down before play. Raw wins (23.2 and 20.3 against 16.5) must not be compared: tables with one or two such seats have no undealt seat, and a seat wins more where fewer race.
Work: Production at t125 +84 and +96 of 859, Science at t125 +36 (z 2.3) and +18 (z 1.1) of 563, citizens +12 and +17.
Reading: three neighbouring cities for nothing, without an army's price, do not win enough. By the mark an early conquest is closed for Science and free seats. Not tried: plunder before the capture, a governor or garrison that holds their loyalty, more than three cities, and people as rivals.

## CAN OUR SEATS USE AN ARMY AT ALL, read once (21:03 12-31, army/look.jsonl, 40 league maps 1037000000-, 52 Domination seats against 33 in onefriend/look.jsonl; no win rate read): BETWEEN THE MARKS, at the low end
Delivery: nine soldiers in 52 of 52. Cities taken by t100 0.54 a seat (error 0.12; 0.00 without the army): 35 seats took none, 9 one, 5 two, 3 three. Marks: 2.0 = only the army is missing, under 0.5 = the planner cannot use one. 0.54 is in the band that says both, and cannot be told from 0.5.
Conquest plan 88% at t74, 48% at t76, 38% at t80 (55, 12, 18 without). War before t100 in 48% (24%). Pillages 12.7 a seat (2.9). Cities taken by the end 0.85 (0.09).
Our seats' technologies, all 400 seats, median turn: Metal Casting 98, Ballistics 119, Steel 128, Combustion 132 (86% ever have it). The guides' tank and artillery push is at t75 to t90.

## WHERE THIS WORK STOPS (the operator asked it to end)
Shipped: see the closing comment of pull request 13169. Nothing from the last two batches ships. Still open: the Trader hub (#13422) and the zone layout (#13425) were measured at tables without the one-friend limit and have not been repeated with it; no result here was played against people.
