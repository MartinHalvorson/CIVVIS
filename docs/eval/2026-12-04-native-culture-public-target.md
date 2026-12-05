# Keep the public Culture target through first contact

Firaxis World Rankings publishes each major's visiting tourists against one
more than the highest domestic count of all living opposing majors. The
maximum excludes the contender's team, but does not exclude an unmet major.
The old mirror rebuilt that denominator from the met-only rival list.

In 23 December 4 Deity Continents games with Culture enabled, 17 same-turn
contender readings acquired a larger known defender while the previously
observed domestic counters and that contender's visiting tourists stayed
fixed. Seven of those had nonzero visiting tourists. At turn 108 of
`civvis-t7-20261204T061129Z`, Arabia's five visitors appeared to need only
100; the same-turn sighting of Persia raised the known target to at least
170. At turn 131 of `civvis-t7-20261204T044706Z`, Babylon's 28 visitors
went from a partial target of 162 to a 183 target when the last unseen major
was met. These are visibility artifacts, not in-game changes to the target.

The exporter now emits the same positive target that the game's Culture
screen publishes for our seat and met rivals. It never emits a hidden
identity, individual unseen count, or new rival. Failed reads omit the
aggregate. The core uses it for the public victory ratio, the risk ratio,
the curve history, and the theater/heist defense checks. Existing replays
and model play retain their original reads when no host target is present.

The primary population metric is the six-player Firaxis Deity win rate,
with losses to rival Culture tracked separately from Science. This change
aims to remove premature Culture reactions and preserve a continuous risk
reading when legitimate first contact arrives. It is automatically armed
once the native seat and exporter use the revision. Compare the first 30
eligible post-deployment Deity games with recordings on the old exporter,
including incomplete-contact frames and the acceptance of the new key.
Do not infer a win-rate gain from the first-contact examples or pool them
with model self-play. The late fully charted Korea–Nubia loss is not
explained by this missing field.
