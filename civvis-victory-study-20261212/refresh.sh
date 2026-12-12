set -euo pipefail
commit="$(git rev-parse "$1")"
C="$D/refresh/$commit"
export C
if [ ! -f "$C/ready" ]; then
 mkdir -p "$C/source" "$C/introspect"
 git archive "$commit" Cargo.toml Cargo.lock src data deploy web tools mods docs/gene_ledger.json GENE_HEURISTIC_RANKING.md | tar -xf - -C "$C/source"
 cp -R "$C/source/src" "$C/introspect/"
 for entry in tools web mods deploy docs GENE_HEURISTIC_RANKING.md data; do ln -s "$C/source/$entry" "$C/introspect/$entry";done
 if git cat-file -e "${commit}:build.rs" 2>/dev/null; then git show "${commit}:build.rs" > "$C/source/build.rs"; fi
 echo "$commit" > "$C/ready"
fi
p="$D/diagnostic/target/ci/deps"
if [ ! -x "$C/flags" ] || [ ! -f "$C/instrumented" ]; then
 cd "$C/introspect"
 cp "$C/source/src/bin/science_race.rs" src/bin/science_race.rs
 patch -s -p1 < "$D/evidence/observer-probe.diff"
 python3 "$D/flaggen.py"
 export CARGO_MANIFEST_DIR=$PWD CARGO_PKG_VERSION=0.6.0
 test -s libcivvis.rlib || nice -n16 rustc --edition=2021 --cfg 'feature="developer-tools"' -C codegen-units=2 -C debug-assertions=no --crate-name civvis --crate-type=lib src/lib.rs -L dependency="$p" --extern libm="$(ls "$p"/liblibm-*.rlib)" --extern serde="$(ls "$p"/libserde-*.rlib)" --extern mimalloc="$(ls "$p"/libmimalloc-*.rlib)" --extern memchr="$(ls "$p"/libmemchr-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o libcivvis.rlib
 nice -n16 rustc --edition=2021 -C debug-assertions=no --crate-name flags src/bin/science_race.rs -L dependency="$p" --extern civvis=libcivvis.rlib --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$C/flags"
 echo "$commit" >"$C/instrumented"
fi
cd "$C/source"
export PYTHONPATH="$PWD/tools:$D"
python3 "$D/recheck.py"
