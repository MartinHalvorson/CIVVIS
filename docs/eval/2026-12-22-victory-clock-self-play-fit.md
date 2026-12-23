# Victory clocks fitted to how self-play games ended

_2026-12-22 · `328f79e065`_

## What was asked

The operator asked for the turns-from-victory estimates to be made as accurate
as they can be: use past games to map a seat's state to the turn it really
wins on, and count the rate of acceleration too, since a seat that is scaling
its science quickly gets through the tree sooner than today's yield says.

The estimates are the per-seat, per-road clocks in the standings' Closest
victory column (`victory_eta`, from `AdvancedAi::victory_clocks`). The Victory
Tracker orders its roads by the soonest of them, which makes the soonest clock
on the table the estimate of when, and by which road, the game ends.

Three questions:

1. How far are the published clocks from how the engine's own games end?
2. Does a clock fitted to recorded games do better on games it has not seen?
3. What is a seat's own acceleration worth to its clock?

## How it was measured

**Games.** `clock_export` (new, developer tools) plays whole games and, every
five turns, writes for every seat the numbers its clocks are built from (the
*readings*), the clocks the forecaster gives, and, every turn, 22 yields and
counts. Each game's line ends with who won, how, and on which turn. A seed
plays the same game on the same engine, so the commands below are the data
when run where these games were played: main at `c3d6b9faec`, with this
change's exporter.

- `site`: the table a first visit to civvis.ai opens on. Six majors, Small
  world, Continents, Online speed, Prince, every victory on, the seats dealt by
  `strategies::table`. 1,800 games, seeds 20261222100000 to 20261222101799.
  They ended by Religion 874 times, Science 331, Culture 310 and Diplomacy 285.
  This is the only field the shipped clocks are fitted on.
- Fields that were scored and never fitted on: `screen`, the gene screen's
  board with every seat a random draw of genes (600 games); and the site's
  table in other shapes: four seats (100), eight seats (60), Standard speed
  (60), Pangaea (100), Islands (100), Diplomatic victory off (100), Diplomatic
  and Religious victory off (100), Deity (100).

**Clocks compared.** *Before* is the forecaster with the economy still growing
(`YieldGrowth::EXPECTED`), which is what `victory_clocks` published until this
change and was itself fitted to 151 host games on 2026-12-06. *After* is the
fitted clock. Both are read off the same boards by the same build.

**The fit.** A road's clock depends on where the seat stands on it, so each
road is split into regimes, each with its own readings and its own model:
Science before the last launch and in flight, Culture, Religion with a faith
and with one still to found, Diplomacy with points and without. A model is a
censored accelerated-failure-time regression,
`log(turns left + 3) = f(readings) + noise`, with `f` a straight line plus up
to eight tanh units. A seat that went on to win by the road is an observed
time. Every other seat only says the road would have taken longer than the
game still ran, and counts for a small weight, chosen road by road on a fifth
of the training games set aside for it. A network's start is random and some
starts never leave the straight line, so each is fitted from four and the
likeliest kept.

The readings count every living rival, met or not, as the World Rankings do.
They include the forecaster's own clock at three growth rates (flat, the 1.5
power of the turn, the 2.5 power) and the seat's acceleration over its whole
game, which needs no history: `science × turn / science of what is known − 1`
is the power of the turn its science has risen by.

**Held out.** Three games in ten, chosen by a hash of the seed, were never
fitted on: 537 of the 1,800. Every number below is from those games, with the
models fitted on the other 1,263. The shipped table is the same fit made on
all 1,800.

**Measures**, each in turns of the game:

- *The winner's own clock*: on every sampled turn, the eventual winner's clock
  on the road it won by, against the turns it really took.
- *The soonest clock on the table*: on every sampled turn, the soonest clock
  any seat holds on any road, against the turns the game really had left. Its
  median error says whether the table runs early or late, and it is *right*
  when it names the seat and the road that won.
- *Everybody else's clock*: how often a clock of a seat that did not win by
  that road had already run out when the game really ended.

Intervals are 95%, from drawing the held-out games again with replacement,
whole games at a time.

**The same number in both places.** The engine takes the readings with one
piece of code (`learned_clock.rs`) for the export and for the published clock.
`fit.py` writes the model as a Rust table and as `clock_model.json`, and the
engine's tests hold the table to the record and re-read recorded rows to nine
places. Replaying six games with the fitted build, its published clocks were
within 0.005 of a turn of the fit's own arithmetic on all 4,869 rows (the
export rounds to 0.01), and after the readings were reorganised to be taken
once a seat, all 4,663 reading rows of six more replayed games were identical
to the first export.

