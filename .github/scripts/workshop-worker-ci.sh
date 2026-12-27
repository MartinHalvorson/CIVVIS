#!/usr/bin/env bash
# Run the same certification as a Workshop build on an isolated CI checkout.
# Compare a supplied same-revision browser build, or build one here. No Steam,
# Civ VI installation, desktop app, account or downloaded engine is needed.
set -euo pipefail
cd "$(dirname "$0")/../.."
jobs=${WORKSHOP_JOBS:-2}
site=${1:?supply a matching browser module or --build-browser}
shift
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
python3 -m unittest discover -s tools -p 'test_workshop_*.py'
python3 tools/check_workshop_controller.py --ci

# Package the exact certified pages and exercise the release verifier, which
# checks that no controller, policy or generated page changed in staging.
python3 tools/civ6_control/workshop.py build "$scratch/content"
python3 tools/civ6_control/workshop.py verify "$scratch/content"

if [[ -n "$publisher" ]]; then
  wait "$publisher"
  publisher=
fi

if [[ "$site" == --build-browser ]]; then
  CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=off \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    cargo rustc --lib --target wasm32-unknown-unknown --release --locked \
      --crate-type cdylib --jobs "$jobs" --target-dir "$PWD/target"
  site=target/wasm32-unknown-unknown/release/civvis.wasm
fi
node tools/workshop_parity.mjs "$site" "$worker_target/release/civvis_orders" "$scratch/content" \
  | tee "$scratch/parity.json"

# The site workflow caches target/ between unrelated builds. Publish only
# completed reports from this run and keep them out of that cache.
mkdir -p workshop-reports
cp "$scratch/planner.json" "$scratch/parity.json" workshop-reports/
