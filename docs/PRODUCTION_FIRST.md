# HammerTime: production first, a victory late

Operator, 2026-12-22: *"add and develop a new civvis ai strategy to our mix for
maximizing early and middle game production. we should try to grow production
over the medium to long term as high as possible and really try to produce
everything fairly efficiently. towards the end of the game we will want to
focus on specific victory conditions certainly, but prod maxxing earlier on."*

`HammerTime` (`foundry` in `strategies::ROSTER`) is that agent: the deployment
genome with the gene `production-first`
(`src/ai/advanced/production_first.rs`). Until turn 120 of an Online game it
treats every build as an investment. Then it turns to Science, and invests in
that.

**The deployment genome plays the gene too, since 2026-12-23.** The 10,000-game
batch `20261223T141447Z-4213` priced the first version at +3.4 points of win
rate over 14,934 seats (z 9.4) and switched it on. That made `jack` and `foundry`
one player with two names, and the plan above was hardly played: a seat with no
assigned lane opens on a race on turn 1 and keeps it (`adaptive-early-victory`),
so its industry only served that race. In 41,718 seats of batch
`20261224T150535Z-b9f9` the plan came up in 2.6%, by chance, where each lane had
about 14%. It won 14.4% of them; seats assigned Science won 14.7% and Domination
10.8%.

**Since 2026-12-24 the plan is HammerTime's own** (`AdvancedAi::play_industry_first`,
`plan: OwnPlan::IndustryFirst` on its roster row): it opens on no race, grows its industry, and
names its victory when the opening closes, Science if the lobby has it, else
Culture, Diplomacy or Score. In a duel, and with three or four civilizations, it may name
one on turn 75 and play for it beside its industry: see "In a duel" and "With three or
four civilizations it plays for Diplomacy or Culture". `jack` is unchanged. Tournament seats are dealt the
plan as often as each lane, one in eight (`production` in `--target-mix`), and
`docs/ELO.md`, "The watched table", says how it gets its seat there. Everywhere below, `jack` is the
deployment genome as it was before, without the gene.

## What it does

| Part | The rule | Setting |
| --- | --- | --- |
| Queues | A safe city with an empty queue builds whatever pays for itself soonest, all yields counted in Production, the whole game | payback within 40 turns |
| Learning | What a point of Science or Culture counts in that sum | 0.3 to turn 50, 0.6 to turn 120, 1.2 after |
| Builders | One is trained, ahead of any Settler, when the bare tiles citizens already work would pay it back | within 20 turns |
| Builders' work | Each does the run of up to three jobs that adds the most a turn, walking included | |
| Research | Once Construction is in: Apprenticeship, Education, Industrialization | |
| Citizens | Each city's governor leans on Production | +0.4 a point |
| Victory | On turn 120 a seat with no assigned lane turns to Science, unless it opened on Religion, Culture or Diplomacy (`docs/VICTORY_GENES.md`, section 12) | 48% of the clock |
| HammerTime's victory with three or four civilizations | Every victory open: Diplomacy, with three up to Emperor and with four at King and Emperor. Culture with four up to Prince. Named on turn 75 beside the industry, which goes on to the end | 30% of the clock |

Builders, research and citizens go back to the shared controller on turn 120.
Queues go back too in a seat assigned a lane other than Science.
On a victory it named on turn 75 HammerTime keeps both its queues and its citizens' lean.

A seat assigned Diplomacy does not play any of this; see "At Deity" below.

Turns are Online's; costs double at Standard and so do the paybacks.

**Payback** is half the building time plus the cost over the gain. A Factory is
credited with each city within six tiles that it would newly supply, because
Factory Production does not stack. A power plant is credited with the
Factories it lights, a district with the first building it opens, a Market or
Lighthouse with its trade route. Amenities are priced by the yields a happier
city frees. Settlers are asked for before any of this, by the claims every
deployment agent has, and a city with nothing inside the limit falls to the
ordinary governor, so soldiers, wonders and projects are chosen as before.

## In a duel (2026-12-25)

HammerTime won 40 of 221 duels at Prince against the other named agents. It turned to
Science on turn 120, when its rival was close to winning: 70 of its 93 losses with
Religion closed were to Culture, at a median of turn 150, and 60 of its 88 losses
with every victory open were to Diplomacy, at turn 182.

