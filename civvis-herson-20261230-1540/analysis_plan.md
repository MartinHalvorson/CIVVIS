# Readback rules before results

Use all 300 matched maps in each profile. First reaching city three is
censored at 61 for maps without a third city through turn 60. Also show
the number that reached it by 60. Measure founder travel as the total
turns on the board for Settlers that founded divided by their count,
per game, conditional on having one in both games. Report captures and
the count that founded per game separately. The turn-60 outcomes guard
against misreading a short successful walk that few Settlers survive.
Compare per-turn CPU and elapsed seconds by 100 times the paired log
ratio. Resample whole paired outcomes within each 150-seed block with
a fixed RNG for the 95 percent win interval. Separate any-victory wins
and Science wins.

The mixed and unassisted Science runs set --assigned-lanes-stay. The
assisted Science profile does not. With settler-turns-home-at-once in
the baseline, the close-to-home search starts immediately there and
after a delay elsewhere. Interpret as different settings.
