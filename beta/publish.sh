#!/usr/bin/env bash
#
# Assemble a published build of CIVVIS for civvis.ai.
#
# The output is one complete LANE of the site — the viewer at its root with
# the engine compiled to WebAssembly beside it, the landing page at /home, the
# pages of Charts/ under /charts (General, ELO Rankings, Tournaments, Win
# Analytics, Civ Analytics, Civ AI Interpretability, CIVVIS Performance and
# the rest) and the downloads page at /download — a
# plain directory of static files with no
# host-specific anything beyond the two Cloudflare Pages control files, which
# any other host simply ignores. Every link between the pages is
# lane-relative, so the same tree serves unchanged at the site root (the
# stable lane) and under /test (the head lane); the deploy workflow builds one
# lane per revision and stacks them.
#
# A LANE IS ONE REVISION'S SITE AND NOTHING ELSE. Everything a visitor is
# served comes from the revision the lane names: the engine, the viewer, its
# scripts (shim.js and worker.js among them), every page, the script that
# fills a page's figures and the data that script reads. The site is therefore
# two whole sets, one of the promoted revision at / and one of main at /test,
# and nothing reaches / except by a promotion. A page the revision does not
# have is a page the lane does not have. This script, which is the invoking
# tree's, only assembles; the two things it adds that are not the lane's are
# the serving shell (_worker.js and 404.html, one per deployment) and the run
# ledger, the games as played by the time of the build.
#
#   ./beta/publish.sh                  build from the working tree
#   ./beta/publish.sh --commit <ref>   build from a pinned revision
#   ./beta/publish.sh --symbols-out <dir>   retain a separate profiling sidecar
#   ./beta/publish.sh --commit <ref> --engine-cache <dir>
#                                      build that revision's engine once: take
#                                      it from <dir> when this build was made
#                                      before, and keep it there when not
#   ./beta/publish.sh --engine-profile <file>
#                                      compile the engine from a record of
#                                      games, when <file> is one that this
#                                      compiler made (tools/engine_profile.py)
#   ./beta/publish.sh --commit <ref> --make-engine-profile <file>
#                                      make that record, and no lane
#
# Nothing in `web/` or `src/` is edited. The viewer is *copied* and the copy is
# adjusted for living in a lane; if any of those adjustments stops matching,
# this script fails rather than publishing a page with dead links.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$repo_root/beta/dist"
commit_ref=""
symbols_out=""
engine_cache=""
engine_profile=""
profile_out=""

while [ $# -gt 0 ]; do
  case "$1" in
    --commit) commit_ref="${2:?--commit needs a revision}"; shift 2 ;;
    --out) out="${2:?--out needs a directory}"; shift 2 ;;
    --symbols-out) symbols_out="${2:?--symbols-out needs a directory}"; shift 2 ;;
    --engine-cache) engine_cache="${2:?--engine-cache needs a directory}"; shift 2 ;;
    --engine-profile) engine_profile="${2:?--engine-profile needs a file}"; shift 2 ;;
    --make-engine-profile) profile_out="${2:?--make-engine-profile needs a file}"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

command -v cargo >/dev/null || { echo "cargo is not on PATH" >&2; exit 1; }
if [ -n "$symbols_out" ]; then
  command -v wasm-opt >/dev/null || { echo "function maps require wasm-opt" >&2; exit 1; }
  mkdir -p "$symbols_out"
  symbols_out="$(cd "$symbols_out" && pwd)"
fi
rustup target list --installed | grep -qx wasm32-unknown-unknown \
  || rustup target add wasm32-unknown-unknown

source_tree="$repo_root"
scratch="$(mktemp -d)"
engine_pid=""
clean_up() {
  # The engine's process group (below), when the script stops before it: a
  # compiler left behind runs on for minutes.
  if [ -n "$engine_pid" ]; then
    kill -- "-$engine_pid" 2>/dev/null || true
    wait "$engine_pid" 2>/dev/null || true
  fi
  [ ! -e "$scratch/src" ] || git -C "$repo_root" worktree remove --force "$scratch/src" >/dev/null 2>&1 || true
  rm -rf "$scratch"
}
trap clean_up EXIT
if [ -n "$commit_ref" ]; then
  # A published build names one revision and is built from exactly it, not
  # from whatever happened to be in the tree at the time.
  git -C "$repo_root" worktree add --detach "$scratch/src" "$commit_ref" >/dev/null
  source_tree="$scratch/src"
fi

commit="$(git -C "$source_tree" rev-parse HEAD)"
short="$(git -C "$source_tree" rev-parse --short HEAD)"
commit_time="$(git -C "$source_tree" show -s --format=%cI "$commit")"
built_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# The module is stamped with its revision and not with the hour. A deployment
# rebuilds the promoted lane from the same commit every time; with the hour
# inside it, two builds of one commit differed in five bytes of sixteen million
# and the module took a new content address on every deployment, so a
# returning visitor downloaded and compiled an engine they already had. The
# hour goes in build.json below, and shim.js hands it to the page from there.
#
# The engine is compiled from a copy in which every opt-in gene no browser
# seat can turn on reads as `false`, so the compiler drops its code. Of the
# registry's 1,061 genes civvis.ai seats about 250; the rest were a quarter of
# the module (measured 2026-11-18: 18.37 -> 13.95 MB, 3.97 -> 3.03 MB brotli,
# identical games, unchanged engine time). `tools/wasm_gene_prune.py` keeps any
# gene it cannot prove off, and on a source it cannot read it changes
# nothing. The copy is a scratch tree — `src/` here is never edited — and
# CIVVIS_PRUNE_GENES=0 builds the engine whole.
engine_tree="$source_tree"
if [ "${CIVVIS_PRUNE_GENES:-1}" != 0 ] && ! command -v rsync >/dev/null; then
  echo "   rsync is not installed; building the engine with every gene"
elif [ "${CIVVIS_PRUNE_GENES:-1}" != 0 ]; then
  if [ "$source_tree" = "$repo_root" ]; then
    # A pinned revision is already a throwaway worktree; the working tree is
    # copied, uncommitted edits included, with the build cache kept shared.
    engine_tree="$scratch/engine"
    mkdir -p "$engine_tree"
    rsync -a --exclude /target --exclude /.git --exclude /docs --exclude /beta/dist \
      "$source_tree/" "$engine_tree/"
    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo_root/target}"
  fi
  python3 "$repo_root/tools/wasm_gene_prune.py" "$engine_tree"
fi

# LLVM inlines a private function with one caller whatever its size (a
# fixed bonus of 15000 against an instruction cost of 5, so up to some 3,000
# instructions), and under LTO nearly every function of the crate is private.
# The engine's big routines came out as single functions of 50 to 330 KB of
# WebAssembly: the advanced AI's turn (`take_turn_inner`, 275 phases), the
# observer, map generation. A browser compiles each one whole when it gets
# hot. On a 4 GB laptop the largest took 13 s of a background core and held
# 213 MB of compiler memory, while the AI ran unoptimised (measured
# 2026-12-06 in Node's V8, docs/VIEWER_SMOOTHNESS.md, "The engine's biggest
# function").
#
# The bonus is a constant, not an option. Every other term of LLVM's inline
# cost is an option, so each is multiplied by the same factor here: the
# ordinary decisions (a call within so many instructions of the threshold)
# are the same, and the fixed bonus covers that factor less code. A phase
# called once stays a function of its own. `CIVVIS_WASM_INLINE_SCALE=1` is
# LLVM's own inliner. Only this wasm build; the native binary is built as
# before.
#
# 12, measured on one runner against 1 (2026-12-07, pull request #6790, play
# to turn 120 in Node): the largest function 331 -> 98 KB, the largest
# optimising compile 148 -> 28 MB, all optimising compiles 5.6 -> 2.9 s, peak
# memory 448 -> 347 MB, the first dozen turns about a quarter faster, the
# module 2% smaller under brotli, the same speed to turn 120 (+0.1%) and the
# same world hash.
inline_scale="${CIVVIS_WASM_INLINE_SCALE:-12}"
[[ "$inline_scale" =~ ^[1-9][0-9]?$ ]] \
  || { echo "CIVVIS_WASM_INLINE_SCALE must be a whole number from 1 to 99" >&2; exit 1; }

# What a record of games (below) adds to the build. No record, or another
# compiler's, is no reason not to publish. It was measured with the inline
# costs scaled and is only used with them.
guide_args=()
if [ -n "$engine_profile" ] && [ "$inline_scale" != 1 ]; then
  while IFS= read -r word; do guide_args+=("$word"); done \
    < <(python3 "$repo_root/tools/engine_profile.py" advice "$engine_profile")
fi

# LLVM's -O3 values: threshold, hint, cold callee, locally hot call site and
# cold call site.
inline_limits=(inline-threshold=250 inlinehint-threshold=325 inlinecold-threshold=45
  locally-hot-callsite-threshold=525 inline-cold-callsite-threshold=45)
# With a record the calls worth opening up are known, and the rest only make
# functions larger, which a browser compiles whole. Measured 2026-12-24
# together with the splitting in tools/engine_profile.py (GUIDED), and only
# with a record: docs/VIEWER_SMOOTHNESS.md, "Cold code kept out of hot
# functions". Twice the scale (24) made the engine 6% slower.
if [ "${#guide_args[@]}" -gt 0 ]; then
  inline_limits=(inline-threshold=30 inlinehint-threshold=75 inlinecold-threshold=5
    locally-hot-callsite-threshold=250 inline-cold-callsite-threshold=5)
fi
inline_args=()
if [ "$inline_scale" != 1 ]; then
  # The hot call site's limit (LLVM's is 3000) is read only with a record,
  # which has its own way of weighing a hot call: here it is an ordinary
  # call's. The last two are the cost of an instruction and of a call.
  for knob in "${inline_limits[@]}" hot-callsite-threshold=250 \
      inline-instr-cost=5 inline-call-penalty=25; do
    inline_args+=(-C "llvm-args=-${knob%%=*}=$(( ${knob#*=} * inline_scale ))")
  done
fi

engine_build=(cargo rustc --lib --target wasm32-unknown-unknown --release --crate-type cdylib)
# The flags go to every crate the engine is made of. After the command's `--`
# they would reach only the last one, and since 2026-12 the engine is five
# (docs/VIEWER_SMOOTHNESS.md, "The record covers every crate").
engine_flags() { local IFS=$'\x1f'; printf '%s' "$*"; }
export CARGO_ENCODED_RUSTFLAGS="$(engine_flags ${inline_args[@]+"${inline_args[@]}"})"

# Which code a game runs, and how often, from two games played in an engine
# that counts (tools/engine_profile.py). Told that, the compiler makes an
# engine that takes 7% less time and is 13% smaller, and it plays the same
# games. It is made every two hours, apart from any publish
# (engine-profile-auto-2h), of the tree and with the command below.
if [ -n "$profile_out" ]; then
  [ -n "$commit_ref" ] || { echo "--make-engine-profile needs --commit: it writes to the tree it compiles" >&2; exit 2; }
  python3 "$repo_root/tools/engine_profile.py" make --tree "$engine_tree" --out "$profile_out" -- "${engine_build[@]}"
  exit
