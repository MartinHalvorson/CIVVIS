### What a verified request buys

| Recorded buy event | Dec 11–30 | Dec 1–10 |
| --- | ---: | ---: |
| Plain Coal requests | 40 | 44 |
| Verified orders | 35 | 43 |
| Matched replies, all refusals | 39 | 43 |
| Over the ceiling | 30 | 26 |
| No positive price | 6 | 16 |
| Within budget at a positive price | 3 | 1 |
| Recorded deal closes | 0 | 0 |

China in `20261229T042750Z` asked for 20 Coal on turn 158. The reply
priced it at 3 Gold plus 5 per turn. The controller values recurring Gold
at 25 times the rate, giving 128 against a ceiling of 620. The next two
affordable prices were 300 and 231. In the earlier set, turn 185 of
`20261208T232304Z` returned 249 against 615.

Across 82 recorded sets of terms the controller used to drop all 82.
[The session change](https://civvis.ai/github/pull/13299) kept just
these four open, with no payment and no new bid. Injecting a matching
adjustment then closed each exactly once. An over-budget offer, a smaller
lot or an incomplete reading failed. These four replies came from two
games. No recording shows whether a rival would have followed the
refusal with a usable adjustment had the session stayed open.
