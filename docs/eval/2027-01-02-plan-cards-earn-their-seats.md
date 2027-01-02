# A plan's policy card gives up its seat when its yields measure worse

2027-01-02. Each plan names policy cards that go into the government first. On film those
named cards sometimes paid less than a card left outside: a Science plan kept Natural
Philosophy with few Campuses, a trading plan kept Merchant Confederation with few Envoys.
`plan-cards-earn-their-seats` (#13807) prices the seated card and the best card outside by
what each yields on the day, and changes them when the other is clearly better. The code is
`src/ai/advanced/policies/earned_seats.rs`. This note records why the seats of a
free-for-all with eight or more players now play it.

## What was measured

The simulator's copy of the Series 5 table: ten players, five of them CIVVIS at Prince and
five RHAI at Emperor, Online speed, 250 turns, Large Pangaea, Better Balanced Game rules,
Diplomatic Victory off. Every map was played twice with the same deal, with the rule and
without it. Differences are with the rule less without it, one standard error after them.

The first version changed every plan's cards: +0.19 +-0.28 on the forecast over 270 maps,
nothing. The second leaves a seat that plays for Religion alone, because no yield counts
what its cards do for Missionaries and Apostles. It was played on 360 maps (seeds 7480540
to 7480899). None of them had been used to choose that exception. The pass mark was set
before the first game.

| | Without | First 180 maps | Other 180 maps | All 360 |
| --- | ---: | ---: | ---: | ---: |
| Forecast, the four seats it touches | 3.22 | +0.78 +-0.30 | +0.96 +-0.32 | **+0.87 +-0.22** |
| Wins of those four seats, of 100 | 6.74 | +0.14 +-0.82 | +3.06 +-0.87 | +1.60 +-0.60 |
| Wins of all five seats, of 100 | 9.56 | +0.11 +-0.71 | +1.89 +-0.75 | +1.00 +-0.52 |
| Games a CIVVIS seat won, of 100 | 47.8 | +0.6 +-3.6 | +9.4 +-3.8 | +5.0 +-2.6 |

The forecast is a seat's chance to win read from its state during the game. It is steadier
than wins, so the pass mark was set on it: up with z of at least 2 and in both halves, the
four seats' wins not down, and games won by any CIVVIS seat not down by more than one
standard error.

| All 360 maps | Turn 80 | Turn 100 | Turn 125 |
| --- | ---: | ---: | ---: |
| Production | +0.9% | +2.0% | +2.8% |
| Culture | +1.0% | +3.5% | +2.6% |
| Gold | +3.3% | +0.3% | +7.7% |
| Science | -0.3% | 0.0% | +1.7% |

The figures at turn 125 are within two standard errors of nothing, except Gold.

On 30 recorded seats of the filmed games the rule asks for other cards on 17% of turns.
Liberalism comes in most often and Natural Philosophy goes out most often. It reversed a
change within five turns nine times.

## What this does not show

- Games won by any CIVVIS seat are not proven up by themselves (z 1.9).
- The two halves agree on the forecast and not on wins: nearly all extra wins came in the
  second half.
- Nothing was played at smaller tables, in duels or on the ladder, so the rule stays off
  there.
