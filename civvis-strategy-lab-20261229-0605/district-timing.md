### Can the city reserve a cheaper district and return to its Builder?

In the [opening guide](https://www.youtube.com/watch?v=L86-YHkfxbQ), Herson places a Commercial Hub, fixes its price, then returns to a Builder. This is a promising way to limit the cost of an early district. It also occupies a slot and a tile before the city needs the district.

Check the ordinary Campus, Commercial Hub, Harbor and Industrial Zone through turn 100. Match each new unfinished district to the host’s verified production action for its city and type on that turn or the previous one. Require a second turn with a quote for the same site to check the lock. The quoted price stayed constant for all 569 foundations seen on multiple turns.

Now give the analysis hindsight. Look up the first earlier menu offering the same district in the same city on the tile that was eventually used, with no prior investment. Compare that price with the quote at the actual foundation. A positive difference means the earlier quote was lower.

| Recordings | Verified foundations | Rechecked prices | Earlier same-site offer | Median wait | Median price increase | Earlier cheaper / dearer | Earlier tile in use |
|---|---:|---:|---:|---:|---:|---:|---:|
| Recent 40 | 245 | 238 | 211 | 15 turns | 12 | 177 / 6 | 57 |
| Earlier 64 | 340 | 331 | 309 | 13 turns | 10 | 255 / 2 | 88 |

At Thebes on December 23, the Campus site at (18, 11) cost 44 on turn 31 and 46 when the city took it on turn 33. At Ephesus in the game starting December 29 at 05:14 UTC, the Commercial Hub quote went **down** from 80 on turn 81 to 57 on turn 98. Choosing one district earlier can also affect the price of others. The price differences cannot be added up as savings.

Could the AI have known what to reserve? At each city's first eligible `produce_next` for each district through turn 90, require the exact tile in the current menu and no placement or investment. Use the controller with the six corrections. Check the recorded game for ten more turns. The host treats the hint as a choice for the next time the queue becomes empty. It makes no placement then and there.

| Recordings | First eligible hints | Same district and tile | Same district elsewhere | Another district only | None | Incomplete |
|---|---:|---:|---:|---:|---:|---:|
| Recent 40 | 167 | 33 | 27 | 71 | 34 | 2 |
| Earlier 64 | 251 | 30 | 32 | 91 | 92 | 6 |

Most hints arrived a turn before the current build would finish. For 15 recent and 14 earlier hints, the city placed that district on that tile the next turn. Both groups had a median price change of zero. In 14 of 33 and 20 of 30 same-site matches within ten turns the city worked the tile during the wait. Restricting the sample to hints whose city, turn and district agreed with an actual `build_hint` event left 27 matches in 136 recent hints and 21 in 177 earlier ones. The event does not certify the coordinates. The two controllers can also make different plans. Historical agreement alone cannot establish which site is better.

Keep the price evidence. Do not turn a one-turn build hint into an irreversible placement. A stronger test would name the site earlier, check whether it replaces a productive tile and measure the use of the last specialty slot. It would need separate host receipts for the foundation and the resumed build.
