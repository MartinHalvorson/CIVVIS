#!/bin/bash
# Series 5 and 6: ten-player free-for-alls in the real Civilization VI, one
# after another until told to halt. Five CIVVIS strategies at Prince against five
# computer players running RHAI, on Large Pangaea at Online speed by the CPL
# free-for-all's rules (docs/eval/2026-12-29-ten-player-field.md). RHAI plays at
# Emperor in Series 5 and at Prince, like CIVVIS, in Series 6 (docs/SERIES.md).
#
#   nohup tools/ops/series5.sh FIRST_GAME > ~/civvis-series5/series.log 2>&1 &
#   touch ~/civvis-series5/halt      # stop after the game being played
#
#   SERIES=6 LAST_GAME=3 nohup tools/ops/series5.sh 1 > ~/civvis-series6/series.log 2>&1 &
#
# LAST_GAME ends the series after that game. RIVAL_LEVEL is RHAI's difficulty; it
# comes from SERIES unless it is set.
#
# No game starts while the mod group Civ VI has selected switches on a mod that is
# not the game's own or this harness's: such a mod would be in the match (Series 5
# Game 9 was started again for six of them).
#
# Every game plays the newest `origin/main` at its start (AGENTS.md): decider,
# mod, `deploy/` lists and harness all come from one checkout of it. OVERLAY
# names a branch merged on top until main has it.
#
# Civ VI's top bar names the game: S6 G2 is Series 6 Game 2, where RHAI writes its
# own name (`civ6_hotseat.py --series 6 --game 2`).
#
# Every game is filmed (docs/SERIES.md) while the disk has FILM_ROOM_GB free. A
# filmed game shows each CIVVIS turn and takes about twice as long. Without the
# room the game is played all the same, and the log says so.
#
# `gap` in the series' folder holds the start of the next game while it exists, for
# another session that needs the installation between two games.
set -u
game=${1:?the number of the first game to play}
series=${SERIES:-5}
if ! [[ $series =~ ^[1-9][0-9]*$ && $game =~ ^[1-9][0-9]*$ ]]; then
    echo "Give the series and game as positive whole numbers." >&2
    exit 2
fi
case $series in
    5) level=DIFFICULTY_EMPEROR ;;
    6) level=DIFFICULTY_PRINCE ;;
    *) level='' ;;
