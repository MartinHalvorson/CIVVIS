# The Science lane, loop of 2027-01-01 (agent claude-science, draft #13660)

## Where the real lane loses (read before any game here was played)
Real six-player games with the Science target since 12-08: Deity 104 games, 3 launch wins, 67 lost to a
rival's launch (median t184). Recordings since 12-14 (science_race.py): Deity 29, Immortal 17, Prince 24.
- Deity: Rocketry t150, Spaceport 11 turns later, last ship 33.5 turns after Rocketry, landing 10.5 later.
  Science t50/75/100/125/150: 13/23/52/81/124; best rival 64/125/198/324/407. One Campus at t75.
- Prince: Rocketry t134, Spaceport 12 turns later, last ship 44 turns after Rocketry, landing t195.
  Satellite, Moon, Mars and last ship each done 5 to 7 turns after they could be begun: with the pad
  about 36 of the 44 turns wait for Production, not for a technology.

## 1. WHAT EACH STAGE IS WORTH (written before play; stages/, 13 runs)
Deity Science table (profile rhai-5-live-science, seat on Emperor's bonuses), 240 maps 1200000000-, and the
same table at Prince without a bonus, 100 maps 1201000000-. Same maps in every arm, one gift an arm:
pad (first Spaceport free at Rocketry), bank (a rule, nothing given: the pad city leaves its turns without a
build before Rocketry and the Spaceport gets them), space (Spaceports and projects x1.5), late (Science x1.5
from Rocketry), early (Science x1.5 from t40 to Rocketry), Amenities +3 from t40, Housing +3 from t30.
Read: wins paired by map (sign test, error), our landing turn on maps both arms land, first pad after
Rocketry, last ship after Rocketry.
Marks at Deity: a gift of +10 of 100 at z >= 2.5 names the stage to work on. Under +5: that stage is closed here.
Bank did its work if the pad stands 5 turns sooner after Rocketry (median) and at least 80% of what was kept
goes into the pad. Bank goes on to a real rule (AI and live mod) only if it did its work AND lands 2 turns
sooner at Prince or Deity (paired, z >= 2.5) AND does not lose wins (not below -3 of 100).
One look. A rule that passes is repeated on new maps before it ships.

## Changed before any game of the batch was played (21:30Z)
- A check on ONE map of the Prince block (1201000000; off, pad, bank) showed the kept Production going astray:
  the seat put its Spaceport in another city (pad 14 turns after Rocketry, 661 Production elsewhere). The city
  that kept its turns now begins the Spaceport itself. That map was seen: landings 180 off, 183 pad, 181 bank.
- Recorded real games that launched the last ship (28): it waited last for Smart Materials in 18 and for Mars in 10
  (Deity 3 of 4, Prince 9 of 17). So a faster pad can only save what the technologies leave; `late` is the
  arm to compare it with.
- Research off the road after Rocketry (Advanced Ballistics to Nuclear Fusion) is the way to a hidden
  technology's possible parent, not waste: `hidden-goal-opens-the-future-tree` already handles it. Closed.
The marks above stand as written.

## 1 READ (23:05Z, run 53205616166, 2,420 games). One look, by the marks above
| gift | Deity wins of 100 (240 maps, 54 without) | landing, both arms land | Prince wins (100 maps, 75 without) | landing |
|---|---|---|---|---|
| Amenities +3 | +19.6 (z 5.9) PASS | -7.9 turns | not played | |
| Science x1.5 after Rocketry | +13.3 (z 5.3) PASS | -7.6 | +8 (z 2.8) | -8.9 |
| Housing +3 | +10.0 (z 3.3) PASS, just | -2.1 | not played | |
| Science x1.5 t40 to Rocketry | +7.5 (z 2.4) between the marks | -5.3 | not played | |
| Spaceports and projects x1.5 | +3.3 (z 1.6) CLOSED | -1.0 | +3 (z 1.1) | -2.4 |
| kept Production (bank) | +1.2 (z 0.9) CLOSED | 0.0 | +3 (z 1.0) | -0.6 |
| first Spaceport free | +0.4 (z 0.3) CLOSED | -0.2 | 0 | -0.6 |
The bank did its work (pad 5.2 and 7.2 turns sooner, all of it into the pad) and bought nothing: closed, do not build it.
LIMIT: with Emperor's bonuses the Deity seat makes 207 Science on t100, the real one 52 (Prince: 85 here). So
those Deity figures are of a much stronger seat; the next batch plays Prince on new maps and Deity WITHOUT the bonus.
Real seats (amen_live.py, 69 recordings): 55 to 80% of cities at 0 to 2 spare Amenities (+0%), 7 to 42% short, 0 to 29% at
three or more; the median city gets nothing from it, the mean is -2 to -4% up to t120 at Deity and Prince. Arenas and Complexes give ~0.5 a city.

## 2. AMENITIES, AND A RULE THAT BUYS THEM (written before play; amen/, 10 runs, 2,160 games)
Prince 200 new maps 1202000000-: off, Amenities, Housing, early Science, colo, cfree. Deity without a seat bonus 240 maps
1203000000-: off, Amenities, colo, cfree. `colo` is a RULE, nothing given: the league's early Colosseum
(league_colosseum.rs, measured only at tables of ten under league rules) in this seat. `cfree` gives it on t60.
Marks. Amenities: stays the stage to work on if its landing is 3 turns sooner at Prince (z >= 3).
colo goes on to 500 new maps if it lands 2 turns sooner at Prince (z >= 2.5) and does not lose wins at either
level (not below -2 of 100), or wins +5 of 100 (z >= 2) at either. If cfree itself is under +3 of 100 and under
2 turns at both, the Colosseum is closed here whatever colo shows. Housing, early: under +3 and under 2 turns = closed.
One look.

## 2 READ (00:55Z, run 53212674798, 2,160 games). One look, by the marks
| arm | Prince wins of 100 (200 maps, 83.5 without) | landing, both land | Deity, no bonus (240 maps, 1 win without) |
|---|---|---|---|
| Amenities +3 | +9.5 (z 3.5) | -15.8 turns (z -16) PASS | 4 wins; Rocketry -6.1 turns |
| Colosseum given t60 | +3.5 (z 1.5) | -7.2 (z -8.7) | 0 wins |
| early Colosseum RULE | -2.0 (z -0.7) | -0.7 (z -0.8) MISSED | 1 win |
| Housing +3 | +1.0 | -3.7 (z -3.6) weak | |
| early Science x1.5 | +1.0 | -4.8 (z -5.4) weak | |
The rule is CLOSED in this seat: it stood at t83 in every Prince game, but cost Science on the way (-3.8 on t100).
VALIDITY: the Deity seat without a bonus makes 12 / 51 Science at t50 / t100, the real one 13 / 52. This is the table
for Deity. It wins 1 of 240 (real lane: 3 launches in 104). Rivals land at t169 (median); at that turn 47 of its 199
Science losses had Rocketry, 13 the Moon, none the last ship.
Real luxury asks (33 recorded games since 12-25, lux_asks.py, ask_times.py): 573 of 1,457 never answered, about 500 of them
because the talk opened only after the end turn and was closed unasked. First of a turn heard ~80%, second 49%, third 21%.
Later talks that are heard open within 0.5 s of the one before; the rest had ~3 s of free screen and did not open.

## 3. SMALLER AMENITY GIFTS, AND EVERYTHING AT ONCE AT DEITY (written before play; price/, 3 runs, 640 games)
Same maps as section 2, whose `off` rows are the baseline (nothing but the new names changed). Prince 200 maps:
Amenities +1, +2. Deity without a bonus 240 maps: Amenities +3, Housing +3, Science x1.5 early and late together.
Use: +1 and +2 say what more luxuries can be worth; no mark. Deity: under 60 wins of 240 with everything given,
no rule for the economy can make Science the way to win at Deity, and the loop says so and works at Immortal and below.
