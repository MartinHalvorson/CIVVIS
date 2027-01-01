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
