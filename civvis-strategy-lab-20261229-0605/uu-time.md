### How much work the Archer check adds

The same two versions gave identical decisions on the 5,129 frames through turn 60 in the 40 recent histories where the civilization trains an ordinary Archer. The first timed replay of the eight targeted openings reversed the original order of the two controllers. Every recorded decision from each version reproduced. The first game alone gave +82.05 in elapsed log percent with +2.75 in CPU and +0.45 in instructions. Repeat those eight histories twice, swapping which version runs first. Average the two extra log changes within each history and keep the original result separate.

| Sample | Instructions | Cycles | CPU | Elapsed |
|---|---:|---:|---:|---:|
| Ordinary, 40 | −0.071 ± 0.011 | −0.405 ± 0.616 | −0.125 ± 0.511 | −0.395 ± 0.841 |
| Maya and Nubia, 8 | +0.251 ± 0.117 | +2.420 ± 1.598 | +0.733 ± 0.843 | +12.295 ± 10.011 |
| Maya and Nubia, 8 repeated | +0.275 ± 0.104 | +1.191 ± 1.144 | +0.476 ± 1.252 | −0.286 ± 1.226 |

All figures are mean log changes × 100 with one standard error over histories. Elapsed time can vary with other work on the machine. Counts include the work required by different orders in the targeted sample.