fi
rm -rf "$out"
mkdir -p "$out"

# The engine is made beside the pages. Compiling it is one core's work for
# minutes and shrinking it half a minute more, and no page reads it, so until
# 2026-12-23 filling the pages was half a minute added to each lane with the
# machine idle before it. Everything from here to the `&` runs apart, its lines
# mixed with the pages' in the log, and what comes after the pages waits for
# it ("the engine is made" below). `set -m` gives it a process group of its
# own, so that a publish that stops can stop the compiler too.
set -m
{
echo "==> building the engine for wasm32 from $short (inline cost scale $inline_scale)"
raw_wasm="${CARGO_TARGET_DIR:-$engine_tree/target}/wasm32-unknown-unknown/release/civvis.wasm"
if [ -n "$engine_cache" ] && [ -n "$commit_ref" ]; then
  # A pinned revision's engine is the same file every time it is built (the
  # stamp is the revision and not the hour, above), and the promoted lane is
  # built from one revision for hours of half-hourly publishes. So it is
  # built once: tools/engine_cache.py runs the same command when no build of
  # exactly this (the revision, the pruned tree, the compiler, the command
  # and its environment) was kept, and names the kept engine when one was.
  # Only a pinned revision: a working tree is whatever is in it.
  mkdir -p "$engine_cache"
  raw_wasm="$(CIVVIS_COMMIT="$commit" CIVVIS_COMMIT_TIME="$commit_time" CIVVIS_BUILT_AT="" \
    python3 "$repo_root/tools/engine_cache.py" --tree "$engine_tree" --commit "$commit" \
      --cache "$(cd "$engine_cache" && pwd)" --built "$raw_wasm" \
      ${guide_args[@]+"${guide_args[@]/#/--advice=}"} -- "${engine_build[@]}")"
else
  (
    cd "$engine_tree"
    CARGO_ENCODED_RUSTFLAGS="$(engine_flags ${inline_args[@]+"${inline_args[@]}"} ${guide_args[@]+"${guide_args[@]}"})" \
      CIVVIS_COMMIT="$commit" CIVVIS_COMMIT_TIME="$commit_time" CIVVIS_BUILT_AT="" "${engine_build[@]}"
  )
fi
[ -f "$raw_wasm" ] || { echo "the wasm build produced nothing at $raw_wasm" >&2; exit 1; }

# Cache the post-processed engine bundle (wasm-opt + branch hints + brotli +
# gzip + functions.map) beside raw engine_cache so cache-hit publishes skip
# ~95-110s of deterministic post-processing and compression.
engine_post_dir=""
engine_post_hit=0
if [ -n "$engine_cache" ] && [ -n "$commit_ref" ]; then
  post_key="$(python3 "$repo_root/tools/engine_cache.py" --post-key "$raw_wasm" 2>/dev/null || true)"
  if [ -n "$post_key" ]; then
    engine_post_dir="$(cd "$engine_cache" && pwd)/post-$post_key"
    printf '%s\n' "$engine_post_dir" > "$scratch/engine-post-dir"
    if [ -f "$engine_post_dir/civvis.wasm" ] \
        && { [ -z "$symbols_out" ] || [ -f "$engine_post_dir/functions.map" ] || ! command -v wasm-opt >/dev/null; }; then
      echo "==> reusing post-processed engine from cache (post-${post_key:0:12})"
      cp "$engine_post_dir/civvis.wasm" "$out/civvis.wasm"
      if [ -n "$symbols_out" ] && [ -f "$engine_post_dir/functions.map" ]; then
        cp "$engine_post_dir/functions.map" "$symbols_out/functions.map"
      fi
      engine_post_hit=1
      : > "$scratch/engine-post-hit"
    fi
  fi
fi

if [ "$engine_post_hit" = 0 ]; then
if command -v wasm-opt >/dev/null; then
  echo "==> shrinking the module"
  # -O3 keeps the optimiser aimed at speed: this module simulates whole games,
  # and -Oz costs more turn time than it saves bytes over the wire.
  # Measured 2026-11-18 at 241674c, three paired full games a side with
  # identical trace and save hashes: rustc `opt-level = "s"` shrank the module
  # 18.37 -> 12.50 MB (3.97 -> 3.05 MB brotli) and cost about 23% engine time
  # (median 94.7 s against 76.9 s a game). wasm-opt alone barely matters:
  # -O3, -Os and -Oz on the same input land within 0.5% of each other in
  # raw bytes, but raw bytes are not what a visitor downloads.
  #
  # `-ocimfs=0` keeps Binaryen from inlining functions that have one caller.
  # Measured 2026-11-27 (origin/main 4ebd4ad, rustc 1.99.1 + Binaryen 120 as
  # in CI): that inlining takes 1.2 MB off the raw module but adds ~3% to its
  # brotli, the copy every browser fetches; without it the engine is
  # 3,299,528 -> 3,223,763 bytes brotli (-2.3%), engine instructions
  # unchanged (-0.00/-0.06/+0.03% on seeds 7/11/23), CPU fully compiled
  # -3.4% and compile time -13%, every game identical (watched, played and
  # save/load answer hashes).
  #
  # `--low-memory-unused` lets a constant added to an address go into the load
  # or store itself. It holds of this module: its first 1,024 bytes are the far
  # end of the stack, a megabyte deep. Without it Binaryen must allow for an
  # address that wraps round to them.
  #
  # Nearly twenty thousand places in the engine call for the message of a crash
  # that no game comes to. They stop it without one: less for a browser to
  # compile, 3% of the engine's work to turn 15 and half a percent of a whole
  # game's, and 1.6% less to download, the same games (tools/engine_checks.mjs).
  # It goes first: wasm-opt is what puts the stop in place of each call.
  # --- the engine's checks: tools/test_engine_checks.py runs from here ---
  to_shrink="$raw_wasm"
  if [ "${CIVVIS_ENGINE_CHECKS:-1}" = 0 ]; then
    echo "   CIVVIS_ENGINE_CHECKS=0: the engine's own checks keep their messages"
  elif ! command -v node >/dev/null; then
    echo "   node is not installed; the engine's own checks keep their messages"
  elif node "$repo_root/tools/engine_checks.mjs" "$raw_wasm" "$scratch/checks.wasm"; then
    to_shrink="$scratch/checks.wasm"
  else
    echo "::warning::the engine's own checks could not be found; it is published with a message for each and is 1.6% larger (tools/engine_checks.mjs)"
  fi
  # --- to here ---
  shrink=(wasm-opt -O3 -ocimfs=0 --low-memory-unused "$to_shrink")
  if [ -n "$symbols_out" ]; then
    # The printing pass leaves the optimized module byte-for-byte unchanged.
    # Its indexes name the final functions, after inlining and reordering.
    "${shrink[@]}" --symbolmap -o "$out/civvis.wasm" > "$symbols_out/functions.map"
  else
    "${shrink[@]}" -o "$out/civvis.wasm"
  fi
else
  echo "==> wasm-opt is not installed; publishing the unshrunk module" >&2
  cp "$raw_wasm" "$out/civvis.wasm"
fi

# Which of its branches a game hardly ever takes, for the browser's own
# compiler: 5 to 6% less engine time in Chrome and Safari, the same games
# (tools/engine_hints.mjs). They are places in the finished file, so nothing
# may rewrite the module after this. An engine without them is as good a one,
# only slower, and is published.
# --- the rare branches: tools/test_engine_hints.py runs from here ---
if [ "${CIVVIS_ENGINE_HINTS:-1}" = 0 ]; then
  echo "   CIVVIS_ENGINE_HINTS=0: the engine does not say which branches are rare"
elif ! command -v node >/dev/null; then
  echo "   node is not installed; the engine does not say which branches are rare"
else
  echo "==> counting which branches a game hardly ever takes"
  if node "$repo_root/tools/engine_hints.mjs" "$out/civvis.wasm" "$scratch/hinted.wasm"; then
    mv "$scratch/hinted.wasm" "$out/civvis.wasm"
  else
    echo "::warning::the engine's rare branches could not be counted; it is published without them and takes a browser some 5% longer (tools/engine_hints.mjs)"
  fi
fi
# --- to here ---
fi
if [ -n "$symbols_out" ]; then
  # Of the module as it is published: what it records is its sha256.
  python3 "$repo_root/tools/site_wasm_symbols.py" \
    "$out/civvis.wasm" "$symbols_out/functions.map" "$commit"
fi

# The engine's largest functions, named when the function map was kept. A
# browser optimises each hot one whole (see the inline cost scale above), so
# one that outgrows the limit is a warning on the build that made it.
echo "==> the engine's largest functions"
# 100: the largest was 98 KB when the inline costs were scaled (2026-12-07) and
# is 69 KB now. At 160, a caller that had swallowed another function went out
# unmentioned at 134 KB (2026-12-31), and a browser held 106 MB to optimise it.
size_max_kb="${CIVVIS_WASM_FUNCTION_MAX_KB:-100}"
size_args=(--top 5 --max-kb "$size_max_kb")
if [ -n "$symbols_out" ] && [ -f "$symbols_out/functions.map" ]; then
  size_args+=(--map "$symbols_out/functions.map")
fi
# It exits 3 for a function over the limit; anything else it says is about
# the report itself and is no verdict on the engine.
size_tool="$repo_root/tools/wasm_function_sizes.py"
if [ -f "$size_tool" ]; then
  size_status=0
  python3 "$size_tool" "$out/civvis.wasm" "${size_args[@]}" || size_status=$?
  if [ "$size_status" = 3 ]; then
    echo "::warning::the engine has a function over ${size_max_kb} KB: a slow computer's browser holds over 100 MB to optimise it (docs/VIEWER_SMOOTHNESS.md, \"The engine's biggest function\")"
  elif [ "$size_status" != 0 ]; then
    echo "(the size report could not read the engine: exit $size_status)"
  fi
fi

} &
engine_pid=$!
set +m

echo "==> assembling the pages"
# The viewer's two scripts of its own are the lane's like the rest of it: the
# shim speaks to the engine built above, so it has to be that revision's.
for script in shim.js worker.js; do
  [ -f "$source_tree/beta/$script" ] \
    || { echo "$short has no beta/$script; it cannot be published as a lane" >&2; exit 1; }
done
cp "$source_tree/beta/shim.js" "$source_tree/beta/worker.js" "$out/"
cp -R "$source_tree/web/assets" "$out/assets"
# Every page of the site exists once per lane, built from the lane's own
# revision and from nothing else: the promoted stable lane shows the promoted
# pages, and /test shows head's. A pinned revision that predates one of the
# pages does not have that page. (Until 2026-11-22 it was given head's copy,
# and a page nobody had promoted answered on the front page: the AI
# Interpretability page did, the day it was written.) `pages` is the list of
# what this lane carries, written into build.json for the checks to hold the
# bundle to.
landing_page="$source_tree/beta/landing.html"
landing_assets="$source_tree/beta/assets"
download_page="$source_tree/beta/download.html"
tournaments_page="$source_tree/beta/tournaments.html"
research_page="$source_tree/beta/research.html"
elo_page="$source_tree/beta/elo.html"
civs_page="$source_tree/beta/civs.html"
performance_page="$source_tree/beta/performance.html"
interpretability_page="$source_tree/beta/interpretability.html"
insights_page="$source_tree/beta/insights.html"
random_page="$source_tree/beta/random.html"
chronology_page="$source_tree/beta/chronology.html"
general_page="$source_tree/beta/general.html"
battle_page="$source_tree/beta/battle.html"
pages=()
without=()

# Where a page is served is the lane's own revision's to say, like the page
# itself: `address <page> <the address it had before pages said theirs>`.
#
# Since 2026-11-23 an address follows the page's name in the site list
# (operator: "clean up the URL please. standardized. please remove research
# from the url"): Win Analytics is at charts/win-analytics where it was at
# research, and Auto-Tourneys at auto-tourneys where it was at tournaments.
# On 2026-11-24 Auto-Tourneys took its first name back, Tournaments, and with
# it its first address (operator: "change auto-outnrye to Tournaments.
# Auto-tourney suggests some self imrpvoing tourney thing"). On 2026-11-25 it
# was named Experiments and went to experiments (operator: "rename
# tournaments to experiments"), and on 2026-11-26 it took the name
# Tournaments and the address tournaments back (operator: "change
# experiments back to tournaments"). The page's file and its record keep the
# names they were written under (beta/tournaments.html, data/tournaments.json).
# Every link inside a page is relative, so a page works at one depth only,
# and this script, which is the invoking tree's, lays out both lanes. A page
# of a pinned revision placed at main's address would be a page of dead
# links. So each page states its own address, in its `<link rel="canonical">`,
# and is put there; a page from before pages said so keeps the address it
# was written for.
address() {
  local page="$1" former="$2" stated=""
  if [ -f "$page" ]; then
    stated="$(grep -o -m 1 '<link rel="canonical" href="https://civvis\.ai/[a-z][a-z0-9/-]*/">' "$page" || true)"
  fi
  if [ -z "$stated" ]; then
    printf '%s' "$former"
    return 0
  fi
  stated="${stated#*civvis.ai/}"
  stated="${stated%/\">}"
  # One name, or a folder and a name: what `_worker.js` reads as a page.
  if ! [[ "$stated" =~ ^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)?$ ]]; then
    echo "${page#"$source_tree"/} states the address '$stated', which is not a page address" >&2
    exit 1
  fi
  printf '%s' "$stated"
}
home_at="$(address "$landing_page" home)"
tournaments_at="$(address "$tournaments_page" tournaments)"
research_at="$(address "$research_page" research)"
elo_at="$(address "$elo_page" elo)"
civs_at="$(address "$civs_page" civs)"
performance_at="$(address "$performance_page" performance)"
interpretability_at="$(address "$interpretability_page" interpretability)"
# AI Insights was written after pages stated their addresses, so it has no
# former one: a revision without the page has no page to place.
insights_at="$(address "$insights_page" charts/ai-insights)"
# Unreviewed Gen AI Charts likewise: written on 2026-11-26, with its address stated.
random_at="$(address "$random_page" charts/unreviewed-gen-ai-charts)"
# Project Chronology likewise: written on 2026-11-28, with its address stated.
chronology_at="$(address "$chronology_page" charts/project-chronology)"
# General likewise: written on 2026-12-11, with its address stated.
general_at="$(address "$general_page" charts/general)"
# Battle CIVVIS AI in Civ 6 likewise: written on 2026-12-03, with its address stated.
battle_at="$(address "$battle_page" battle-civvis-ai-in-civ-6)"
download_at="$(address "$download_page" download)"

