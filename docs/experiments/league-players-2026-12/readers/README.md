# The readers

Each reads row files and prints what the marks asked for. They import each other, so run one from the folder that holds the row folders (`boosts/`, `conquest/`, ...) with this folder on the path:

    PYTHONPATH=READERS python3 READERS/last/read_won_war.py conquest/one.jsonl

`industrial_road.py`, `price_boosts.py`, `read_boosts.py` and `read_boost_turns.py` also read the rules (`data/`, `mods/`) of the repository this folder lies in, found from the file's own place: keep it at `docs/experiments/league-players-2026-12/readers`. They were first run against other checkouts of 2026-12-30. `read_boosts.py` and `read_boost_turns.py` use only `data/`, which is the same here. `industrial_road.py` also uses `mods/better-balanced-game/techs.json`, which changed after its first run, so it can print other numbers than the notes.

`industrial_road.py` opens `boosts/one.jsonl` by that name. The row files are not in the repository (`../batches.md`).
