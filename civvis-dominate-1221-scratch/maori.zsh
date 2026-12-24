export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/Users/civvis/civvis-dominate-1221-scratch; cd /Users/civvis/civvis-the-maori-keep-their-woods-64f2 || exit 1
B=$(git branch --show-current); [ -n "$B" ] && [ -z "$(git status --short)" ] || { echo "not clean"; exit 1; }
b(){ nice -n 10 cargo build --profile ci --locked --features developer-tools --bin civvis_orders 2>&1 | tail -1; cp target/ci/civvis_orders $S/civvis_orders-$1; }
b maori
F=src/bin/civvis_orders/diagnostics.rs; python3 $S/modelpatch.py $F && b maorimodel; git checkout -q -- $F
git checkout -q --detach origin/main && b mbase; git checkout -q "$B"; git status -sb | head -2
