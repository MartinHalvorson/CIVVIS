#!/usr/bin/env bash
# Run the same certification as a Workshop build on an isolated CI checkout.
# Compare a supplied same-revision browser build, or build one here. No Steam,
# Civ VI installation, desktop app, account or downloaded engine is needed.
set -euo pipefail
cd "$(dirname "$0")/../.."
# The public Linux runner has four cores. The longest recording keeps one
# Lua process busy per slot, long after the site build finishes. Keep the
# caller's budget when set and don't grow more than four Lua heaps.
jobs=${WORKSHOP_JOBS:-}
if [[ -z "$jobs" ]]; then
  jobs=$(nproc 2>/dev/null || echo 2)
  if (( jobs > 4 )); then jobs=4; fi
fi
site=${1:?supply a matching browser module or --build-browser}
shift
# Both checks use the checkout alone. Catch a broken trigger, compiler test
# or controller before starting either Cargo build or replaying the games.
# These files share imports safely in serial discovery. Keep the four
# longest separate and amortize startup across the shorter checks.
python3 tools/run_tool_tests.py --strict --jobs "$jobs" --batch-size 10 'test_workshop_*.py'
python3 tools/check_workshop_controller.py --ci

scratch=$(mktemp -d)
publisher=
cleanup() {
  # Reap the other build even if certification fails first.
  if [[ -n "$publisher" ]]; then wait "$publisher" || true; fi
  rm -rf "$scratch"
}
trap cleanup EXIT

# The publisher keeps the restored site cache. Its Cargo build holds the
# target lock for several minutes, so give both Workshop compiles and the
# final comparison a separate directory when the two builds overlap.
worker_target=target
if (( $# )); then
  worker_target=target/workshop-ci
  "$@" &
  publisher=$!
fi

# The native reference needs the same code and release assertions. Skip LTO
# and optimization for this short replay. The embedded builder supplies its
# own production flags, just as it does when packaging the mod.
CARGO_PROFILE_RELEASE_OPT_LEVEL=0 CARGO_PROFILE_RELEASE_LTO=off \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=128 CIVVIS_WORKSHOP_CARGO_DIR="$worker_target" \
  python3 -u tools/workshop_planner.py --jobs "$jobs" --refresh > "$scratch/planner.json"

# The planner discards its initialized module with its temporary directory.
# Recreate it from the same Cargo output to exercise the real worker's reset,
# roster and text handling. Neither binary goes into the release archive.
(
  export CIVVIS_WORKSHOP_CARGO_DIR="$worker_target"
  export CIVVIS_NATIVE_ORDERS="$worker_target/release/civvis_orders"
  export CIVVIS_EMBEDDED_WASM="$scratch/orders.wasm"
  PYTHONPATH=tools python3 - <<'PY'
import os
from pathlib import Path
import civ6_embedded_orders as worker

built = worker.CARGO_DIR / worker.TARGET / "release" / (worker.BINARY + ".wasm")
worker.snapshot(built, Path(os.environ["CIVVIS_EMBEDDED_WASM"]))
PY
  python3 tools/test_civ6_embedded_orders.py -v RealWorker
)

# Package the exact certified pages and exercise the release verifier, which
# checks that no controller, policy or generated page changed in staging.
python3 tools/civ6_control/workshop.py build "$scratch/content"
python3 tools/civ6_control/workshop.py verify "$scratch/content"

if [[ -n "$publisher" ]]; then
  wait "$publisher"
  publisher=
fi

revision=$(git rev-parse HEAD)
if [[ "$site" == --build-browser ]]; then
  CIVVIS_COMMIT="$revision" \
  CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=off \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    cargo rustc --lib --target wasm32-unknown-unknown --release --locked \
      --crate-type cdylib --jobs "$jobs" --target-dir "$PWD/target"
  site=target/wasm32-unknown-unknown/release/civvis.wasm
fi
node tools/workshop_parity.mjs "$site" "$worker_target/release/civvis_orders" "$scratch/content" \
  | tee "$scratch/parity.json"
# The local comparison permits unstamped browsers. CI certifies this checkout.
python3 tools/workshop_archive.py check-source "$revision" "$scratch/parity.json"

# The site workflow caches target/ between unrelated builds. Publish only
# completed reports from this run and keep them out of that cache.
mkdir -p workshop-reports
cp "$scratch/planner.json" "$scratch/parity.json" workshop-reports/
