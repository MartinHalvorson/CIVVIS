#!/usr/bin/env bash
# TEMPORARY, never merged: where the built-in planner's Lua instructions go.
set -euo pipefail
cd "$(dirname "$0")/../.."
python3 -m pip install --quiet --disable-pip-version-check lupa
git fetch --quiet --depth 1 --filter=blob:none origin +refs/heads/ledger:refs/remotes/origin/ledger
mkdir -p workshop-reports
python3 -u tools/planner_profile_tmp.py
echo "the profile is complete; nothing of this run is published"
exit 1