esac
rival_level=${RIVAL_LEVEL:-${level:?RIVAL_LEVEL is needed for this series}}
last_game=${LAST_GAME:-0}   # 0: no last game
root=${CIVVIS_SERIES_HOME:-$HOME/civvis-series$series}
runtime=$root/runtime
runs=${CIVVIS_HOTSEAT_RUNS:-$HOME/civvis-civ6-runs/hotseat}
[[ $runs = /* ]] || runs=$runtime/$runs
film_room=${FILM_ROOM_GB:-50}
overlay=${OVERLAY:-}
export CARGO_TARGET_DIR=$root/target
# The checkout's own list of live rules, never a list left on this computer
# (`~/.civvis-live-force-on` comes first otherwise): an old one names rules the
# newest engine no longer has, and the engine then plays none of the list.
export CIVVIS_WITH_FILE=$runtime/deploy/live-force-on.txt
mkdir -p "$root"

say() { echo "$(date -u +%FT%TZ) game $game: $*"; }

newest_main() {
    git -C "$runtime" fetch -q origin main ${overlay:+"$overlay"} || return 1
    git -C "$runtime" checkout -q --force --detach origin/main || return 1
    if [ -n "$overlay" ] && ! git -C "$runtime" merge -q --no-edit "origin/$overlay" > /dev/null 2>&1; then
        git -C "$runtime" merge --abort
        say "$overlay no longer merges with main"
        return 1
    fi
    # `games` builds in a third of `release`'s time and plays the same moves.
    (cd "$runtime" && cargo build --profile games --locked --bin civvis_orders) \
        > "$root/build.log" 2>&1
}

free_seat() {
    [ ! -e "$root/gap" ] && ! pgrep -xq Civ6_Exe &&
        (cd "$runtime" && python3 tools/civ6_control/gamelock.py --status | grep -q '^free')
}

# The mods Civ VI would add to the match by itself, one per line; nothing when
# only its own and this harness's are on. No index yet: nothing to read.
extra_mods() {
    (cd "$runtime/tools" && python3 - <<'PY'
import sqlite3
import civ6_env
index = civ6_env.user_dir() / "Mods.sqlite"
if index.is_file():
    with sqlite3.connect(f"file:{index}?mode=ro", uri=True) as con:
        rows = con.execute(
            "SELECT f.Path FROM ModGroupItems i JOIN ModGroups g USING (ModGroupRowId)"
            " JOIN Mods m USING (ModRowId) JOIN ScannedFiles f USING (ScannedFileRowId)"
            " WHERE g.Selected = 1 AND COALESCE(i.Disabled, 0) = 0").fetchall()
    for (path,) in rows:
        parts = path.replace("\\", "/").split("/")
        if ("workshop" in parts or "Mods" in parts) and not parts[-2].startswith("Civvis"):
            print("/".join(parts[-2:]))
PY
    )
}

# What the run directory says of its game: the summary's `result`, or nothing.
result_of() {
    python3 - "$runs/$1/summary.json" <<'PY'
import json, sys
try:
    result = json.load(open(sys.argv[1])).get("result")
except (OSError, ValueError):
    result = None
print(json.dumps(result) if result else "")
PY
}

# The newest save the mod made of a run (`<tag>-T<turn>`, every 10 turns).
newest_save() {
    (cd "$runtime/tools" && python3 - "$1" <<'PY'
import sys
import civ6_hotseat as hotseat
saves = [p for p in hotseat.hotseat_saves() if p.stem.startswith(sys.argv[1] + "-T")]
print(max(saves, key=lambda p: p.stat().st_mtime) if saves else "")
PY
    )
}

# The newest RHAI release the harness knows (docs/SERIES.md).
newest_rival() {
    (cd "$runtime/tools" && python3 -c '
from civ6_control import rival_mods
releases = [n for n in rival_mods.REGISTRY if n.startswith("rhai-5-") and n[7:].isdigit()]
print(max(releases, key=lambda n: int(n[7:])))')
}

play() {  # the harness on the game TAG, with whatever the caller adds
    local tag=$1 film=() watch=() why
    shift
    # A continuation gets a new folder but keeps both numbers. The visible
    # server reads this file beside table.json before showing the first turn.
    if ! { mkdir -p "$runs" && mkdir "$runs/$tag" &&
        printf '{"tag":"%s","label":"Series %s Game %s"}\n' "$tag" "$series" "$game" > "$runs/$tag/series-label.json"; }; then
        say "could not create a new run and turn label for $tag"
        exit 2
    fi
    if why=$(cd "$runtime" && python3 tools/recording/film_table.py --check --room-gb "$film_room" 2>&1); then
        film=(python3 tools/recording/film_table.py "$tag" --room-gb "$film_room" --)
        watch=(--watch 0.5)
    else
        say "$tag is not filmed: ${why##*film: }"
    fi
    (cd "$runtime" && caffeinate -dims ${film[@]+"${film[@]}"} python3 -u tools/civ6_hotseat.py \
        --orders-bin "$CARGO_TARGET_DIR/games/civvis_orders" --genome live \
        --fast-turns --no-notify ${watch[@]+"${watch[@]}"} --tag "$tag" \
        --series "$series" --game "$game" "$@") >> "$root/game-$game.log" 2>&1
}

failures=0
while [ ! -e "$root/halt" ] && { [ "$last_game" -eq 0 ] || [ "$game" -le "$last_game" ]; }; do
    # The seat first, then the build: a build made before a wait can be old.
    if ! free_seat; then
        sleep 15
        continue
    fi
    if ! newest_main; then
        say "could not build the newest main; trying again in 5 minutes"
        sleep 300
        continue
    fi
    if ! extra=$(extra_mods) || [ -n "$extra" ]; then
        say "not started: Civ VI's selected mod group could not be read, or switches on ${extra//$'\n'/, }"
        sleep 300
        continue
    fi
    free_seat || continue
    tag=rhai5-ffa-$(date -u +%Y%m%dT%H%M%SZ)
    agents=$(python3 -c 'import random; a = "jack moonshot siege holy tourist".split(); random.shuffle(a); print(",".join(a))')
    rival=${RIVAL:-$(newest_rival)}
    say "$tag, RHAI at $rival_level, on main $(git -C "$runtime" rev-parse --short origin/main), $rival, agents $agents"
    play "$tag" --civvis-seats 5 --players 10 --randomize-seats --free-for-all \
        --map Pangaea.lua --map-size MAPSIZE_LARGE --speed GAMESPEED_ONLINE \
        --difficulty DIFFICULTY_PRINCE --rival-difficulty "$rival_level" \
        --victories-off VICTORY_DIPLOMATIC --rival-mods "$rival" --league ffa \
        --agents "$agents" --leader random
    code=$?
    # A game Civ VI dropped goes on from its newest save, on the same build.
    last=$tag
    for part in 1 2 3 4 5 6; do
        [ -n "$(result_of "$last")" ] && break
        save=$(newest_save "$last")
        [ -z "$save" ] || [ -e "$root/halt-now" ] && break
        say "ended without a result (exit $code); going on from $(basename "$save")"
        until free_seat; do sleep 15; done
        last=$tag-cont$part
        play "$last" --resume "$save"
        code=$?
    done
    result=$(result_of "$last")
    if [ -n "$result" ]; then
        say "over: $result"
        echo "$game $tag $last $result" >> "$root/results.txt"
        game=$((game + 1))
        failures=0
    else
        failures=$((failures + 1))
        say "$tag gave no result (exit $code), $failures in a row"
        sleep $((failures > 5 ? 1800 : 60 * failures))
    fi
done
if [ -e "$root/halt" ]; then say "halted before this game"; else say "not played: game $last_game was the last"; fi