It now names the victory that decides a duel on turn 75, the one a stalled conquest
takes there (`AdvancedAi::stalled_duel_lane`): Diplomacy with every victory open, and
Culture with Religion closed. The industry goes on beside it: the opening to turn 120,
the queues and the citizens to the end of the game. Four ways to play were dealt at
random among its seats, 800 duels (Pangaea 44x26, three city-states, random
civilizations):

| Prince | Science at turn 120 | Turn 75, industry stays | Turn 75, industry given back | Turn 50, industry stays |
| --- | ---: | ---: | ---: | ---: |
| Every victory open | 8 of 44 | **35 of 55** | 25 of 45 | 26 of 44 |
| Religion closed | 1 of 43 | **28 of 53** | 33 of 53 | 34 of 60 |
| Both | 9 of 87 | **63 of 108** | 58 of 98 | 60 of 104 |

Only duels against another agent are counted. In the rest HammerTime met itself
playing another of the four ways, so what one won the other lost; there the rule won
48 of 73 and the old play 9 of 67. The three new ways win alike. The rule is the one
that leaves the most of the game to industry.

Production at turn 150, over all the games still going, was 174 under the rule and
163 without it with every victory open, and 169 and 217 with Religion closed.

Above Prince it does this with Religion closed only. There the same four ways won, in
600 duels at King, Emperor, Immortal and Deity against the other agents:

| Above Prince, Religion closed | Science at turn 120 | Turn 75, industry stays | Turn 75, industry given back | Turn 50, industry stays |
| --- | ---: | ---: | ---: | ---: |
| King | 4 of 25 | **6 of 20** | 15 of 18 | 15 of 20 |
| Emperor | 4 of 14 | **8 of 16** | 15 of 24 | 12 of 16 |
| Immortal | 4 of 19 | **8 of 11** | 15 of 25 | 16 of 22 |
| Deity | 5 of 16 | **13 of 21** | 6 of 13 | 13 of 21 |
| All | 17 of 74 | **35 of 68** | 51 of 80 | 56 of 79 |

Turn 50 won more there (z +2.4 against turn 75), which is not enough to choose it by.

**Measured again on 2026-12-26**, on main with the bigger World Leader bid of #10525
(`ac1bc6720`): one HammerTime a duel against the other strategies, the rule and the old
play on the same maps. Duels it won:

| Duels | Number | Science at turn 120 | Turn 75, industry stays | Maps only one way won |
| --- | ---: | ---: | ---: | ---: |
| Prince, every victory open | 150 | 27 | **104** | |
| Prince, Religion closed | 150 | 7 | **73** | |
| Prince, both | 300 | 34 | **177** | 144 to 1 (z +11.9) |
| Emperor, Religion closed | 200 | 38 | **116** | 80 to 2 (z +8.6) |

With every victory open 83 of the 104 were won by Diplomacy; with Religion closed all but
one by Culture.

With only Diplomacy closed, on a live Civilization VI board and in teams it still names
Science on turn 120.

## How it is measured

`production_curve` seats the named agents at one table and plays each map once
for each agent named, the agents moving one chair on each time. Every chair is
therefore played by every agent, and a difference is read between games that
share the map, the civilization and the start. Unpaired, 48 games could not
tell a 5% change from none.

```text
cargo run --release --features developer-tools --bin production_curve -- \
    --agents jack,foundry --games 96 --jobs 2 --start-seed 1 --out rows.jsonl
cargo run --release --features developer-tools --bin production_curve -- --read rows.jsonl --against jack
```

`--until 125` closes each table at turn 125, on the full game's clock, for a
question the opening alone answers. `--victories` limits the ways to win and
`--players 2` plays duels. A row carries what a seat's Production came from
and what it went into, so a change that only moves spending shows as that.

## What it measured

The agent as it stands against `jack`: six players (three seats each), Online
speed, every victory open, 96 maps and 192 games, all drawn after every setting
was fixed.

