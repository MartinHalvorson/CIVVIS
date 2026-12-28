#!/usr/bin/env bash
# What a publish reads beyond the commit it was started on, and no more.
#
# The publish job used to check out with `fetch-depth: 0`: every branch and
# every tag with their whole history. The ledger branch is one of them, and
# its tip holds 38 GB, 37.8 GB of it the game logs
# (`runs/*/events.jsonl.gz`). Measured 2026-12-14: 302 to 636 s of that
# day's publish runs, a fifth to a third of each, and 566 s and 36 GB on
# disk on the one runner of #7679, to read
#
#   - the promoted revision, `site-stable`, which the stable lane is built
#     from;
#   - the ledger's tip, by path: `results.jsonl`, `people.jsonl`, the
#     summaries, and the logs of some ninety games.
#
# Every git command of a publish of both lanes was recorded there: 2,530 of
# 19 kinds, and none reads history, another branch or another tag. So this
# fetches those two things, the ledger without its logs: with the checkout
# before it, 36 s and 2 GB there, and both lanes came out the same files as
# from the full fetch, byte for byte but for their timestamps.
#
# THE LOGS ARE STILL THERE TO BE READ. The ledger is fetched as a partial
# clone, so a log that is asked for is fetched then, one request each (92 of
# them cost about 15 s over the two lanes). One reader, tools/live_status.py,
# tells git not to fetch what is missing (`GIT_NO_LAZY_FETCH`), which is
# right on a developer's clone and would here read a log as absent. The
# `git` this puts first on the path drops that one instruction and is git
# otherwise, so every reader, of either lane's revision, sees the files a
# full clone holds.
#
# Run after actions/checkout, in the repository. Tested against a repository
# built for it by tools/test_publish_fetch.py.
set -euo pipefail

remote="${1:-origin}"
began=$SECONDS

git ls-remote "$remote" refs/tags/site-stable refs/heads/ledger > "${RUNNER_TEMP:-/tmp}/publish-refs"

# Fetch the requested blobs in one round trip. A fetch with an empty
# list would ask for every branch.
fetch_files() {
  if [ -s "$1" ]; then
    git -c fetch.negotiationAlgorithm=noop fetch "$remote" --no-tags --no-write-fetch-head \
      --recurse-submodules=no --filter=blob:none --stdin < "$1"
  fi
}

# The promoted revision. Before the first promotion there is no tag, and the
# stable lane follows head (`Resolve the two lanes`).
if grep -q "refs/tags/site-stable$" "${RUNNER_TEMP:-/tmp}/publish-refs"; then
  git fetch --no-tags --depth=1 "$remote" "+refs/tags/site-stable:refs/tags/site-stable"
  # In a sparse checkout the tag fetch brings just the commit and trees.
  # Get the files that differ from head in time to build the stable lane
  # offline. The site reads docs/gene_screens and skips docs/eval in both.
  if [ "$(git config --bool core.sparseCheckout)" = true ]; then
    git rev-list --objects --no-object-names --missing=print 'refs/tags/site-stable^{tree}' \
      -- . ':(exclude)docs/eval' | sed -n 's/^?//p' > "${RUNNER_TEMP:-/tmp}/publish-stable-files"
    fetch_files "${RUNNER_TEMP:-/tmp}/publish-stable-files"
  fi
else
  echo "no site-stable tag: the stable lane follows head"
fi

# The ledger: its commits and directories, then every file of its tip but
# the game logs in one request. A repository without the branch publishes
# its pages without the games, as it did.
#
# The commits and directories come with their history, and that is for
# speed, not because anything reads it. The pages ask for files by path
# (`ledger:runs/<run>/summary.json`), tens of thousands of times a lane,
# and each asking has git read `runs`, the directory of every run (366 KB).
# Fetched with its history, `runs` arrives as git's server keeps it, a few
# bytes of difference from the `runs` before it, which git reads once and
# keeps; fetched as one commit it arrives whole and is unpacked at every
# asking. Measured on one machine, 7,084 summaries by path: 0.7 s with the
# history, 3.0 s without. In the job the one-commit fetch made a lane's page
# assembly 193 s and 179 s where it had been 74 s and 70 s (run
# 49425169245); with the history it was 86 s for the lane that fetches the
# logs it reads and 65 s for the other (run 49433999206). The history of
# 7,152 commits is 5 MB and one second.
if grep -q "refs/heads/ledger$" "${RUNNER_TEMP:-/tmp}/publish-refs"; then
  git fetch --no-tags --filter=blob:none "$remote" \
    "+refs/heads/ledger:refs/remotes/origin/ledger"
  git ls-tree -r --format='%(objectname) %(path)' refs/remotes/origin/ledger \
    | awk '!/\/events\.jsonl\.gz$/ {print $1}' > "${RUNNER_TEMP:-/tmp}/publish-ledger-files"
  fetch_files "${RUNNER_TEMP:-/tmp}/publish-ledger-files"
  echo "ledger: $(wc -l < "${RUNNER_TEMP:-/tmp}/publish-ledger-files" | tr -d ' ') files fetched," \
    "$(git ls-tree -r refs/remotes/origin/ledger | grep -c '/events\.jsonl\.gz$' || true) game logs left to be fetched when read"
else
  echo "no ledger branch: the pages are published without the games"
fi

# A commit's short id is as long as the clone needs to tell its objects
# apart: nine characters in the full clone, eight in this one. The stamp a
# lane carries (`build.json`) stays as it was.
git config core.abbrev 9

# The git that lets a log be fetched when it is read, first on the path of
# the steps that follow.
real="$(command -v git)"
shim="${RUNNER_TEMP:-/tmp}/publish-git"
mkdir -p "$shim"
printf '%s\n' '#!/bin/sh' 'unset GIT_NO_LAZY_FETCH' "exec \"$real\" \"\$@\"" > "$shim/git"
chmod +x "$shim/git"
if [ -n "${GITHUB_PATH:-}" ]; then
  echo "$shim" >> "$GITHUB_PATH"
fi

echo "fetched what a publish reads in $(( SECONDS - began )) s; $(du -sh "$(git rev-parse --git-dir)" | cut -f1) on disk"
