### What changed in the orders

In `20261216T081546Z` on turn 146, the treasury held 376 Gold, Coal
stock was zero and four Coal arrived per turn. Four would have covered
only the remaining shortfall. Keeping all covered cities powered would
have taken seven. Three Labs were dark in range. The revised planner
asked a peaceful rival for the 15 Coal it listed, up to 495 in trade value.

The first attempt let extra requests compete with existing trades. On
turns 146, 149 and 170 of `20261229T042750Z` they replaced two offers
of Niter and one of Salt. The historical host sent closes on the same
turns and resources worth 176, 325 and 150, or 651 combined. That is a
real opportunity cost to guard against. It is not a measured cash gain
relative to the original planner.

[The revised planner](https://civvis.ai/github/pull/13295) keeps the
ordinary priority for an immediate shortfall. Only the extra requests
wait until other deals, including the market, have had their turn.
An active Oil or Nuclear plant keeps the conservative shortfall test
because the source of each delivery is ambiguous. The late check for
an identical refused order stopped three further requests that would
have bypassed the cooldown.

| Decision comparison against the original | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Decisions replayed per build | 27,833 | 64,369 |
| First attempt, added Coal requests | 4 | 22 |
| First attempt, omitted sales / Coal requests | 3 / 0 | 0 / 2 |
| Final, added Coal requests | 1 | 13 |
| Final, omitted sales / Coal requests | 0 / 0 | 0 / 1 |
| Games with a final difference | 1 | 9 |

Every final addition was on the first frame with two to four unpowered
Labs in reach of one plant. Every peaceful seller listed at least the
requested 15–20 Coal. In `20261204T084335Z` two earlier requests for 20
to rival 4 appeared on turns 155 and 158. One later identical request
on turn 164 disappeared. Removing just the named Coal differences left
every ordered list identical. The 669 active rules also matched across
all recordings and both builds.

Three turns after 12 of the 14 new requests the historical board was
still observable. All 12 had zero stock, 11 still had two or more of
the same Labs dark and all 12 had at least one. Historical play follows
its own orders. This is a check on which shortages persisted.

Turning explanations off reproduced all 5,002 decisions in the ten
changed games and the game with the protected sales. On the 397-frame
sales recording, six alternating pairs of whole processes gave a change
of −0.03% ± 0.06% in retired instructions and −1.06% ± 0.82% in cycles
(mean log ratio times 100, one standard error). This sample shows no
clear change in compute cost.
