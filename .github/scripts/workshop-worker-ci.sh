#!/usr/bin/env bash
# TEMPORARY, never merged: the built-in planner before and after this branch.
set -euo pipefail
cd "$(dirname "$0")/../.."
python3 -m pip install --quiet --disable-pip-version-check lupa
git fetch --quiet --depth 1 --filter=blob:none origin +refs/heads/ledger:refs/remotes/origin/ledger
mkdir -p workshop-reports
python3 -u tools/kept_ground_tmp.py
echo "the comparison is complete; nothing of this run is published"
exit 1
