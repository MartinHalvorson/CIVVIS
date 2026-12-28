#!/usr/bin/env bash
# Run as its own control-mod step. Only subsequent steps see GITHUB_PATH.
# The Ubuntu runner usually has the package index and Lua's shared libraries.
# Let apt select and verify the same package without changing the system.
set -euo pipefail

work=$(mktemp -d "$RUNNER_TEMP/civvis-lua.XXXXXXXX")
if (
  cd "$work" &&
  timeout --kill-after=2s 8s apt-get -o Acquire::Retries=0 download lua5.1 &&
  dpkg-deb --extract ./lua5.1_*.deb . &&
  ./usr/bin/lua5.1 -e 'assert(_VERSION == "Lua 5.1")' &&
  ./usr/bin/luac5.1 -v 2>&1 | grep -Eq '^Lua 5\.1[. ]' &&
  ./usr/bin/luac5.1 -p - <<< 'return 1'
); then
  echo "$work/usr/bin" >> "$GITHUB_PATH"
  exit 0
fi

# Missing or stale indexes, missing libraries and a mirror timeout all get
# the same bounded install and mirror fallbacks as a normal publishing job.
echo 'Using the full Lua 5.1 installer.'
exec bash .github/scripts/install-apt-packages.sh lua5.1