# A lane built from some other revision than the invoking tree's is pinned:
# the stable lane, on every deployment.
pinned_elsewhere=0
if [ "$commit" != "$(git -C "$repo_root" rev-parse HEAD)" ]; then pinned_elsewhere=1; fi

# Fill a page's figures with the lane's own script, read against the lane's
# own tree: `fill <script in beta/> <page>`. The page, the script that fills
# it and the snapshots under data/ are one revision's, so the record always
# has the shape the page reads. Until 2026-11-22 the script and most of the
# data were head's in both lanes, which moved the front page's figures with
# every merge and handed a promoted page a record written for a later one.
#
# What still moves between two builds of one revision is the run ledger
# (`results.jsonl` on the `ledger` branch): the games played are not a
# property of any revision, so each lane counts them as of the build, by its
# own script.
#
# A script that fails stops the publish when it is the invoking tree's own,
# because that is a fault main can mend. A pinned revision's script cannot be
# mended, only promoted past, and the ledger it reads goes on being written
# after it: a failure there costs its page the figures (the slot stays
# `null`, which every page reads as "no record"), never the deployment,
# which would hold /test back too.
fill_cache="$scratch/fill-cache"
mkdir -p "$fill_cache"

fill_queue="$scratch/fill-queue"
mkdir -p "$fill_queue"
fill_pages=()

fill_run_one() {
  local script="$source_tree/beta/$1" page="$2"
  if [ ! -f "$script" ]; then
    echo "   $short has no beta/$1; ${page#"$out"/} keeps the slot it came with"
    return 0
  fi
  if [ "$pinned_elsewhere" = 1 ]; then
    CIVVIS_FILL_CACHE="$fill_cache" python3 "$script" "$source_tree" "$page" \
      || echo "::warning::$short: beta/$1 failed on ${page#"$out"/}; the page is published without its figures"
  else
    CIVVIS_FILL_CACHE="$fill_cache" python3 "$script" "$source_tree" "$page"
  fi
}