```
cargo build --release --features developer-tools --bin clock_export
clock_export --field site --games 1800 --jobs 4 --start-seed 20261222100000 > site.jsonl
clock_export --field screen --games 600 --jobs 4 --start-seed 20261222200000 > screen.jsonl
clock_export --field site --games 60 --speed standard --start-seed 20261222300000 > standard.jsonl
clock_export --field site --games 100 --players 4 --start-seed 20261222400000 > four.jsonl
clock_export --field site --games 60 --players 8 --start-seed 20261222500000 > eight.jsonl
clock_export --field site --games 100 --map pangaea --start-seed 20261222600000 > pangaea.jsonl
clock_export --field site --games 100 --map islands --start-seed 20261222650000 > islands.jsonl
clock_export --field site --games 100 --victories science,culture,religious,domination,score \
    --start-seed 20261222700000 > no-diplomatic.jsonl
clock_export --field site --games 100 --victories science,culture,domination,score \
    --start-seed 20261222800000 > no-religious-diplomatic.jsonl
clock_export --field site --games 100 --difficulty deity --start-seed 20261222950000 > deity.jsonl
python3 tools/victory_clock_fit/fit.py site.jsonl screen.jsonl standard.jsonl four.jsonl eight.jsonl \
    pangaea.jsonl islands.jsonl no-diplomatic.jsonl no-religious-diplomatic.jsonl deity.jsonl \
    --check screen site-standard site-4p site-8p site-pangaea site-islands site-no-diplomatic \
    site-no-religious-diplomatic site-deity --write
python3 tools/victory_clock_fit/acceleration.py site.jsonl --write
python3 tools/victory_clock_fit/report.py        # the tables below, from the record
python3 tools/victory_clock_fit/score.py fresh.jsonl --write   # fresh games against the table
clock_export --field site --games 6 --time-clocks yes > /dev/null   # what publishing costs
```

## What it measured

### On games the fit never saw

537 held-out `site` games, the clocks fitted on the other 1,263.

| Winner's own clock | Rows | No clock, before | after | Mean miss, before | after | Median miss, before | after |
|---|---|---|---|---|---|---|---|
| Science | 3316 | 1% | 1% | 11.5 | 5.7 | 10.5 | 4.5 |
| Culture | 3224 | 88% | 0% | 48.1 | 12.5 | 21.9 | 9.5 |
| Religious | 8643 | 72% | 0% | 50.6 | 12.5 | 50.5 | 9.4 |
| Diplomatic | 2804 | 34% | 0% | 33.7 | 7.9 | 24.6 | 5.4 |
| Every road | | 56% | 0% | 30.5 | 10.5 | 20.9 | 7.3 |

| Soonest clock on the table | Readings | Mean miss, before | after | Median clock minus real, before | after | Winner and road named, before | after |
|---|---|---|---|---|---|---|---|
| Turns 0-50 | 4833 | 14.3 | 13.7 | +2.3 | +0.1 | 4% | 31% |
| Turns 50-100 | 5370 | 21.5 | 12.5 | +18.4 | -2.7 | 8% | 50% |
| Turns 100-150 | 5294 | 25.1 | 10.1 | +22.6 | -3.0 | 22% | 56% |
| Turns 150-200 | 2486 | 11.1 | 5.3 | +7.7 | -1.5 | 42% | 59% |
| Whole game | 17987 | 19.2 | 11.1 | +13.5 | -1.9 | 16% | 48% |

| Everybody else's clock | Clocks, before | after | Already run out at the real end, before | after | By (turns), before | after |
|---|---|---|---|---|---|---|
| Science | 103584 | 103584 | 7.1% | 5.0% | 8.9 | 5.2 |
| Culture | 478 | 104679 | 1.3% | 5.1% | 5.9 | 7.9 |
| Religious | 11642 | 88185 | 0.2% | 6.2% | 6.0 | 12.4 |
| Diplomatic | 33459 | 105099 | 1.8% | 10.1% | 8.6 | 7.2 |

Mean miss of the winner's own clock, 95% over games: 28.5 to 32.6 turns
before, 9.9 to 11.0 after, 18.2 to 21.9 taken off. Of the soonest clock: 18.3
to 20.1 before, 10.6 to 11.6 after, 7.2 to 9.0 taken off.

What the old clocks got wrong, in the order it cost:

