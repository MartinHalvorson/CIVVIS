#!/usr/bin/env bash
# Not for merge. Builds the planner's module from three commits, with the
# function names the translator needs, and leaves them in the artifact.
set -uo pipefail
main() {
  cd "$(dirname "$0")/../.."
  mkdir -p workshop-reports
  local pair name sha
  for pair in both:HEAD base:a4744f380fe6183e48f337b2d05b3cb5acb82ee2 speed:01eb42ce98ade613b2940bd7b7cf617b3c775748; do
    name=${pair%%:*}
    sha=${pair#*:}
    if [[ "$sha" != HEAD ]]; then
      git fetch -q --depth=1 origin "$sha" && git checkout -q -f "$sha" || return 1
    fi
    echo "== $name $(git rev-parse HEAD)"
    python3 - "$name" <<'PY'
import gzip, sys
from pathlib import Path
sys.path.insert(0, 'tools')
import civ6_embedded_orders as worker
out = Path('/tmp/worker.wasm')
worker.build(out, 4, symbols=True)
Path('workshop-reports', sys.argv[1] + '.json').write_bytes(gzip.compress(out.read_bytes(), 9))
PY
  done
  ls -l workshop-reports
  # The artifact is all this is for: skip the site build and its checks.
  return 1
}
main "$@"
exit 1
