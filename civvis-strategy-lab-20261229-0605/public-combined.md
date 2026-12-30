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

Play the same two versions on the following starts. The games use the profiles above. A different journal can be a change in wording alone. Count the games in which measured results changed beyond timing.

| Setting | First seed | Changed games / pairs | Wins | Gain / loss | Change (points, 95% interval) |
|---|---:|---:|---|---:|---|
| Mixed | 1870800000 | 7 / 64 | 27 → 26 | 0 / 1 | −1.56 (−9.56 to +9.32) |
| Science without bonus | 1870900000 | 6 / 48 | 0 → 0 | 0 / 0 | +0.00 (−8.72 to +8.72) |
| Science with bonus | 1871000000 | 12 / 48 | 24 → 23 | 0 / 1 | −2.08 (−12.57 to +12.26) |

On 1871000043 the first difference observed on turn 132 involved a
Trader's destination. Ulaangom already had three specialty districts
and six citizens. The original plan reached seven by turn 133 and nine
by 160. The new one stayed below seven through 165. A Science win
on 168 became a rival Culture win on 166. Losing the extra credit
for a district slot can still cost real growth.

On 1870800034 a Builder stayed close to damaged Cotton on turn 133.
The improvement worked again by turn 136 instead of 149. Babylon's
Diplomatic victory on 152 became a Religious defeat on 149. Arabia
converted Ugarit to reach six of eleven Phoenician cities. The two
games ended with Babylon holding ten cities and none lost.

A read-only observer reproduced both sides of both losses, matching
the original decision journals and game rows apart from timing.
The initial changes are visible. The later swings cannot be assigned
to one local decision. Two losses and no gains across these three
settings warrant further checks. There is no demonstrated increase
in wins from combining the corrections.
