#!/bin/zsh
set -eu
cd "$LAB/tradbase"
test -s "$LAB/orders-old"
test "$(shasum -a 256 target/ci/civvis_orders |cut -c1-64)" = "$(cut -c1-64 "$LAB/tradbase.sha256")"
for path in src/bin/civvis_orders/{decision,resource_asks}.rs; do
    cmp "$path" <(git -C "$PR" show "$(cat "$LAB/trad-rev"):$path")
    cp "$PR/$path" "$path"
    cmp "$PR/$path" "$path"
done
nice -n 15 cargo build --locked --profile ci --features developer-tools --bin civvis_orders -j1
cp -c target/ci/civvis_orders "$LAB/orders-new"
shasum -a 256 "$LAB/orders-new" > "$LAB/tradcand.sha256"
nice -n 15 cargo test --locked --profile ci --features developer-tools --bin civvis_orders -j1 -- --test-threads=1
