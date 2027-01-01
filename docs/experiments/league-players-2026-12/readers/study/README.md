# The study of real games

These five read 160 real games and no simulated ones. Their inputs are not in this folder. They were kept in a private scratch folder; each script now looks beside itself.

| Script | Reads | Writes |
|---|---|---|
| `huts.py` | `games/TAG.gz` | `huts.json` |
| `bands.py` | `huts.json` | |
| `late.py` | `huts.json`, `games/TAG.gz` | `late.json` |
| `econ.py` | `rows.json`, `games/TAG.gz` | `econ.json` |
| `cur.py` | `rows.json`, `games/TAG.gz` | |

The games come from this repository's `ledger` branch at `d61d3dff5da3`: `games/TAG.gz` is `runs/TAG/events.jsonl.gz`, and `rows.json` is the last 160 rows of `results.jsonl` with six players, a map named Continents, 80 turns or more, a tag that starts with `civvis-` and a file of events.

`rows.json` was overwritten by mistake on 2026-12-31 and made again from that commit by the same rule. It names the same 160 games as the files in `games/` and as `econ.json`, which was written before.
