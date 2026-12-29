### Six corrections together

Take the tree at `30404f482a`, with the Feudalism rule off. Apply just
the reviewed changes from #12323, #12352, #12365, #12380, #12470 and
#12492. Replay the same 104 histories through both versions. Repeat
with the binary order reversed. Both passes reproduced the same
changes in 1,081 of 39,466 decisions in 63 games. The first difference
in 39 games involved land purchases. Later changes include consequences
for the planner’s memory. All 164 changed decisions from the narrower
individual checks showed the same additions and removals.

For each history take 100 times the logarithm of the ratio of new cost
to old. On the timed pass CPU changed by −0.31 ± 0.31 and elapsed time
by +0.46 ± 0.55. On the second, retired instructions changed by
+0.023 ± 0.011 and cycles by −0.26 ± 0.37. These numbers approximate
percent changes. The evidence supports a small increase in instructions.