| Turn | `jack` Production | HammerTime | Difference | Total so far | Science | Cities |
| --- | --- | --- | --- | --- | --- | --- |
| 35 | 21.4 | 21.7 | +1% (z 2.5) | +1% | +1% | 0% |
| 50 | 35.9 | 37.4 | +4% (z 5.5) | +2% | 0% | -3% |
| 65 | 56.5 | 62.4 | +10% (z 10.8) | +4% | +5% | -3% |
| 80 | 85.4 | 98.4 | +15% (z 13.2) | +8% | +7% | -3% |
| 100 | 136.8 | 162.4 | +19% (z 14.0) | +12% | +8% | -3% |
| 120 | 203.3 | 273.2 | +34% (z 22.8) | +19% | +12% | -1% |
| 140 | 283.8 | 364.8 | +29% (z 20.7) | +24% | +27% | -1% |
| 160 | 347.3 | 453.3 | +31% (z 19.2) | +25% | +47% | 0% |

| Games | HammerTime | `jack` | z over maps |
| --- | --- | --- | --- |
| Six players, 96 maps | **136**, all by Science | 56 (39 Diplomatic, 17 Science) | 6.5 |
| Duels, 48 maps | **68** (60 Science, 8 Religious) | 28 (14 Religious, 12 Science, 2 Culture) | 5.8 |

Half of the six-player maps and all the duels were played before the Builders'
list of jobs was kept for a turn at a time. On 96 other maps that made no
difference to Production at any turn to 100 and 1% at 120 (z -1.7).

**It is not the best agent at a mixed table.** Six different agents, one seat
each, 24 maps and 144 games, every victory open: `holy` won 44 by Religion,
`tourist` 43 by Culture, `jack` 16, HammerTime 15, `swing` 13 and `moonshot` 13.
HammerTime made the most Production by far, 461 a turn at turn 160 to 350 for
`jack`, but its Science victory comes about turn 190 and the two leaders finish
about turn 168. On the same maps, turning to another victory at turn 120 won:

| Victory at turn 120 | Wins in 144 |
| --- | --- |
| Culture | 22 |
| Science (kept) | 15 |
| Diplomacy | 9 |
| Whatever the seat had chosen itself | 8 |

Culture against Science is within chance (z about 1.2), so nothing was changed
on it then. The next section is what came of it.

**Where the lead comes from.** At first from Builders: by turn 50 a seat has
used 6.2 charges to 4.8 and its citizens work 5.0 improved tiles to 3.8, for the
same turns walked. Then from industry: by turn 120 it has 4.8 Workshops to 3.2 and
2.7 Factories to 1.1. It pays for them out of its army (22% less spent by turn
80) and its Settlers (6% less). No seat of either agent was eliminated.

**How much is wasted.** Next to nothing, by either agent. Of all the Production
made, the share that went into a build was 99.8% by turn 50, 99.3% by turn 120
(`jack` 99.7%) and 99.9% by turn 160.

**What it costs.** About 4% more processor time a game than without the
Builders' rule.

## With three, four or six civilizations it plays for Diplomacy or Culture (2026-12-27)

Science finishes too late there: in 7,355 seats of the tournament batch
`20261225T041659Z-cc88` the plan won 10.3%, where an even share is 16.7%. HammerTime now
names a victory on turn 75 at these tables and plays for it beside its industry:

- **Diplomacy, where every victory is open:** with three civilizations up to Emperor, with
  four at King and Emperor, and with six at Prince and below.
- **Culture, with four civilizations at Prince and below**, whichever victories are open
  beside it.

Everywhere else it turns to Science: on turn 120 at Prince and below and in duels, and on
turn 75 above Prince (see "Above Prince the opening closes sooner"). Where it plays for
Diplomacy or Culture so, queues go by payback and citizens lean on Production to the end;
Builders and research go back to the shared controller on turn 120.

**Diplomacy.** One HammerTime a game, both ways on the same maps with every victory open
(Online speed, random civilizations, mains of 2026-12-26 and 27). Games it won:

