
## What it measured

### When the Science seat gets the Labs

Each cell counts starts reaching the milestone and gives the median turn
among those starts. The groups shrink at different rates. In particular,
subtracting two column medians would give the wrong delay.

| First observed | Dec 11–30 · 67 | Dec 1–10 · 151 |
| --- | ---: | ---: |
| Education | 59 · 77 | 146 · 75 |
| University or Madrasa | 51 · 96 | 128 · 91.5 |
| Chemistry | 41 · 144 | 101 · 143 |
| Research Lab | 31 · 150 | 82 · 148.5 |
| Powered Lab | 25 · 150 | 71 · 148 |
| Rocketry | 32 · 150 | 90 · 146.5 |
| Spaceport | 21 · 162 | 58 · 157 |
| Earth Satellite | 20 · 164.5 | 50 · 160 |
| Moon Landing | 14 · 167.5 | 42 · 166.5 |
| Mars Base | 12 · 176.5 | 30 · 174 |
| Exoplanet Expedition | 7 · 182 | 15 · 186 |

Within games, Chemistry to the first Lab took a median five and six turns.
Universities followed Education by 16 turns in both sets. Oxford appeared
in the build menu in five and 15 starts. At the first offer, the quickest
city quoted a median 21 and 19 turns. No first frame showed it under
construction or completed. A blanket Oxford order would commit a busy
city for a substantial part of the remaining race.

### Power on the board

| Observation | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Observed turns | 8,981 | 20,649 |
| Lab city-turns | 3,783 | 12,441 |
| Unpowered Lab city-turns | 1,833 | 5,311 |
| Turns with any dark Lab | 657 | 1,863 |
| At least two dark Labs within six tiles of one active Coal plant | 250 | 618 |
| Low stock and a recurring shortfall missed by counting only unmet Power | 33 | 114 |
| Also a peaceful seller listing at least 10 Coal | 28 in 4 games | 114 in 20 games |
| Same two or more Labs still dark three turns later | 21 of 27 seen | 81 of 99 seen |

The last two filters require at least 100 Gold, nonnegative income and
fewer than 10 Coal. Coal income must be positive and cover the remaining
shortfall but fall short of the recurring load. Count each covered city
once, even under two plants. Subtract free Power and skip a city powered
by its project. Round each city's remaining demand up in units of four
Power per Coal. The game's `Expansion2_Resources.xml` gives Coal four
Power and `Expansion2_Buildings.xml` gives the Lab five powered Science.
All 126 follow-up boards with a reading at three turns still had fewer
than 10 Coal. These windows overlap. A seller's inventory gives no price.

In 102 and 247 matched changes of Power, the Lab's own contribution
was higher with Power every time. The median gap was 5 Science in both
sets. Median whole-city differences were 5.5 and 5.25. Of these changes,
52 and 53 involved a project supplying Power. City output can change
for other reasons. In Longxi in `20261229T042750Z`, leaving Industrial
Zone Logistics for a Settler between turns 154 and 155 coincided with
the Lab falling from 14 to 9 and city Science from 35.75 to 30.25.
A powerless city may need a plant, grid coverage or a project. Only
a fraction of the outages fit the Coal purchase test.
