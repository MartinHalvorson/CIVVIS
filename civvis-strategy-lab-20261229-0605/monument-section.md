### Why a Monument test gave two different answers

Herson recommends an early Monument for Culture. On 96 assisted Science maps, removing the Science queue preference cut wins from 54 to 42. On a later build removing it did nothing. [The other Monument rule](https://civvis.ai/github/pull/12310) now covers the same Science queue choice. A one-rule test cannot measure that choice while its other trigger is present.

At `e70964e73e` try all four combinations on two blocks of 300 assisted Science maps starting at 1868700000 and 1868800000. Leave the other 645 choices the same. With one or both triggers on, all game and rival rows agreed except for the tested genome and timing. In the seven recorded Science histories either trigger yielded the same 2,459 decisions as both. Removing both changed 201 frames across six games.

| Science trigger | Adaptive trigger | Wins in first block | Wins in second block | Total |
|---|---|---:|---:|---:|
| On | On | 162 | 148 | 310 |
| Off | On | 162 | 148 | 310 |
| On | Off | 162 | 148 | 310 |
| Off | Off | 141 | 151 | 292 |

Removing both cost 79 wins and gained 61 across the same 600 maps. The change was −3.00 ± 1.97 percentage points. The screen reported `sign-flip`. Culture fell by 1.59 ± 0.51 per turn at turn 60 and the number of completed civics fell by 0.72 ± 0.04. By turn 100 there were 0.45 ± 0.14 more technologies. Yet Culture defeats went from 68 to 85, Religious defeats from two to six and Science defeats from 220 to 217. There is a reason to keep the Culture priority. The two blocks disagree on how much it contributes to wins.