| Players | Difficulty | Games | The other way | Won that way | Diplomacy from turn 75 | Maps only one way won | z |
| --- | --- | ---: | --- | ---: | ---: | ---: | ---: |
| 3 | Prince | 300 | Science at turn 120 | 41 | **133** | 103 to 11 | +8.6 |
| 3 | Prince | 300 | Culture from turn 75 | 78 | **145** | 99 to 32 | +5.9 |
| 3 | Prince, others leave for it too | 300 | Science at turn 120 | 17 | **122** | 113 to 8 | +9.5 |
| 3 | King | 600 | Science at turn 120 | 124 | **208** | 137 to 53 | +6.1 |
| 3 | Emperor | 300 | Science at turn 120 | 61 | **109** | 68 to 20 | +5.1 |
| 3 | Immortal | 300 | Science at turn 120 | **84** | 97 | 47 to 34 | +1.4 |
| 4 | King | 300 | Science at turn 120 | 31 | **91** | 71 to 11 | +6.6 |
| 4 | Emperor | 300 | Science at turn 120 | 32 | **57** | 39 to 14 | +3.4 |
| 4 | Prince, before #11085 | 600 | Culture from turn 75 | 111 | 203 | 153 to 61 | +6.3 |
| 4 | Prince, since #11085 | 300 | Culture from turn 75 | **76** | 82 | 53 to 47 | +0.6 |
| 6 | Prince, since #11085 | 300 | Science at turn 120 | 18 | **50** | 42 to 10 | +4.4 |
| 6 | Prince, since #11085 | 299 | Culture from turn 75 | 31 | **50** | 40 to 21 | +2.4 |