- **Most winners had no clock.** On 56% of the turns sampled the seat that
  went on to win had no clock on the road it won by: Culture 88%, Religion
  72%, Diplomacy 34%. The forecaster blanks Culture and Religion while any
  rival is unmet, has no Religious clock for a faith not yet founded and no
  Diplomatic clock before the first point. A missing clock is counted here as
  missing, and as the distance to the game's turn limit in the mean.
- **Where there was a clock it ran late.** The table's soonest clock sat a
  median 13.5 turns after the real ending, and 18 to 23 turns after it through
  the middle of the game, because the road the game would really end by was
  usually the one without a clock.
- **Science, the one road always priced, was 11.5 turns out** and is 5.7 now.
  Science in these games rises as about the 2.1 to 2.4 power of the turn, not
  the 1.5 the forecaster expects.

The fitted clocks give the winner a clock on every road, name the winner and
its road on 48% of the turns sampled against 16%, and are level: the soonest
clock is a median 1.9 turns early over the whole game. They are closer at
every stage of the game, by least in the first fifty turns (13.7 against
14.3), when the boards are still alike.

The price is in the third table. A seat that did not win now has a clock on
every road too, and 5 to 10% of those had already run out when the game
ended, by 5 to 12 turns: they say the seat would have won by then had nobody
else won first, which the game never tests.

### A seat's own acceleration

Growth over the last 20 turns against growth over the next 30, each as the
power of the turn the yield rose by, for every seat on every tenth turn of
the 1,800 `site` games:

| Yield | Seat-turns | Median power, last 20 turns | next 30 | Correlation of the two | Correlation with growth over the whole game |
|---|---|---|---|---|---|
| Science | 114243 | 2.09 | 2.39 | -0.03 | -0.09 |
| Production | 114241 | 1.80 | 1.95 | -0.12 | -0.11 |
| Culture | 114246 | 1.99 | 2.05 | -0.12 | -0.13 |
| Tourism | 42344 | 2.53 | 3.22 | +0.35 | +0.44 |

Economies do accelerate, and faster than the old clocks assumed. That is in
the fitted clocks, which learn the usual curve from when games ended. But a
seat growing faster than the table does not keep growing faster: for science,
production and culture the next thirty turns are unrelated to the last twenty
(slightly the other way, as a burst is followed by a pause). Only tourism
carries over.

The clocks fitted three ways on the same 1,263 games and scored on the same
537:

| Readings | Winner's clock | Science | Culture | Religious | Diplomatic | Soonest clock |
|---|---|---|---|---|---|---|
| The board's, as shipped | 10.51 | 5.65 | 12.52 | 12.46 | 7.87 | 11.11 |
| Without the whole-game growth readings | 10.48 | 5.63 | 12.42 | 12.46 | 7.87 | 11.12 |
| With the rates of the last 10, 20 and 30 turns added | 10.49 | 5.67 | 12.70 | 12.40 | 7.69 | 11.13 |

Nothing moves by more than 0.2 of a turn on any road, in either direction.
Once the clock knows the board and the turn, how fast the seat got there adds
nothing measurable in these games.

### Other tables and another pool

The same clocks, fitted on `site` games alone, on games of other fields:

| Field | Games | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after |
|---|---|---|---|---|---|---|---|---|---|
| `site-pangaea` | 100 | 30.4 | 10.9 | 20.3 | 11.1 | +14.8 | -0.1 | 18% | 52% |
| `site-islands` | 100 | 32.0 | 11.8 | 19.7 | 13.0 | +11.6 | -3.4 | 16% | 54% |
| `site-no-diplomatic` | 100 | 21.1 | 9.2 | 18.2 | 11.2 | +12.1 | -3.7 | 30% | 42% |
| `site-no-religious-diplomatic` | 100 | 13.3 | 7.4 | 13.3 | 8.0 | +5.9 | -2.8 | 41% | 53% |
| `site-4p` | 100 | 32.4 | 85.4 | 33.2 | 21.9 | +31.7 | +18.2 | 17% | 27% |
| `site-8p` | 60 | 17.8 | 9.5 | 12.5 | 16.2 | +3.0 | -12.3 | 28% | 27% |
| `site-standard` | 60 | 42.1 | 56.0 | 53.4 | 45.8 | +44.8 | +36.0 | 23% | 42% |
| `site-deity` | 100 | 21.5 | 23.1 | 17.1 | 16.9 | +14.1 | +11.6 | 36% | 40% |
| `screen` | 600 | 16.9 | 13.8 | 17.5 | 21.5 | -2.8 | -18.5 | 39% | 33% |