# Enqueue `(script, page)` per target page so all independent pages can run
# concurrently in two cache-warming waves after page setup finishes.
fill() {
  local script="$1" page="$2" key
  key="$(printf '%s' "${page#"$out"/}" | tr '/' '_')"
  if [ ! -f "$fill_queue/$key" ]; then
    fill_pages+=("$key")
  fi
  printf '%s\t%s\n' "$script" "$page" >> "$fill_queue/$key"
}

run_page_queue() {
  local key="$1" script page
  while IFS=$'\t' read -r script page; do
    [ -n "$script" ] || continue
    fill_run_one "$script" "$page" || return 1
  done < "$fill_queue/$key"
}

run_queued_fills() {
  local wave1=() wave2=() key pid pids=()
  # Wave 1 warms shared fill_cache records with disjoint scripts (home,
  # interpretability, civ-analytics, win-analytics/research, performance);
  # Wave 2 runs all remaining pages concurrently against the warm cache.
  local warm_keys=(
    "$(printf '%s' "${home_at}/index.html" | tr '/' '_')"
    "$(printf '%s' "${interpretability_at}/index.html" | tr '/' '_')"
    "$(printf '%s' "${civs_at}/index.html" | tr '/' '_')"
    "$(printf '%s' "${research_at}/index.html" | tr '/' '_')"
    "$(printf '%s' "${performance_at}/index.html" | tr '/' '_')"
  )
  for key in "${fill_pages[@]+${fill_pages[@]}}"; do
    local is_warm=0 wk
    for wk in "${warm_keys[@]}"; do
      if [ "$key" = "$wk" ]; then is_warm=1; break; fi
    done
    if [ "$is_warm" = 1 ]; then wave1+=("$key"); else wave2+=("$key"); fi
  done
  for key in "${wave1[@]+${wave1[@]}}"; do
    run_page_queue "$key" &
    pids+=($!)
  done
  for pid in "${pids[@]+${pids[@]}}"; do
    wait "$pid" || return 1
  done
  pids=()
  for key in "${wave2[@]+${wave2[@]}}"; do
    run_page_queue "$key" &
    pids+=($!)
  done
  for pid in "${pids[@]+${pids[@]}}"; do
    wait "$pid" || return 1
  done
}

if [ -f "$landing_page" ]; then
  mkdir -p "$out/$home_at"
  cp "$landing_page" "$out/$home_at/index.html"
  fill home_rankings.py "$out/$home_at/index.html"
  fill elo_page.py "$out/$home_at/index.html"
  fill general_page.py "$out/$home_at/index.html"
  pages+=("$home_at")
else
  without+=(home)
fi
if [ -f "$general_page" ]; then
  mkdir -p "$out/$general_at"
  cp "$general_page" "$out/$general_at/index.html"
  fill general_page.py "$out/$general_at/index.html"
  pages+=("$general_at")
else
  without+=(general)
fi
if [ -f "$tournaments_page" ]; then
  mkdir -p "$out/$tournaments_at"
  cp "$tournaments_page" "$out/$tournaments_at/index.html"
  fill tournaments_page.py "$out/$tournaments_at/index.html"
  fill elo_page.py "$out/$tournaments_at/index.html"
  fill self_play_page.py "$out/$tournaments_at/index.html"
  fill home_rankings.py "$out/$tournaments_at/index.html"
  pages+=("$tournaments_at")
else
  without+=(tournaments)
fi
if [ -f "$insights_page" ]; then
  mkdir -p "$out/$insights_at"
  cp "$insights_page" "$out/$insights_at/index.html"
  fill insights_page.py "$out/$insights_at/index.html"
  pages+=("$insights_at")
else
  without+=(ai-insights)
fi
if [ -f "$interpretability_page" ]; then
  mkdir -p "$out/$interpretability_at"
  cp "$interpretability_page" "$out/$interpretability_at/index.html"
  fill interpretability_page.py "$out/$interpretability_at/index.html"
  pages+=("$interpretability_at")
else
  without+=(interpretability)
fi
if [ -f "$civs_page" ]; then
  mkdir -p "$out/$civs_at"
  cp "$civs_page" "$out/$civs_at/index.html"
  fill civs_page.py "$out/$civs_at/index.html"
  pages+=("$civs_at")
else
  without+=(civ-analytics)
fi
if [ -f "$research_page" ]; then
  mkdir -p "$out/$research_at"
  cp "$research_page" "$out/$research_at/index.html"
  fill research_page.py "$out/$research_at/index.html"
  fill home_rankings.py "$out/$research_at/index.html"
  pages+=("$research_at")
else
  without+=(research)
fi
if [ -f "$elo_page" ]; then
  mkdir -p "$out/$elo_at"
  cp "$elo_page" "$out/$elo_at/index.html"
  fill elo_page.py "$out/$elo_at/index.html"
  pages+=("$elo_at")
else
  without+=(elo-rankings)
fi
if [ -f "$performance_page" ]; then
  mkdir -p "$out/$performance_at"
  cp "$performance_page" "$out/$performance_at/index.html"
  fill performance_page.py "$out/$performance_at/index.html"
  pages+=("$performance_at")
else
  without+=(performance)
fi
if [ -f "$random_page" ]; then
  mkdir -p "$out/$random_at"
  cp "$random_page" "$out/$random_at/index.html"
  for filler in insights_page.py civs_page.py research_page.py performance_page.py; do
    fill "$filler" "$out/$random_at/index.html"
  done
  pages+=("$random_at")
else
  without+=(unreviewed-gen-ai-charts)
fi
if [ -f "$chronology_page" ]; then
  mkdir -p "$out/$chronology_at"
  cp "$chronology_page" "$out/$chronology_at/index.html"
  fill chronology_page.py "$out/$chronology_at/index.html"
  pages+=("$chronology_at")
else
  without+=(project-chronology)
fi
run_queued_fills
# Battle CIVVIS AI in Civ 6: how to play the CIVVIS AI agents in your own
# copy of Civilization VI, set up step by step for Mac and Windows
# (operator 2026-12-03: "the online page should have instruction on how to
# help setup visually ... this will be our canonical setup instructions.
# github readme should reference the website version for setup"). Every
# page's site list links it. Nothing is filled in. A revision without the
# page is published without it, and its pages link the README instead.
if [ -f "$battle_page" ]; then
  mkdir -p "$out/$battle_at"
  cp "$battle_page" "$out/$battle_at/index.html"
  pages+=("$battle_at")
else
  without+=(battle-civvis-ai-in-civ-6)
fi
# Ship Home's local visual assets (the Firaxis Civ 6 and CIVVIS screenshots
# flanking `#games`, and photographs on older pinned revisions) beside `/home`.
if [ -f "$landing_page" ] && [ -d "$landing_assets" ]; then cp -R "$landing_assets" "$out/$home_at/assets"; fi
# `/download/` rather than `/download.html`: the page outlives any one release
# and gets linked around, so it should have the tidier address.
if [ -f "$download_page" ]; then
  mkdir -p "$out/$download_at"
  cp "$download_page" "$out/$download_at/index.html"
  pages+=("$download_at")
else
  without+=(download)
fi
# Wizard Chess is set aside and no lane carries it (operator 2026-11-24:
# "lets set aside wizard chess right now. please remove from civvis.ai"). It
# was published at /wizard-chess from 2026-11-23. The game stays in the tree
# (beta/chess.html, beta/chess/, docs/WIZARD_CHESS.md); nothing here copies it.
# Chaos Monkey likewise (operator 2026-11-26: "remove chaos monkey for now").
# It was published at /chaos-monkey on 2026-11-25. Its page is gone from the
# tree; the engine's dial, `civvis chaos-monkey`, tools/chaos_monkey.py and
# its record data/chaos_monkey.json stay, so putting it back is a revert.
if [ "${#without[@]}" -gt 0 ]; then
  echo "   $short does not have every page, and its lane is published without: ${without[*]}"
fi
# The pages are filled: the engine is made, or this waits until it is. What
# comes after reads it.
wait "$engine_pid" || { engine_pid=""; echo "the engine could not be made" >&2; exit 1; }
engine_pid=""

# The engine's brotli copy, started now and taken up with the others below.
# Nothing after this line changes the engine, and at the slowest setting it is
# one core's work for 47 s of the publish (2026-12-22), where every other file
# of the viewer together is a second or two. Started last, as it was until
# then, that was a wait at the end of each lane with the other cores idle.
# Now the viewer is assembled and the openings baked beside it. Written
# outside the lane until it is whole.
engine_post_dir=""
[ -f "$scratch/engine-post-dir" ] && engine_post_dir="$(cat "$scratch/engine-post-dir")"
engine_br_pid=""
if command -v brotli >/dev/null; then
  if [ -n "$engine_post_dir" ] && [ -f "$scratch/engine-post-hit" ] && [ -f "$engine_post_dir/civvis.wasm.br" ]; then
    cp "$engine_post_dir/civvis.wasm.br" "$scratch/civvis.wasm.br" > "$scratch/engine-br.log" 2>&1 &
    engine_br_pid=$!
  else
    brotli -q 11 --lgwin=24 -f -o "$scratch/civvis.wasm.br" "$out/civvis.wasm" > "$scratch/engine-br.log" 2>&1 &
    engine_br_pid=$!
  fi
fi
engine_gz_pid=""
if command -v gzip >/dev/null; then
  if [ -n "$engine_post_dir" ] && [ -f "$scratch/engine-post-hit" ] && [ -f "$engine_post_dir/civvis.wasm.gz" ]; then
    cp "$engine_post_dir/civvis.wasm.gz" "$scratch/civvis.wasm.gz" 2>"$scratch/engine-gz.log" &
    engine_gz_pid=$!
  else
    gzip -9 -n -c "$out/civvis.wasm" > "$scratch/civvis.wasm.gz" 2>"$scratch/engine-gz.log" &
    engine_gz_pid=$!
  fi
fi

# The gate travels *inside* the deployed directory. See beta/_worker.js for
# why this is not a `functions/` directory. These two are the serving shell
# and the one part of a deployment that is not a lane's: a deployment has a
# single request handler, which routes both lanes, so there cannot be one of
# it per lane. Always the invoking tree's copy, and the deploy workflow keeps
# only the root copy when it stacks two lanes.
# One substitution on the way: the handler forwards civvis.ai/github/... to
# the repository, and the repository's `owner/name` is read here rather than
# written in the tree (an owner is an account, and an account is a person's).
# A workflow knows it as GITHUB_REPOSITORY; a checkout knows it as its origin.
repository="${GITHUB_REPOSITORY:-}"
if [ -z "$repository" ]; then
  repository="$(git -C "$repo_root" config --get remote.origin.url 2>/dev/null \
    | sed -E 's#^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)##; s#(\.git)?/?$##' || true)"
fi
case "$repository" in
  */*)
    sed "s#__CIVVIS_REPOSITORY__#$repository#g" "$repo_root/beta/_worker.js" > "$out/_worker.js"
    sed "s#__CIVVIS_REPOSITORY__#$repository#g" "$repo_root/beta/_redirects" > "$out/_redirects"
    ;;
  *)
    # A scratch clone with no GitHub origin (the tests make them). The handler
    # answers 404 at /github while it still holds its placeholder.
    echo "   no GITHUB_REPOSITORY and no github origin: civvis.ai/github is left unanswered in this build" >&2
    cp "$repo_root/beta/_worker.js" "$out/_worker.js"
    ;;
esac
# Its very existence switches Pages from single-page-app fallback (unknown
# path -> the front page, 200) to honest 404s. See the comment inside it.
cp "$repo_root/beta/404.html" "$out/404.html"
# Which addresses run the handler at all. Every run counts against the free
# plan's 100,000 a day, and a file Pages sends by itself counts for nothing, so
# what a page left open or a crawler asks for without end is kept from the
# handler: each lane's build.json, the forwards to the repository
# (`_redirects`, written above) and what only scanners ask for. `_headers` says
# on those what the handler says on the rest.
cp "$repo_root/beta/_routes.json" "$out/_routes.json"
cp "$repo_root/beta/_headers" "$out/_headers"

# The viewer, copied and then made lane-relative. Each substitution is
# checked, because a silently unmatched one publishes a page whose strategic
# map sprites are simply missing.
python3 - "$source_tree/web/index.html" "$out/index.html" "$out/assets" ${pages[@]+"${pages[@]}"} <<'PY'
import re, sys, pathlib

source, target = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
assets = pathlib.Path(sys.argv[3])
# The addresses of the pages this lane carries, as its own revision states
# them (`address` above).
carried = sys.argv[4:]
page = source.read_text(encoding="utf-8")

# The viewer's scripts live beside the atlases in `assets/` (the renderer was a
# 1.35 MB inline block; splitting it out is what stopped `web/index.html`
# growing the pack by a megabyte per edit). Their copies arrived with the
# `cp -R web/assets` above, and they hold most of the root-absolute asset
# references now, so every rewrite below runs over the page and all of them.
#
# ⚠⚠ EVERY SCRIPT, NOT `app.js`. This named one file, and the day the renderer
# was carved further that became a silent deployment break: `app_palette.js`
# carries `"/assets/feature-atlas.png"` and two more like it, and a script this
# loop does not visit keeps them ROOT-absolute. Published in a lane served at
# /test they resolve to /assets/... on the site root, 404, and the terrain
# atlases simply do not load — "a sprite that silently does not load", exactly
# as the note below this one warns. `verify.py` would not have caught it
# either: it checks index.html for surviving `"/assets/` and nothing else.
#
# A revision from before the script moved out of the page (#1289) has no
# scripts here at all — its viewer is still inline in index.html — so the map
# is simply empty and every rewrite runs over the page alone. The stable lane
# is routinely pinned to such a revision.
scripts = {path: path.read_text(encoding="utf-8")
           for path in sorted(assets.glob("*.js"))}

# The page asks for its assets from the site root, which is where a desktop
# build serves them. Published in a lane they sit beside the page instead —
# and lane-relative is what lets the identical tree serve at / and at /test.
#
# The check is "none left afterwards", not "exactly N rewritten". An exact
# count fails the build every time somebody adds a sprite atlas — which is
# normal work, happens often, and has nothing to do with whether the rewrite
# is still correct. What actually matters is that no root-absolute reference
# survives into the published page, because each one is a sprite that silently
# does not load.
edits = [
    ('"/assets/', '"assets/'),
]
for needle, replacement in edits:
    if needle not in page and not any(needle in t for t in scripts.values()):
        raise SystemExit(
            f"the viewer no longer contains {needle!r}. web/index.html has changed "
            "shape; beta/publish.sh needs updating before this build can be published."
        )
    page = page.replace(needle, replacement)
    for path in scripts:
        scripts[path] = scripts[path].replace(needle, replacement)

# Links between the site's pages must stay inside the lane too: a test-lane
# viewer linking `/home` would silently drop the visitor back into prod.
# Tolerated as already absent (a revision may predate the link); the guard
# below is what is enforced.
#
# The addresses are the lane's own: a viewer links the pages of its own
# revision, which are where that revision says they are (`charts/win-analytics`
# on main, `research` in a revision from before 2026-11-23). The six names
# every page had before pages stated their addresses stay listed, for a
# revision whose viewer links a page its tree keeps somewhere this script does
# not look.
former = ["home", "research", "tournaments", "performance", "interpretability", "download"]
# A page set aside is carried by no lane, and a revision from the days it was
# on the site still links it from its viewer: Wizard Chess, at /wizard-chess
# from 2026-11-23 until it was set aside on 2026-11-24. That link is made
# lane-relative like every other, so it reaches the lane's own 404 until a
# promotion brings a viewer without it. Left as it was, it stopped every
# publish from the hour the page was set aside (#5793): the front page was
# pinned to such a revision, and the guard below stops a publish on any link
# to the site root. Nothing of the page is copied; this only names where an
# older viewer's link pointed. Chaos Monkey, at /chaos-monkey on 2026-11-25,
# was taken off the site on 2026-11-26 the same way.
set_aside = ["wizard-chess", "chaos-monkey"]
former += set_aside
for address in dict.fromkeys([*carried, *former]):
    needle, replacement = f'href="/{address}"', f'href="{address}/"'
    page = page.replace(needle, replacement)
    for path in scripts:
        scripts[path] = scripts[path].replace(needle, replacement)

all_script_text = "".join(scripts.values())
for stranded in ('"/assets/',):
    if stranded in page or stranded in all_script_text:
        raise SystemExit(f"{stranded!r} survived the rewrite; the published page would 404 on it")
leaked = sorted(set(re.findall(r'(?:href|src)="(/[^"]*)"', page + all_script_text)))
if leaked:
    raise SystemExit(
        f"the viewer still links the site root ({', '.join(leaked)}); "
        "a lane page must link relatively so /test stays /test"
    )

# The sprite atlases, republished as WebP: lossless unless named below.
#
# They are the heaviest thing here — heavier than the engine — and they grow
# every time somebody draws something. Lossless WebP is *pixel-identical* to
# the PNG it replaces, so this is purely a better container: measured at
# publication, 12.46 MB of atlas became 8.87 MB, and nothing on screen
# changed. It happens to the *copy*: `web/assets` stays PNG, which is what the
# desktop build serves and what anyone editing the art works on.
#
# Optional, because a machine cutting a build should not need a wheel
# installed to do it. Without Pillow the atlases publish as they are and the
# only cost is the budget at the end of this script.
#
# Before any of that, the copy keeps only what the viewer asks for. `web/assets`
# is copied whole, and art the viewer stopped drawing stays there for the
# desktop build: on 2026-11-18 the two feature atlases #4865 retired were still
# 1.7 MB of every deployment, fetched by nobody. A reference is any quoted
# `assets/...` or CSS `url(assets/...)` in the page or a script; the check
# after the WebP pass still fails a build whose viewer names a file it lacks.
referenced = set(re.findall(
    r"""(?:["'`]|url\(\s*)assets/([^"'`)?#\s]+)""", page + "".join(scripts.values())))
unreferenced = sorted(p for p in assets.iterdir() if p.is_file() and p.name not in referenced)
for stale in unreferenced:
    scripts.pop(stale, None)
    stale.unlink()
if unreferenced:
    print(f"   left out {len(unreferenced)} asset(s) the viewer never asks for: "
          + ", ".join(p.name for p in unreferenced))

# Lossy where nobody can see the loss: the hidden-map marginalia are ink
# engravings painted under a multiply blend at a fraction of their 256 px
# cells. At quality 80 they are 195 KB instead of 881 KB lossless (measured
# 2026-11-18), with no visible difference even at full cell size.
LOSSY_QUALITY = {"hidden-map-monsters.png": 80}
try:
    from PIL import Image
except ImportError:
    print("   Pillow is not installed; publishing the atlases as PNG")
else:
    before = after = 0
    for png in sorted(assets.glob("*.png")):
        webp = png.with_suffix(".webp")
        image = Image.open(png)
        image.load()
        if png.name in LOSSY_QUALITY:
            image.save(webp, "WEBP", quality=LOSSY_QUALITY[png.name], method=6)
        else:
            image.save(webp, "WEBP", lossless=True, quality=100, method=5)
        before += png.stat().st_size
        after += webp.stat().st_size
        png.unlink()
        page = page.replace(f'"assets/{png.name}"', f'"assets/{webp.name}"')
        for path in scripts:
            scripts[path] = scripts[path].replace(
                f'"assets/{png.name}"', f'"assets/{webp.name}"')
    if before:
        print(f"   atlases {before:,} -> {after:,} bytes as WebP")

# Every atlas the page asks for has to be one this build actually ships. This
# is what catches a rewrite that half-happened: a reference the loop above
# missed still names a `.png` that is no longer on disk. The script's copy is
# written back only now, after every rewrite above has run over it.
for path, text in scripts.items():
    path.write_text(text, encoding="utf-8")
wanted = set(re.findall(r'"assets/([^"]+)"', page + "".join(scripts.values())))
have = {p.name for p in assets.iterdir()} if assets.is_dir() else set()
missing = sorted(wanted - have)
if missing:
    raise SystemExit(f"the viewer asks for assets this build does not ship: {', '.join(missing)}")

# The shim goes first: its interception has to be installed before the
# page's own first script runs, and it starts the engine's thread, which asks
# for the engine.
#
# The page itself no longer asks for the engine. It did, with a preload at
# the top of the head, so that the request was made while the viewer was
# still parsing; from 2026-12-05 at low priority, since at the priority of the
# scripts a server that honours priorities sent the engine's megabytes with
# them or before them (measured that day through a 3 Mbit/s line,
# beta/slow_line.py, over HTTP/2, three runs of each: the world on screen
# 10.7 to 11.3 s after the page at high priority, 2.6 to 2.7 s at low). But a
# browser holds a low-priority request back until the scripts in the head
# are in, and by then the shim has run and the engine's thread has asked for
# itself: with the preload and without it, three first visits of each through
# the same line the same day, the world was drawn at 2.5 to 2.6 s and the
# engine answered at 11.1 to 11.2 s. And the preload asked for the whole
# engine on every visit, which a visit that makes this build's engine out of
# the one its browser holds (beta/engine_delta.mjs) must not do.
#
# A revision from before its shim could do that keeps the preload it was
# published with.
head = "<head>"
if page.count(head) != 1:
    raise SystemExit("the viewer does not have exactly one <head>")
shim_source = (target.parent / "shim.js").read_text(encoding="utf-8")
preload = "" if "const ENGINE_DELTAS = null;" in shim_source else (
    '\n<link rel="preload" href="civvis.wasm" as="fetch" '
    'type="application/wasm" crossorigin fetchpriority="low">')
# The shim is named to the server as well, ahead of everything. A server that
# sends a page's preloads before the page (Cloudflare's Early Hints, read
# from these links) was asked for the viewer's thirteen scripts 0.2 s before
# the browser had the first byte of the page and so of the shim's own tag,
# and at one priority it sends what was asked for first: the shim, 34 KB,
# arrived after all 470 KB of them. Nothing the shim starts could start until
# then, and it starts what a first visit waits for, the baked world's file
# and the engine. Measured 2026-12-06 through a 3 Mbit/s line
# (beta/slow_line.py), three first visits: the shim asked for at 0.33 to
# 0.42 s and in at 1.75 to 1.78 s, the world's file asked for at 1.76 to
# 1.78 s and the world drawn at 2.7 to 3.3 s. A link in the document does
# nothing for the browser, which meets the tag on the next line; it is there
# to be first in the list the server reads. cache_bust.py gives the link the
# tag's address, so the two are one request.
#
# civvis.ai itself no longer hands Cloudflare the list (`PAGE_LINK` in
# beta/_worker.js, 2026-12-06): the list it kept was the build before's on
# the first visit after every deploy. The links are read by the browser,
# with the page's first bytes, and by any other host that sends them ahead.
shim_named = '\n<link rel="preload" href="shim.js" as="script">'
# One script goes ahead of the shim: the one that asks for the page again when
# a script of it was lost on the way, the shim too. A revision from before it
# (the stable lane's, for a while) has the shim right after its <head>.
lost = re.search(r'<head>\n<script data-lost-script>.*?</script>', page, re.DOTALL)
top = lost.group(0) if lost else head
page = page.replace(top, top + shim_named + preload + '\n<script src="shim.js"></script>', 1)

# The viewer's own scripts are at the end of the page, after ~380 KB of style,
# so a browser learned of them only once the whole page had arrived (measured
# 2026-11-26: the page's first byte at 0.32 s, the scripts asked for at 0.50 s).
# A first visit's world is drawn from a baked opening before the engine
# arrives, so these scripts are what that first frame waits on; named in the
# head, they are asked for with the page's first bytes. cache_bust.py versions
# these links with the tags they stand for, so each is one request.
named = re.findall(r'<script src="(assets/[^"?#]+\.js)"></script>', page)
# One script more is the first frame's on the simulator's own pages
# (/debugger, /three-fronts and the rest): app_debugger.js, which the page's
# loader writes a tag for at the end (`data-lazy-script`) on those pages only,
# so that the front page never downloads it. A link here would ask for it on
# every page. The page is given its address instead (`civvis-script-ahead`),
# and its head script asks for it there on the pages that run it
# (`CIVVIS_DEBUGGER_AHEAD` in web/index.html, with what leaving it to the tag
# cost). cache_bust.py versions the address with the tag's, so the two are
# one request, and verify.py holds them to that. A page from before its head
# script read the address is given none.
lazy = re.findall(r'<script data-lazy-script="(assets/[^"?#]+\.js)">', page)
ahead = (
    f'\n<meta name="civvis-script-ahead" content="{lazy[0]}">'
    if len(lazy) == 1 and 'meta[name="civvis-script-ahead"]' in page else "")
if named:
    page = page.replace(
        '\n<script src="shim.js"></script>',
        '\n<script src="shim.js"></script>'
        + "".join(f'\n<link rel="preload" href="{src}" as="script">' for src in named)
        + ahead,
        1,
    )

target.write_text(page, encoding="utf-8")
print(f"   viewer written to {target} ({len(page):,} bytes)")
PY

# The viewer's scripts, without their comments and indentation. The source is
# written to be read — app.js was 2.0 MB, about half of it prose — and none
# of that reaches a browser usefully: measured 2026-11-18, stripping it took
# app.js from 471 KB to 261 KB brotli. Whitespace only: no identifier is
# renamed and no expression rewritten, so the scripts' shared top-level names
# and every string the page or a check reads survive unchanged.
#
# Optional like Pillow: a machine without Node publishes the scripts as
# written. The version is pinned so every build strips the same way.
ESBUILD="esbuild@0.24.0"
if [ "${CIVVIS_MINIFY:-1}" != "0" ] && command -v npx >/dev/null && compgen -G "$out/assets/*.js" >/dev/null; then
  minified="$(mktemp -d)"
  scripts_before=$(cat "$out"/assets/*.js | wc -c | tr -d ' ')
  npx --yes "$ESBUILD" "$out"/assets/*.js --minify-whitespace --charset=utf8 --minify-syntax \
    --minify-identifiers --legal-comments=none --log-level=warning --outdir="$minified"
  for script in "$out"/assets/*.js; do
    [ -s "$minified/$(basename "$script")" ] \
      || { echo "esbuild wrote nothing for $(basename "$script")" >&2; exit 1; }
    mv "$minified/$(basename "$script")" "$script"
  done
  rmdir "$minified"
  echo "   viewer scripts $(printf "%'d" "$scripts_before") -> $(printf "%'d" "$(cat "$out"/assets/*.js | wc -c | tr -d ' ')") bytes without comments"
else
  echo "   npx is not installed; publishing the viewer scripts as written"
fi

# The scripts the page names are compiled while they download. A browser
# compiles a script's functions one at a time, each on the page's own thread
# the first time it is called, and a visit's first world calls 1,250 of them:
# 38 ms of the freeze in which that world is drawn, four times that on a slow
# computer. This line, the first of a script, has Chrome (136 and on) compile
# all of them on another thread as the script comes in, 21 ms more there and
# 31 ms less here; other browsers read a comment. The longest freeze of a visit
# went from 781 to 710 ms with the processor held to a quarter, on first visits
# and return visits alike (docs/VIEWER_SMOOTHNESS.md). A script the page writes
# a tag for later (`data-lazy-script`) is left as it is: most visits never run
# it. After the minifier, which would take the line out with the comments, and
# before cache_bust.py reads what the files hold.
python3 - "$out" <<'PY'
import pathlib, re, sys

out = pathlib.Path(sys.argv[1])
HINT = "//# allFunctionsCalledOnLoad\n"
page = (out / "index.html").read_text(encoding="utf-8")
for name in dict.fromkeys(re.findall(r'<script src="(assets/[^"?#]+\.js)"></script>', page)):
    script = out / name
    text = script.read_text(encoding="utf-8")
    if not text.startswith(HINT):
        script.write_text(HINT + text, encoding="utf-8")
PY

# The landing and download pages are lane content too, so the same rule
# holds: every link between pages stays inside the lane. Head's sources are
# authored lane-relative already; these needles translate OLDER pinned
# revisions, whose pages linked the site by absolute path, and are therefore
# tolerated as absent. What is enforced is the guard: no root-absolute
# href/src, and no script-built root link, may survive into any lane page.
#
# And, since 2026-11-23, that a relative link lands on something. The pages
# are no longer all one directory deep (the pages of Charts/ sit under
# charts/), so a link written for the wrong depth (`../home/` on a page two
# deep) stays inside the lane and reaches nothing. Every plain relative
# href/src of a page is therefore resolved from the page's own address, and
# has to come out at the viewer, at a page the lane carries, or at a file the
# lane ships. A dead one stops the publish when the revision is the invoking
# tree's own, which main can mend; a pinned revision's is reported and
# published as it is, like its failing script.
python3 - "$out" "$pinned_elsewhere" "$home_at" "$download_at" ${pages[@]+"${pages[@]}"} <<'PY'
import posixpath, re, sys, pathlib

out = pathlib.Path(sys.argv[1])
pinned_elsewhere = sys.argv[2] == "1"
home_at, download_at = sys.argv[3], sys.argv[4]
# Every page the lane carries, by its address: the guard holds for each one,
# and a page added to a lane is covered the day it is added.
carried = sys.argv[5:]

translations = {
    home_at: [
        # the photographs, with whatever hand-written ?v= they carried
        ('src="/home/assets/', 'src="assets/'),
        # links into the viewer, one directory up
        ('href="/?', 'href="../?'),
        ('href="/"', 'href="../"'),
        # the same viewer links built by the page's own script
        ('"/?map=', '"../?map='),
        ('`/?map=', '`../?map='),
    ],
    download_at: [
        ('href="/test/"', 'href="../"'),  # the lane's own viewer
        ('href="/home"', 'href="../home/"'),
        ('href="/"', 'href="../"'),
    ],
    # Every other page was authored lane-relative from its first day, so
    # there is nothing to translate.
}

# A link this check can read: a plain relative address. One with a scheme
# (https:, data:, mailto:) leaves the site, and one a script puts together
# (quotes, `${...}`) is not an address until the script has run.
PLAIN = re.compile(r"[A-Za-z0-9._~/?#=&%+-]+")
# The simulator's own pages are the viewer at addresses of their own
# (beta/_worker.js, `SIMULATOR_PAGES`): no file stands at them, and the lane
# has them when its viewer reads which page it is off its address.
viewer = out / "index.html"
SIMULATOR = ({"debugger", "doctor-strange", "doctor-strange-debugger", "edge-of-tomorrow", "moneyball", "three-fronts", "at-worlds-end"}
             if viewer.is_file() and "CIVVIS_PAGE_MODE" in viewer.read_text(encoding="utf-8") else set())


def lands(address, link):
    target = link.split("#", 1)[0].split("?", 1)[0]
    if not target:
        return True  # the page itself, at an anchor or with a query
    where = posixpath.normpath(posixpath.join(address, target))
    if where == ".":
        return True  # the lane's root: the viewer
    if where == ".." or where.startswith("../"):
        return False  # out of the lane
    return where in carried or where in SIMULATOR or (out / where).is_file()


for address in carried:
    path = out / address / "index.html"
    named = f"{address}/index.html"
    text = path.read_text(encoding="utf-8")
    for needle, replacement in translations.get(address, []):
        text = text.replace(needle, replacement)
    leaked = sorted(set(re.findall(r'(?:href|src)="(/[^"]*)"', text)))
    if leaked:
        raise SystemExit(
            f"{named} still links the site root ({', '.join(leaked)}); "
            "a lane page must link relatively so /test stays /test"
        )
    if '"/?map=' in text or '`/?map=' in text:
        raise SystemExit(f"{named} still builds root-absolute viewer links in its script")
    dead = sorted(
        link for link in set(re.findall(r'(?:href|src)="([^"]*)"', text))
        if PLAIN.fullmatch(link) and not lands(address, link)
    )
    if dead:
        said = (f"{named} links {', '.join(dead)}, which this lane does not have "
                f"(a relative link is read from the page's own address, {address}/)")
        if not pinned_elsewhere:
            raise SystemExit(said)
        print(f"::warning::{said}")
    path.write_text(text, encoding="utf-8")
PY

# The first visit's world, made ahead of time. On a first visit the engine
# is most of what the page fetches and nothing could be drawn until it had
# arrived; `bake_openings.mjs` asks this lane's own engine now for the answers
# the first frame needs, for a bank of seeds drawn from this build, and
# writes the bank into shim.js, which draws a first visit's world from them
# while the engine downloads (measured 2026-11-27: the engine's ~3.2 MB was
# the whole wait before the first frame). Before cache_bust: the bank changes
# the shim's bytes, and so the address the page asks for it by. A failure
# here costs only the head start, so it warns rather than stopping the build.
#
# Where each world starts, and no turn of its play: from 2026-12-06 to
# 2026-12-09 the worlds' first thirty-two turns were recorded here too and
# shown in the engine's place while it came down, and the operator had that
# out ("we don't want a recording. we want the simulation to start
# immediately and be blazingly fast, but nothing from a precomputed
# recording"). Every turn a page shows is one its own engine played, and
# `verify.py` refuses a lane whose bank holds a recording.
if command -v node >/dev/null; then
  echo "==> baking the opening worlds"
  node "$repo_root/beta/bake_openings.mjs" "$out" "$commit" "${CIVVIS_OPENINGS:-8}" || {
    echo "::warning::the opening worlds could not be baked; a first visit waits for the engine"
    rm -rf "$out/assets/openings"
  }
else
  echo "   node is not installed; no baked openings (a first visit waits for the engine)"
fi

# A first visit's engine, in parts: its world plays once the first is in,
# two fifths of the download, and the others are fetched behind it
# (`engine_halves.mjs`, "worker.js", "an engine in parts"). The code an
# opening uses is counted on the worlds baked above, so this comes after
# them; it writes the parts' addresses into shim.js, so before cache_bust. The
# engine itself is left as it is, and a visit that holds one is sent no part.
# A failure costs only the head start: a first visit waits for all of it.
# `CIVVIS_ENGINE_HALVES=0` leaves the step out.
if [ "${CIVVIS_ENGINE_HALVES:-1}" != "0" ] && command -v node >/dev/null \
    && grep -q "const ENGINE_HALVES = null;" "$out/shim.js"; then
  echo "==> the engine in parts, for a first visit"
  cp "$out/shim.js" "$out/shim.js.before-halves"
  node "$repo_root/beta/engine_halves.mjs" "$out" "${commit_ref:+$engine_cache}" || {
    echo "::warning::the engine could not be had in parts; a first visit waits for all of it (beta/engine_halves.mjs)"
    rm -rf "$out/assets/engine-halves"
    cp "$out/shim.js.before-halves" "$out/shim.js"
  }
  rm -f "$out/shim.js.before-halves"
fi

# A returning visit's engine, as the difference from the one its browser
# holds. `engine_delta.mjs` learns the engines the site serves and has served
# from the site itself, writes what turns each into this lane's, and fills
# the table of them into shim.js (so before cache_bust, like the bank
# above). Measured 2026-12-23: 0.4 to 1.7 MB a difference against the
# engine's 4.0 MB, both in brotli. A failure here costs only that: the lane is published
# with no differences and every visit downloads the engine, as before.
# `CIVVIS_ENGINE_DELTAS=0` leaves the step out (a build with no network).
if [ "${CIVVIS_ENGINE_DELTAS:-1}" != "0" ] && command -v node >/dev/null \
    && grep -q "const ENGINE_DELTAS = null;" "$out/shim.js"; then
  echo "==> writing the engine's differences from the engines the site serves"
  cp "$out/shim.js" "$out/shim.js.before-deltas"
  node "$repo_root/beta/engine_delta.mjs" "$out" || {
    echo "::warning::the engine's differences could not be written; every visit downloads the whole engine"
    rm -rf "$out/assets/engine-deltas"
    cp "$out/shim.js.before-deltas" "$out/shim.js"
  }
  rm -f "$out/shim.js.before-deltas"
fi
# What engine_halves.mjs leaves for that step, where it was left out or failed.
rm -f "$out/assets/engine-halves/stretches" "$out/assets/engine-halves/later"

# Strip comments, whitespace and redundant syntax from shim.js, and fully
# minify worker.js right before cache_bust.py carries worker.js into shim.js
# and versions both. shim.js keeps its identifier names intact so cache_bust.py
# and verify.py can still locate WASM_URL, WORKER_URL, WORKER_SOURCE,
# OPENING_BANK and ENGINE_DELTAS; worker.js exposes no named symbols to either
# tool and rides inside shim.js as WORKER_SOURCE, so full minification shrinks
# both files directly on the render-blocking <head> path. Done after
# bake_openings.mjs and engine_delta.mjs so their source markers remain intact
# when they run.
if [ "${CIVVIS_MINIFY:-1}" != "0" ] && command -v npx >/dev/null; then
  shim_min="$(mktemp -d)"
  shim_before=$(cat "$out/shim.js" "$out/worker.js" | wc -c | tr -d ' ')
  npx --yes "$ESBUILD" "$out/shim.js" --minify-whitespace --minify-syntax --charset=utf8 \
    --legal-comments=none --log-level=warning --outdir="$shim_min"
  npx --yes "$ESBUILD" "$out/worker.js" --minify --charset=utf8 \
    --legal-comments=none --log-level=warning --outdir="$shim_min"
  for script in shim.js worker.js; do
    [ -s "$shim_min/$script" ] \
      || { echo "esbuild wrote nothing for $script" >&2; exit 1; }
    mv "$shim_min/$script" "$out/$script"
  done
  rmdir "$shim_min"
  echo "   shim + worker $(printf "%'d" "$shim_before") -> $(printf "%'d" "$(cat "$out/shim.js" "$out/worker.js" | wc -c | tr -d ' ')") bytes minified"
fi

# What a chat shows for a link to a page: its name, its words and a picture.
python3 "$repo_root/beta/link_preview.py" "$out"

# What a page says in its hovers, for a finger that holds or taps.
python3 "$repo_root/beta/touch_words.py" "$out"

# Browser caches cannot be purged by a deployment. Give every JS, WASM, and
# atlas dependency a URL derived from its actual bytes, so fresh HTML always
# asks for fresh content while unchanged files remain reusable across builds.
python3 "$repo_root/beta/cache_bust.py" "$out"

# Strip comments and redundant whitespace from every published HTML page
# (index.html and every static page under the lane), including inline <style>
# and inline JS <script> blocks. Runs after cache_bust.py so asset URLs are
# versioned first, and before brotli/download_bytes are measured.
if [ "${CIVVIS_MINIFY:-1}" != "0" ]; then
  python3 "$repo_root/beta/minify_html.py" "$out"
fi

# Every compressible file of the game page, and every page of the lane, at
# brotli's slowest setting. `_worker.js` serves the `.br` beside a file when the
# browser accepts it; Cloudflare's own on-the-fly compression favours speed
# and comes out about 30% larger on the engine. They are alternate encodings
# of files already counted, so the on-disk budget below does not count them.
#
# The pages were left out until 2026-12-23, because Cloudflare packed each
# again at its edge at quality 4, a quarter larger, whatever the Worker sent.
# The Worker now sends a page's copy with `no-transform`, which stops that
# (the note at `PAGE_COPY` in _worker.js), and only from a lane whose
# build.json says it has them: `page_copies`, set here. All eleven take two
# seconds of one core.
#
# The baked openings are a bank a visit takes one file of, so they are left
# out here and the largest is added to the count below; bake_openings.mjs
# has written their brotli copies itself. The engine's differences are left
# out too, and its parts: a visit takes one or the other in place of the
# engine, never beside it.
viewer_files() {
  { find "$out/civvis.wasm" "$out/index.html" "$out/shim.js" "$out/worker.js" "$out/assets" \
      \( -path "$out/assets/openings" -o -path "$out/assets/engine-deltas" -o -path "$out/assets/engine-halves" \) -prune \
      -o -type f ! -name '*.br' -print 2>/dev/null || true; } | sort
}
page_files() {
  local page sidecar
  printf '%s\n' "$out/index.html"
  for page in ${pages[@]+"${pages[@]}"}; do
    [ ! -f "$out/$page/index.html" ] || printf '%s\n' "$out/$page/index.html"
    for sidecar in "$out/$page"/*.json; do
      [ ! -f "$sidecar" ] || printf '%s\n' "$sidecar"
    done
  done
}
# What only the packing below needs: the engine's parts.
engine_part_files() {
  [ ! -d "$out/assets/engine-halves" ] || find "$out/assets/engine-halves" -type f -name '*.bin'
}
# First visits take these parts in place of the whole engine. After a
# promotion their inputs are often byte-for-byte the ones /test just packed.
# The part's name includes a prefix of its digest. Use it for lookup, then
# check the actual copy in the lane against the part we just generated.
pack_engine_part() {
  local file="$1" copy="" tmp
  if [ -n "$commit_ref" ] && [ -n "$engine_cache" ]; then
    copy="$engine_cache/part-q11-w24-${file##*/}.br"
    if [ -f "$copy" ] && cp "$copy" "$file.br" 2>/dev/null &&
        brotli -d -c "$file.br" 2>/dev/null | cmp -s - "$file"; then
      return 0
    fi
    rm -f "$file.br"
  fi
  brotli -q 11 --lgwin=24 -f -o "$file.br" "$file" || return 1
  # Several lanes may populate a local cache together. A cache write is optional.
  if [ -n "$copy" ] && tmp="$(mktemp "$copy.XXXXXX" 2>/dev/null)"; then
    cp "$file.br" "$tmp" && mv -f "$tmp" "$copy" || rm -f "$tmp"
  fi
}
page_copies=false
if command -v brotli >/dev/null; then
  jobs="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"
  [ "$jobs" -gt 8 ] && jobs=8
  # Queue largest files first with a sliding worker window (`wait -n "${pids[@]}"`
  # on bash 5.1+, batched `wait "${pids[@]}"` on older bash) so heavy chart pages
  # and sidecar JSONs never sit behind tiny scripts, while leaving the background
  # engine brotli/gzip PIDs untouched until their explicit waits.
  pids=()
  while IFS= read -r file; do
    [ "$file" = "$out/civvis.wasm" ] && continue
    case "$file" in *.wasm|*.bin|*.js|*.json|*.css|*.html) ;; *) continue ;; esac
    case "$file" in
      "$out"/assets/engine-halves/*.bin) pack_engine_part "$file" & ;;
      *) brotli -q 11 --lgwin=24 -f -o "$file.br" "$file" & ;;
    esac
    pids+=($!)
    if [ "${#pids[@]}" -ge "$jobs" ]; then
      if [ "${BASH_VERSINFO[0]:-0}" -gt 5 ] || { [ "${BASH_VERSINFO[0]:-0}" -eq 5 ] && [ "${BASH_VERSINFO[1]:-0}" -ge 1 ]; }; then
        done_pid=""
        wait -n -p done_pid "${pids[@]}"
        alive=()
        for pid in "${pids[@]}"; do
          [ "$pid" = "$done_pid" ] || alive+=("$pid")
        done
        pids=("${alive[@]+"${alive[@]}"}")
      else
        wait "${pids[@]}"
        pids=()
      fi
    fi
  done < <({ viewer_files; page_files; engine_part_files; } | sort -u | python3 -c '
import os, sys
paths = [line.rstrip("\n") for line in sys.stdin if line.strip()]
paths.sort(key=lambda path: os.path.getsize(path) if os.path.exists(path) else 0, reverse=True)
for path in paths:
    print(path)
')
  [ "${#pids[@]}" -gt 0 ] && wait "${pids[@]}"
  page_copies=true
  wait "$engine_br_pid" || { cat "$scratch/engine-br.log" >&2; echo "the engine's brotli copy could not be written" >&2; exit 1; }
  mv "$scratch/civvis.wasm.br" "$out/civvis.wasm.br"
fi
# The engine has a gzip copy as well, and it is the only file that does.
# Cloudflare Pages takes no file over 25 MiB and the engine is on its way
# there (the note at the bundle budget below has the pace). With this copy
# beside the brotli one, `_worker.js` can answer every request for the engine
# from a copy: brotli to a browser that reads it, which is all of them, gzip
# to whatever does not. So a deployment need not hold the engine itself, and
# the day it is too large to upload it can be left out. 5.9 MB on 2026-12-15
# where the engine was 17.9 MB and its brotli copy 3.8 MB. `-n`: no name and
# no time in it, so the same engine is the same copy.
# --- the engine's gzip copy: tools/test_bundle_budget.py runs from here ---
if [ -n "${engine_gz_pid:-}" ]; then
  wait "$engine_gz_pid" || { cat "$scratch/engine-gz.log" >&2; echo "the engine's gzip copy could not be written" >&2; exit 1; }
  mv "$scratch/civvis.wasm.gz" "$out/civvis.wasm.gz"
elif command -v gzip >/dev/null; then
  gzip -9 -n -c "$out/civvis.wasm" > "$out/civvis.wasm.gz"
fi
# --- the engine's gzip copy: to here ---

# Populate the post-processed engine cache atomically on a miss so subsequent
# publishes of the same raw wasm skip wasm-opt, branch hints, brotli, and gzip.
if [ -n "$engine_post_dir" ] && [ ! -f "$scratch/engine-post-hit" ]; then
  post_stage="${engine_post_dir}.part.$$"
  if mkdir -p "$post_stage" && cp "$out/civvis.wasm" "$post_stage/civvis.wasm"; then
    [ -n "$symbols_out" ] && [ -f "$symbols_out/functions.map" ] && cp "$symbols_out/functions.map" "$post_stage/functions.map" || true
    [ -f "$out/civvis.wasm.br" ] && cp "$out/civvis.wasm.br" "$post_stage/civvis.wasm.br" || true
    [ -f "$out/civvis.wasm.gz" ] && cp "$out/civvis.wasm.gz" "$post_stage/civvis.wasm.gz" || true
    if ! mv "$post_stage" "$engine_post_dir" 2>/dev/null; then
      rm -rf "$post_stage"
    fi
  else
    rm -rf "$post_stage"
  fi
fi

# What the lane holds, by version: `versions.json`. A page asks for each file
# by the sha256 of its bytes, and `_worker.js` tells a browser to keep such an
# answer for a year only when the version asked for is the one in this list:
# for some seconds after a deploy the deployment before answers some requests,
# and sent its own file under the new address to be kept (the engine, on the
# live site, 2026-12-15; beta/held_versions.py has the account). Written here,
# when no file a version can name changes again: after cache_bust.py and the
# bank and the engine's differences, which write such files, and after the
# copies, which are not listed. A lane that lists nothing is a lane none of
# whose files is kept for a year: each is answered as an address with no
# version is, slower for a visitor who comes back and no worse than a site
# without this rule. So a failure here costs the lane what the list says
# and not its publish.
#
# The file is in every lane all the same, empty where it could not be
# written. For up to a week Pages answers an address a deployment has no file
# at with the file an earlier deployment had there (the note at `ENGINE` in
# _worker.js), and a lane with no list would be read the list of the lane
# before it: files it no longer holds, said to be held.
python3 "$repo_root/beta/held_versions.py" "$out" || {
  printf '{}\n' > "$out/versions.json"
  echo "::warning title=No list of what the lane holds::$short: beta/held_versions.py failed; the lane is published with an empty versions.json, and its versioned files are asked about on every visit"
}

# The Build size civvis.ai shows: what a browser downloads for the game page —
# each file's brotli copy where there is one, the file itself otherwise (the
# images are already compressed). It counts the whole viewer, the map art a played game fetches
# later included, and nothing the landing or download pages carry.
download_bytes=0
while read -r file; do
  if [ -f "$file.br" ]; then
    bytes=$(wc -c < "$file.br")
  else
    bytes=$(wc -c < "$file")
  fi
  download_bytes=$(( download_bytes + $(echo "$bytes" | tr -d ' ') ))
done < <(viewer_files)
# A first visit also fetches one baked opening: its brotli copy, which is
# what the site sends a browser, where the bank has them (bake_openings.mjs
# writes all of them or none).
if [ -d "$out/assets/openings" ]; then
  banked=gz
  if compgen -G "$out/assets/openings/*.json.br" >/dev/null; then banked=br; fi
  opening_bytes=$(find "$out/assets/openings" -type f -name "*.json.$banked" -exec wc -c {} + 2>/dev/null \
    | awk '$2 != "total" && $1 > max { max = $1 } END { print max + 0 }')
  download_bytes=$(( download_bytes + opening_bytes ))
fi

# `status.json`: the live ledger's state, exactly as `tools/live_status.py
# --json` prints it, for anything that reads the site rather than the
# repository. The lane's own revision's tool reads the ledger as this clone
# fetched it, so it never fetches here. A revision without the tool has no
# file, and a failure costs the lane this file, never its publish.
if [ -f "$source_tree/tools/live_status.py" ]; then
  if python3 "$source_tree/tools/live_status.py" --repo "$source_tree" \
      --ref refs/remotes/origin/ledger --json > "$out/status.json.tmp"; then
    mv "$out/status.json.tmp" "$out/status.json"
  else
    rm -f "$out/status.json.tmp"
    echo "::warning::$short: tools/live_status.py could not read the ledger; the lane is published without status.json"
  fi
fi

wasm_bytes=$(wc -c < "$out/civvis.wasm" | tr -d ' ')
# The engine's differences are not part of the bundle either: they are the
# engine again, in the form a browser that holds an older one takes it, and
# beta/engine_delta.mjs holds them to a budget of their own. Nor are its two
# parts, which are the engine again in the form a first visit takes it.
# Nor is the engine's gzip copy, for the reason its brotli copy is not.
# --- the bundle's weight: tools/test_bundle_budget.py runs from here ---
bundle_bytes=$(find "$out" \( -path "$out/assets/engine-deltas" -o -path "$out/assets/engine-halves" \) -prune -o -type f ! -name '*.br' ! -name 'civvis.wasm.gz' -exec wc -c {} + | tail -1 | awk '{print $1}')
# --- the bundle's weight: to here ---
# The largest single file of everything that is uploaded, whatever it is:
# the budget below is held to the bundle, and this to Cloudflare's own limit.
# --- the largest file: tools/test_bundle_budget.py runs from here ---
# The largest file that has to be uploaded. The engine itself does not: a
# lane that has both of its copies can be served from them
# (`engineFromItsGzipCopy` in beta/_worker.js), and beta/upload_tree.py leaves
# the engine out of the upload, always when it is over what Cloudflare Pages
# takes in one file. So such a lane is held to its copies and its other
# files, and a lane with a copy missing is held to the engine as before.
engine_stays_home=""
if [ -f "$out/civvis.wasm.br" ] && [ -f "$out/civvis.wasm.gz" ]; then
  engine_stays_home="$out/civvis.wasm"
fi
largest_bytes=0
largest_file=""
while read -r bytes name; do
  if [ "$name" != total ] && [ "$name" != "$engine_stays_home" ] && [ "$bytes" -gt "$largest_bytes" ]; then
    largest_bytes=$bytes
    largest_file=${name#"$out"/}
  fi
done < <(find "$out" -type f -exec wc -c {} +)
# --- the largest file: to here ---
delta_count=0
delta_bytes=0
if [ -d "$out/assets/engine-deltas" ]; then
  delta_count=$(find "$out/assets/engine-deltas" -type f -name '*.bin.gz' ! -name '*.*.bin.gz' | wc -l | tr -d ' ')
  delta_bytes=$(find "$out/assets/engine-deltas" -type f -name '*.bin.gz' -exec wc -c {} + 2>/dev/null \
    | awk '$2 != "total" { sum += $1 } END { print sum + 0 }')
fi
# `pages` is the lane's own list of what it carries beside the viewer: the
# checks (beta/verify.py) hold the bundle to exactly these, so a page from
# another revision cannot be slipped into a lane, and a lane cannot lose one.
pages_json=""
for page in ${pages[@]+"${pages[@]}"}; do pages_json="$pages_json${pages_json:+, }\"$page\""; done
# `simulator_pages`: the addresses of the simulator's own pages, which are the
# viewer itself (beta/_worker.js, `SIMULATOR_PAGES`), when this revision's
# viewer reads which page it is off its address (`CIVVIS_PAGE_MODE`). A
# revision from before that is reached by `?mode=` alone, and its lane leaves
# the list out, so the worker forwards the new addresses there to the old.
simulator_json=""
if grep -q "CIVVIS_PAGE_MODE" "$source_tree/web/index.html"; then
  simulator_json='  "simulator_pages": ["debugger", "doctor-strange", "doctor-strange-debugger", "edge-of-tomorrow", "moneyball", "three-fronts", "at-worlds-end"],'
fi
ledger_commit="$(git -C "$source_tree" rev-parse --verify --quiet refs/remotes/origin/ledger 2>/dev/null || true)"
ledger_json=""
if [ -n "$ledger_commit" ]; then
  ledger_json="  \"ledger\": \"$ledger_commit\","
fi
cat > "$out/build.json" <<JSON
{
  "commit": "$commit",
  "short": "$short",
  "commit_time": "$commit_time",
  "built_at": "$built_at",
${ledger_json}
  "pages": [$pages_json],
  "page_copies": $page_copies,
${simulator_json}
  "wasm_bytes": $wasm_bytes,
  "download_bytes": $download_bytes,
  "bundle_bytes": $bundle_bytes
}
JSON

echo
echo "published build $short -> $out"
echo "  engine      $(printf "%'d" "$wasm_bytes") bytes"
if [ -f "$out/civvis.wasm.br" ]; then
  echo "  over a wire $(printf "%'d" "$(wc -c < "$out/civvis.wasm.br" | tr -d ' ')") bytes brotli"
  if [ -f "$out/civvis.wasm.gz" ]; then
    echo "              $(printf "%'d" "$(wc -c < "$out/civvis.wasm.gz" | tr -d ' ')") bytes gzip, for what does not read brotli"
  fi
fi
for part in "$out"/assets/engine-halves/*.bin.br; do
  [ ! -f "$part" ] || echo "  a part      $(printf "%'d" "$(wc -c < "$part" | tr -d ' ')") bytes brotli, of the engine as a first visit takes it"
done
echo "  download    $(printf "%'d" "$download_bytes") bytes for the whole game page"
echo "  bundle      $(printf "%'d" "$bundle_bytes") bytes on disk"
if [ "$delta_count" -gt 0 ]; then
  echo "  differences $delta_count, $(printf "%'d" "$delta_bytes") bytes: a browser holding one of those engines takes one in place of the engine"
fi

# The whole point of publishing this way is that it stays something a person
# can be handed over an ordinary connection, and the engine grows every week.
# A budget nobody measures is a wish, so this is a build failure rather than a
# line in a document: raise BUNDLE_BUDGET_BYTES deliberately, or find the
# weight. (The assets are already compressed images; the module is not, and
# `wasm-opt` plus brotli is where the room is.)
#
# ★ 33 MiB SINCE 2026-12-15, WHICH IS WHERE THE WALL BELOW STANDS. It was
# 25 MiB from 2026-08-01 and 27 MiB from 2026-12-14.
#
# On 2026-12-14 the head lane came to 26,678,385 bytes and
# every publish failed here from 09:24Z: for twelve hours nothing merged
# reached civvis.ai/test or the front page, and nothing said so but a red run
# nobody was reading. The pull request that crossed the line added 297 KB of
# pictures; what filled the budget is the engine, 17,646,510 of those bytes,
# which was 13.4 MB on 2026-11-18 and takes about 160 KB a day. The pages are
# 3.8 MB, the viewer's scripts 1.9 MB, the baked openings 2.3 MB, and none of
# them had a quarter of a megabyte to give in an hour.
#
# That raise, to 27 MiB, was sized for a week at 160 KB a day. It would have
# lasted two days. On 2026-12-15 the head lane was at 26,981,797 bytes, 95%
# of it, and the engine was no longer taking 160 KB a day but about a
# megabyte:
#
#     the engine of            bytes        since the one before
#     2026-12-13 19:50Z   16,829,801
#     2026-12-14 23:39Z   17,556,935   +985 KB in 27.8 h (224 commits; the
#                                       prune of that day took 258 KB back)
#     2026-12-15 06:27Z   17,895,104   +338 KB in  6.8 h  (55 commits)
#
# That is some 5 KB of engine for each commit merged, and the fleet now
# merges about 190 a day. The function maps every publish keeps say what it
# is: between the first engine and the last, 83% of the growth is the
# engine's own code (`ai::advanced` +346 KB, the methods of `Game` +314 KB),
# new functions and larger ones, and the library code instantiated for it
# +139 KB. It is not a thing that can be found and taken out. (Weight that
# can: the same data written into several pages, about 1 MB; and the stable
# sorts, 1.28 MB in 203 instantiations, one for each type sorted. The 57
# genes the browser engine kept only for being named where a gene is switched
# off went on 12-14, 258 KB: `OFF_ONLY_ITEMS` in tools/wasm_gene_prune.py.
# Each is a day of this growth.)
#
# So a raise of a megabyte or two buys a day or two and ends in the same
# freeze, at whatever hour it runs out. The number is therefore put where
# the one wall is. Cloudflare Pages takes no file over 25 MiB, the engine is
# one file, and with the 9.1 MB of everything else an engine of 24.3 MiB is
# a bundle of 33 MiB. From here the budget refuses a lane, in words that say
# what happened, just before Cloudflare would refuse it in its own; and the
# wall is checked by itself below, with a warning from 80% of it, because
# the wall is what there is to act on. At that pace the engine would have
# reached it between 12-22 and 12-25.
#
# ★ THE ENGINE NO LONGER MEETS THAT WALL, SO THIS NUMBER IS A CHOICE AGAIN.
# Since 2026-12-15 the engine is served from its compressed copies and need
# not be uploaded (the note at the largest file, above): the wall now stands
# before the larger copy, 5.9 MB of gzip that day, which at a third of the
# engine's size is some two months of this growth away. Nothing was changed
# about the budget in the same breath. It is still 33 MiB of bytes on disk
# with the engine counted whole, the engine still grows a megabyte a day, and
# at that pace the budget is reached about 12-21, when every publish stops
# here as it did on 12-14. What the number should be, and whether it should
# count the engine at all now that the engine is not what is uploaded, is
# the owner's to say and was not settled by any of the three raises.
#
# What the budget counts has not changed and is still the open question. It
# counts bytes on disk, the engine whole. What a visitor is sent is
# `download_bytes` above, 4.8 MB of brotli, and the choices made for the
# engine since (`-ocimfs=0`, the inline scale) each spent bytes on disk to
# save bytes on the wire.
#
# And it is said before it is reached: from 97% the run carries a warning.
# --- the bundle budget: tools/test_bundle_budget.py runs from here ---
budget=${BUNDLE_BUDGET_BYTES:-34603008}
# The wall first: it is the one no setting moves, and a lane with a file
# over it would be refused at the upload, by a message about the upload.
file_limit=26214400
if [ "${largest_bytes:-0}" -gt "$file_limit" ]; then
  echo
  echo "${largest_file:-a file} is $(printf "%'d" "$largest_bytes") bytes, over the $(printf "%'d" "$file_limit") bytes that Cloudflare Pages takes in one file" >&2
  echo "no budget moves that: the file has to shrink or be served in parts (beta/README.md, 'Weight')" >&2
  exit 1
fi
if [ $(( ${largest_bytes:-0} * 100 )) -ge $(( file_limit * 80 )) ]; then
  echo "::warning title=A file is nearing the largest Cloudflare Pages takes::${largest_file:-a file} is $(printf "%'d" "$largest_bytes") of $(printf "%'d" "$file_limit") bytes ($(( largest_bytes * 100 / file_limit ))%). Over that nothing publishes, to /test or to the front page, and no budget of the repository's moves it: the file has to shrink or be served in parts (beta/README.md, 'Weight')."
fi
if [ "$bundle_bytes" -gt "$budget" ]; then
  echo
  echo "the bundle is $(printf "%'d" "$bundle_bytes") bytes, over the $(printf "%'d" "$budget") byte budget" >&2
  exit 1
fi
echo "              $(( bundle_bytes * 100 / budget ))% of the $(( budget / 1048576 )) MiB budget"
if [ $(( bundle_bytes * 100 )) -ge $(( budget * 97 )) ]; then
  echo "::warning title=The bundle is nearly over its budget::$(printf "%'d" "$bundle_bytes") of $(printf "%'d" "$budget") bytes ($(( bundle_bytes * 100 / budget ))%). Over it nothing publishes, to /test or to the front page. Find the weight or raise BUNDLE_BUDGET_BYTES deliberately (beta/publish.sh, beta/README.md 'Weight')."
fi
# --- the bundle budget: to here ---

echo
echo "check it locally with:  ./beta/serve.sh"
echo "deploy it with:         npx wrangler pages deploy $out --project-name civvis"