Bold is the rule. The Congress is won first since its leader bids all the Favor it can
spare (#10525); before that Diplomacy won it 19 of 96 with three at Prince, and Science 12
of 88.

**With four at Prince it plays for Culture.** #11085 sends Domination and Science seats that
give their race up to Diplomacy there, and HammerTime's gain went with it. The two are
level now, and Culture keeps the strategies apart. Above Prince #11085 is not in force.

A second seat in that race takes part of the gain, and with four at Prince all of it. With
one assigned Diplomacy seat among the others HammerTime won 25 of 92 against 6 with three
at Prince, and 29 of 109 against 7 with four at King. No rival's race can be read off the
board by turn 75 (`docs/VICTORY_GENES.md`, "With three players a race given up goes to
Diplomacy").

**With six at Prince** an even share is 50 of 300, which is what Diplomacy won. With no
Diplomacy seat among the others it won 26 of 93 against 7 for Science, with one 16 of 131
against 4, and with two 8 of 75 against 7. Five and eight civilizations wait for turn 120.
These are the tournament's own games, and its readings of the genes stay comparable: in two
batches of 60,000 seats, leaving HammerTime's seats with every victory open out and counting
the Diplomacy seats twice moved the win effects of 850 genes by 0.28 and 0.29 of a standard
error, against 0.23 and 0.22 for as many seats picked at random. None of the 80 and 68 genes
past two standard errors changed sign.

**Culture.** One HammerTime a game at Prince, both ways on the same maps, on two builds of
2026-12-26: `ba68ab4ad`, and `ac1bc6720` with the bigger World Leader bid of #10525. Games
it won, both builds together. The row since #11085 is main of 2026-12-27:

| Players | Diplomacy | Games | Science at turn 120 | Culture from turn 75 | Maps only one way won | z |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 3 | open | 300 | 44 | 86 | 62 to 20 | +4.6 |
| 3 | closed | 300 | **75** | 82 | 47 to 40 | +0.8 |
| 4 | open | 300 | 30 | **48** | 35 to 17 | +2.5 |
| 4 | open, since #11085 | 300 | 15 | **76** | 65 to 4 | +7.3 |
| 4 | closed | 300 | 36 | **62** | 50 to 24 | +3.0 |
| 6 | both (`ba68ab4ad` only) | 250 | **45** | 35 | 19 to 29 | -1.4 |

Bold is the rule; with three players and Diplomacy open it is Diplomacy, above. There the
first column has the rule of #10507, by which a seat on Science fights the leader of the
Culture race; before it HammerTime won 42 of the first 300 maps there and with it 57. With
Diplomacy closed that is as good as Culture, so there, and with more than four
civilizations and Diplomacy closed, the plan still turns to Science on turn 120.

The day before it won more, before main changed how a runaway Culture race is answered
and how well Science plays. Games with one HammerTime only:

| Players | Science at turn 120 | Culture from turn 75 | Main |
| --- | ---: | ---: | --- |
| 3 | 9 of 114 | 40 of 125 (z +4.6) | `adffb0139` |
| 4 | 15 of 214 | 66 of 240 (z +5.7) | `142e49ddb` |
| 6 | 13 of 165 | 21 of 120 (z +2.5) | `142e49ddb` |

Above Prince Culture is not in force. Three players at King won 39 of 124 against 27 of 125
(z +1.8), at Emperor 11 of 57 against 12 of 57, at Deity 15 of 45 against 16 of 64.
Four at King won 26 of 110 against 16 of 107 (z +1.6), and six at Immortal 12 of 105
against 14 of 111.

**It is an industry strategy with less of a lead than it had.** Yields a turn with three
players (`adffb0139`; turn 155 counts only games still going then):

| A seat | Production, turn 119 | Science | Culture | Production, turn 155 | Science | Culture |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| HammerTime, Science at turn 120 | 242 | 110 | 77 | 432 | 331 | 142 |
| HammerTime, Culture from turn 75 | 223 | 91 | 140 | 320 | 148 | 280 |
| Assigned Culture (`tourist`) | 207 | 89 | 155 | 289 | 143 | 296 |

**How the rule was chosen.** Its seats were first dealt four ways. These games include
tables where two of the ways met, so every figure flatters the better one:

| Players | Science at turn 120 | Culture named at turn 75, industry to 120 | That, with the queues on industry to the end | That, with the citizens too |
| --- | ---: | ---: | ---: | ---: |
| 6 (600 games) | 10 of 319 | 38 of 320 | 41 of 288 | 49 of 280 |
| 4 (500 games) | 2 of 165 | 35 of 160 | 53 of 177 | 49 of 157 |

Keeping the industry to the end won more than ending it at turn 120 (z +2.8). Tried
before that, all with the industry ending by turn 120:

| Players | Science at turn 120 | Culture named at turn 75, industry to 120 | That, Science and Culture at 1.2 from turn 75 | Opening closed at turn 100, then Culture |
| --- | ---: | ---: | ---: | ---: |
| 6 | 7 of 292 | 52 of 296 | 37 of 303 | 35 of 299 |
| 4 | 2 of 145 | 41 of 168 | 34 of 145 | 30 of 177 |

Moving only the choice at the end of the opening did little (219 games, six players):
turning to Culture on turn 120 won 6 of 100, for want of Theater Squares, against 1 of
122 for Science.

Not measured: the levels below Prince, where the rules hold too, Religion closed, five
players, and other maps than Continents. Two players are a case of their own.

## Above Prince the opening closes sooner (2026-12-27)

A race is over sooner where rivals have bonuses. In 114 games at King the median Science
victory came on turn 146 with every victory open and 147 with Diplomacy closed, and in
113 at Immortal on turns 127 and 130 (six players, the genes as they ship). HammerTime
turned to Science on turn 120 at every difficulty, made 358 Science a turn on turn 100
at Immortal where an assigned Science seat made 529, and won 8% of its seats at the two
levels.

Above Prince, with three civilizations or more, its opening now closes on turn 75 where
it names no other victory: Science is named, and citizens, Builders and research go back
to the shared controller. Queues go by payback to the end, as after turn 120 before.
Nothing changes in duels or in team games, nor for the `production-first` gene. On live
boards nothing changed until 2027-01-01, and since then only what the next part says.

One HammerTime a game, three ways on the same maps, half of them with Diplomacy closed
(Online speed, Continents, random civilizations). Games it won, and in the last column
those won when Science was named on turn 75 and the citizens stayed on Production:

| Players | Difficulty | Games | Science from turn 120 | From turn 75 | Maps only one way won | z | The other way |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 6 | King | 300 | 21 | **38** | 23 to 6 | +3.2 | 33 |
| 6 | Emperor | 200 | 20 | **27** | 16 to 9 | +1.4 | 23 |
| 6 | Immortal | 200 | 19 | **36** | 22 to 5 | +3.3 | 27 |
| 6 | Deity | 200 | 5 | **24** | 19 to 0 | +4.4 | 22 |
| 4 | Immortal | 300 | 31 | **50** | 30 to 11 | +3.0 | 38 |
| | Together | 1200 | 96 | **175** | 110 to 31 | +6.7 | 143 |

Giving the industry back won 175 of the 1200 games and keeping it 143 (86 maps to 54, z
+2.7). On the first look, 700 maps, it was 98 to 82 (z +1.7), and the industry stayed.
This was the second look, and the mark set for it was z 2.5. An opening closed on turn
50 won 30 of the 200 at Immortal with six players.

### And for a live seat at a large table without Barbarians (2027-01-01)

In the first filmed game it played in "Series 5" (Game 13: ten players, Large Pangaea,
Emperor rivals, Online speed, no Barbarians) HammerTime's first Campus stood on turn 83, where JackOfAllTrades
had one on turn 40, and on turn 90 it made 71 Science against 178. Its opening there still
ran to turn 120. Seats told to play as live ones, three HammerTime seats a game beside a
JackOfAllTrades and a Religion seat, the turn drawn by seat:

| | Turn 120 | Turn 75 | z |
| --- | ---: | ---: | ---: |
| Seats | 1,436 | 1,444 | |
| Won | 30 | **49** | +2.1 |
| Chance to win as read on turn 125, of 100 | 1.93 | 2.55 | +2.5 |

The rule was written before these 960 games: in if the chance read on turn 125 is at
least 1.64 standard errors higher. An earlier test of 720 games gave +0.54 (z +1.5) on
the same reading and was turned down by a condition on Production, which falls: on turn
125 from 401 a seat to 355 there, for 219 Science against 178. Turn 50 was no better.

### A race from turn 1 at the table of ten (2027-01-01, on in the filmed games)

Every seat of the default genome plays this opening, and `adaptive-early-victory` names
its victory on turn 1. HammerTime named none until turn 75, and until then each rule that
asks for a victory target stood aside. At the filmed table of ten it was behind
JackOfAllTrades in Production, its own strength, from turn 50 on. The gene
`industry-races-from-the-start` names Science on turn 1 there and leaves the industry its
75 turns. On the same 360 maps (seeds 7592000 to 7592359), three HammerTime seats a map
beside a JackOfAllTrades and a Religion seat:

| | Science from turn 75 | Science from turn 1 | Difference |
| --- | ---: | ---: | ---: |
| Chance to win as read on turn 125, of 100 | 3.60 | 4.49 | +0.89 ± 0.28 |
| HammerTime seats that won, of 100 | 3.98 | 5.65 | +1.67 ± 0.68 |
| Games a CIVVIS seat won, of 100 | 49.4 | 50.3 | +0.8 ± 2.7 |
| The other two seats, wins of 100 | 18.8 | 16.7 | -2.1 ± 1.3 |

The rule was then written behind its gene and played on 360 maps that no earlier test had
used (seeds 7594000 to 7594359), in two blocks of 180, with the pass mark set before the
games: the chance up in both blocks with a pooled z of at least 2, and no fewer wins.

| New maps | Science from turn 75 | Science from turn 1 | Difference |
| --- | ---: | ---: | ---: |
| Chance to win, first block | 4.13 | 5.56 | +1.42 ± 0.41 |
| Chance to win, second block | 3.92 | 4.32 | +0.40 ± 0.36 |
| HammerTime seats that won, of 100 | 4.26 | 5.93 | +1.67 ± 0.72 |
| Games a CIVVIS seat won, of 100 | 46.7 | 50.6 | +3.9 ± 2.6 |
| The other two seats, wins of 100 | 16.9 | 16.4 | -0.6 ± 1.3 |
| Production, turn 80 | 196 | 216 | +20 ± 2 |
| Science, turn 80 | 68 | 80 | +12 ± 1 |

It passed: this seat wins more, and on both sets of maps by the same amount. For the five
seats together the gain is not proven (+2.4 ± 1.9 games of 100 over all 720 maps). The
same race with the industry kept to turn 120 gained less (chance +0.27 ± 0.27). The older
finding below, Science from turn 1 winning 108 of 192 games against the turn-120 switch,
points the same way.

On film the lack of a victory had a second cost. In both Series 5 games HammerTime played
(Games 14 and 16) its plan from turn 21 on was Religion ("a Prophet is a finite race worth
entering now"), and it built a Holy Site it never used. None of 34 other filmed seats with a
victory of their own other than Religion did that.

The rule is on through `deploy/large-table-force-on.txt`. In `rhai-5-live-whole` and
`rhai-5-live-science` it changes nothing (6 maps each): they have Barbarians.

## At Deity, with a victory assigned (2026-12-23)

The live Deity seat's exact rules with this one added, six players at Online
speed against stock-calibrated Deity rivals, every victory open, 432 paired maps
a row. The build predates the Builders' runs of jobs.

| Seat | Wins without | Wins with | z | Statues of Liberty | Production at 125 |
| --- | --- | --- | --- | --- | --- |
| Diplomacy, any civilization | 247 | **203** | -4.1 | 231 to 184 | 136 to 167 |
| Religion, Russia | 176 | 164 | -1.0 | 123 to 79 | |

Every win of the Diplomacy seat is by points, and the Statue of Liberty is where
it gets the last of them. Its Harbor came at a median of turn 97 without this
rule and turn 123 with it. The queue claim is asked before the Statue's Harbor
claim, and the research goal passes Celestial Navigation by; which of the two
does it has not been tested. Until one is fixed and measured, a seat assigned
Diplomacy stands aside (`production_first_stands_aside`).

## What the third pass changed

The first two passes changed what was queued and left the first fifty turns
level with `jack`. A count of what Builders did with their turns showed why: by
turn 50 a seat's Builders had walked 17 turns to use 5 charges, and three in ten
of the tiles they improved had nobody on them. The shared rule takes a hex for
half a turn, and mines go on hills, where a hex is a whole turn.

Each row is the lead over `jack` with the change less the lead without it, on
the same maps:

| Change | Maps | Production, turn 35 | turn 50 | turn 65 | turn 100 | Total by 120 |
| --- | --- | --- | --- | --- | --- | --- |
| Builders' runs of jobs | 48 | 0.0% | +4.4% (z 3.9) | +4.3% (z 3.0) | | |
| The same, and one trained within 20 turns' payback | 48 | 0.0% | +4.2% (z 2.9) | +5.2% (z 3.5) | | |
| **Kept: both, and ahead of the Settler**, on fresh maps | 96 | +1.2% (z 1.8) | +1.8% (z 2.3) | +4.6% (z 4.2) | +4.6% (z 3.3) | +2.9% (z 2.7) |

The fresh maps are the figure to believe. Tried on top of it and dropped:

| Change | Maps | What it did |
| --- | --- | --- |
| Mining first | 48 | 4.5% less Production at turn 50 (z -2.9) |
| The Builder trained in the city nearest the work | 48 | 5.0% fewer cities at turn 65 (z -3.3), no more Production |
| No lean on Production before turn 50 | 48, then 96 | +2.9% at turn 65 on the first maps, +0.4% on the others |
| Twice the lean before turn 50 | 48 | nothing |
| Food at 0.8 of Production and not 0.5 | 48 | 3.7% fewer cities at turn 65 (z -2.5), no more Production |
| The first Trader ahead of the Settlers | 48 | nothing |
| Builders within 40 turns' payback | 48 | nothing over 20 |

## What the second pass changed

The first version (#8648) counted Science and Culture at 0.6 throughout and
gave its queues back on turn 120. Both changes were read as the lead over
`jack` with the change, less the lead without it, on the same maps.

**Science and Culture at 0.3 through turn 50**, on 336 maps to turn 65 and 240
beyond it:

| | Turn 50 | 65 | 80 | 100 | 120 |
| --- | --- | --- | --- | --- | --- |
| Production | +1.2% (z 4.5) | +1.0% (z 2.6) | +1.8% (z 3.1) | +0.3% (z 0.4) | +1.2% (z 1.2) |

It holds 1.7% more cities at turn 65 (z 3.5) and 1.2% less Science at turn 100
(z -1.4). By turn 50 a seat has 0.05 Campuses and not 0.38, and has spent 3%
more on Settlers. The gain is real, small, and over by turn 100. On the 192
maps played after it was chosen it reads +1.2% at turn 50 (z 3.7) and +1.5% at
turn 80 (z 2.3).

**Queues by payback to the end, Science and Culture at 1.2**, on 144 maps: 2.8%
more Production at turn 160 (z 3.3), 4.7% at turn 180 (z 2.9), and 5.9% more
Science at turn 160 (z 4.2). It won 210 of those 288 games against 190 without.
Two of the three runs carried the early weight as well, which has faded by
then. Counting Science at 1.2 and not 0.6 costs 2.2% of the Production at turn
160 and buys 10.5% more Science (48 maps).

## What was tried and dropped

Every row played the same 48 maps, six players, 96 games closed at turn 125,
and reads against `jack` at the same tables. The standard error at turn 120 is
about 2 points.

| Research order | Production, turn 80 | turn 100 | turn 120 | Total by 120 |
| --- | --- | --- | --- | --- |
| No goal of its own | +6.3% | +10.5% | +19.6% | +10.3% |
| Industrialization after Education | +6.0% | +15.5% | +30.5% | +14.0% |
| Industrialization after Apprenticeship | +5.4% | +15.0% | +29.5% | +13.9% |
| **Kept: Apprenticeship, Education, Industrialization after Construction** | +8.1% | +16.6% | +29.6% | +15.2% |
| The same, begun after Currency | +3.3% | +7.3% | +21.1% | +8.8% |

The kept order was chosen on 48 other maps, beside "Industrialization after
Education": 2.3% more Production in total by turn 120 (z 2.7), 6% more Science
at turn 100 (z 4.3) and as many cities.

Added to "Industrialization after Education":

| Change | Turn 80 | turn 100 | turn 120 | Verdict |
| --- | --- | --- | --- | --- |
| Nothing (finished code) | +6.8% | +13.5% | +26.8% | |
| Nothing (trial build) | +6.0% | +15.5% | +30.5% | |
| Idle Gold buys by payback too | +5.5% | +14.6% | +28.4% | no gain |
| Pantheon chosen by the land's Production | +5.6% | +14.6% | +30.6% | no gain |
| Policy cards count Production twice | +5.0% | +14.7% | +30.2% | no gain |
| First Builder ahead of the Settlers | +4.3% | +12.6% | +27.8% | no gain, and 5% fewer cities than `jack` against 2%; kept in the third pass, once Builders stopped walking their charges away |
| Mining first | +4.9% | +11.3% | +26.6% | the same |
| Wonders by payback (Ruhr Valley, Colosseum, Pyramids) | +7.2% | +15.8% | +29.8% | real, but nothing on top of the kept research order |

Without a research goal, Builders that clear unworked Woods cut the lead at
turn 120 from 19.6% to 11.0%, and leaving a city due a Settler to train it
changed nothing.

The second pass tried the first sixty-five turns again. Each row reads against
the first version on the same maps, 48 unless it says otherwise:

| Change | Production, turn 65 | turn 80 | turn 120 | Verdict |
| --- | --- | --- | --- | --- |
| A Settler, when one is due, ahead of the payback queue | -0.8% | +0.5% | +0.9% | 5.6% more cities at turn 65 and no more Production by 120 |
| Urban Planning ahead of God King | +0.7% | +1.7% | +5.1% | not repeated: with the learning weight and a shorter limit, -1.7%, -0.4% and +0.6% on 96 maps |
| Payback limit 25 turns to turn 50, with the learning weight (96 maps) | +0.7% | +2.3% | +0.8% | nothing over the weight alone |
| Luxuries improved for their Amenities, with both of those (96 maps) | +0.4% | +1.2% | +1.5% | no gain |
| All four, with the learning weight (96 maps) | -4.3% | -1.1% | -1.9% | worse |
| Citizens lean on Production to the end | | | | 2.3% more Production at turn 160, no more Science, and 63 wins to 68 without it |

A second Settler for the Monument in the opening book, in three orders, moved
Production at turn 65 by less than 1% on 96 maps.

Two choices were about the victory, so they were played to the end, 96 games
each:

- **Holding the opening to turn 160** kept the same Production lead and won no
  more than `jack`: 49 games to 47.
- **Aiming at Science from turn 1** won 108 games of 192 against the kept
  turn-120 switch, over two sets of maps. It also gave up 2 to 3% of Production at
  turn 80, 4% at turn 140 and 4% of its cities. This agent is the one that
  puts Production first, so the switch stays late; an agent built only to win
  should look at that result again.