- **Another map, or victories switched off: the fit holds.** On Pangaea, on
  Islands and with Diplomatic or Diplomatic and Religious victory off, the
  fitted clocks are as far ahead of the forecaster as at the fitted table.
- **Another size, speed or difficulty: it does not.** With four seats the
  Religious clock is lost: its winner's clock is 112 turns out against the
  forecaster's 32, because readings such as the rivals still to convert and
  the religions still to found sit in combinations six-seat games never show.
  At Standard speed the Religious winner's clock is 67 turns out against 38,
  and at Deity the Science one 22 against 16. With eight seats the winner's
  clock is closer and the table's soonest clock is not. Even there the Culture
  and Diplomatic clocks alone were closer than the forecaster's, on few games.
- **Another pool of agents is read by the roster's habits.** The screen's
  seats are random draws of genes. Their winner's clock is still closer than
  the forecaster's, but the table's soonest clock runs 18.5 turns early: the
  fit expects a seat to finish the road the way a roster agent would.

### Checked again on a later engine

While this was being measured main moved 53 commits, 20 of the engine's files
among them, and the seeds above no longer play the games they played. So
before shipping, 200 `site` games were played on main at `4a4881c790` with
this change merged (seeds 20261222120000 to 20261222120199, none of them
fitted on) and scored with `score.py --write`, which keeps the scores in
`tools/victory_clock_fit/fresh.json`:

| 200 games on the later engine | Before | After |
|---|---|---|
| Winner's own clock, mean miss | 32.1 | 10.5 |
| 95% over games | 28.6 to 35.8 | 9.6 to 11.4 |
| Winner has no clock on its road | 57% | 0% |
| Science | 10.8 | 4.8 |
| Culture | 38.7 | 12.4 |
| Religious | 51.9 | 12.3 |
| Diplomatic | 38.3 | 9.2 |
| Soonest clock on the table, mean miss | 18.2 | 10.9 |
| 95% over games | 16.9 to 19.6 | 10.1 to 11.8 |
| Median clock minus real | +12.8 | -2.7 |
| Winner and road named | 16% | 48% |

The table held. An afternoon of changes to the engine moved every game, and
both headline means, before and after, sit inside the intervals the held-out
games gave them; each road's winner's clock is within a turn and a half of its
held-out figure. The engine's published clocks were also compared once more with the fit's own arithmetic on
the readings it exported: 4,956 clocks of six of these games, and 956 of two
four-seat games where the clock is not published, all within 0.005 of a turn.

### What publishing costs

Timed on six replayed `site` games, every fifth turn, all six seats under one
query memo as the server's state document prices them: 0.52 ms a frame with
the fitted clocks against 0.34 ms for the forecaster alone (game by game, 0.46
to 0.59 against 0.30 to 0.39, on a host busy with other work). The readings
of the Science and Culture roads are nearly all of the difference; the models
themselves are a few hundred multiplications. The shared readings were first
taken once for each road and each rival's score added up twice; they are
taken once a seat now. The table is 1,108 numbers, under 9 KB.

## What was decided

**Shipped.** `AdvancedAi::victory_clocks` publishes the fitted clock for the
Science, Culture, Religious and Diplomatic roads in a game at the fitted
table: the engine's own game, six majors, Online speed, Prince, on any map and
with any victories on. The planner is untouched: it keeps
`victory_forecasts`, today's pace held, and its anchored behaviour test still
passes.

**Kept on the forecaster, because the fit was measured there and was no
better:** games with another number of majors, at another speed or at another
difficulty. **Kept without a measurement:** games mirrored from Civilization
VI, whose forecaster clocks were fitted to host games on 2026-12-06 and whose
rivals no self-play game has in it; and the Domination and Score roads, which
no recorded game was won by (Score five times, on the screen).

**Not built: a history of each seat's recent growth.** It was the operator's
suggestion and it was measured: it is worth nothing to the clocks in these
games. The readings that hold a seat's acceleration over its whole game stay
in, since they need no history and cost nothing, and a refit on a pool whose
acceleration does carry over will use them.

**A fit is of the agents it watched.** When the roster the site seats has
moved, the clocks will drift toward the screen's line in the table above:
winner's clock still close, table running early or late. Replaying a hundred
fresh games and running `tools/victory_clock_fit/score.py` on them prints the
forecaster and the shipped clocks side by side, and the commands above refit
them in about an hour of four cores.

**Open.** The other sizes and speeds the setup form offers would each need
their own recorded games, a few hundred a shape, and either their own tables
or readings that mean the same thing at every table (a share of rivals
converted, not a count). That was not done here.
