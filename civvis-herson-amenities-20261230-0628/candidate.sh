#!/bin/zsh
set -eu
cd "$LAB/tradbase"
test -s "$LAB/orders-old"
test "$(shasum -a 256 target/ci/civvis_orders |cut -c1-64)" = "$(cut -c1-64 "$LAB/tradbase.sha256")"
for source_file in src/bin/civvis_orders/{decision,resource_asks}.rs; do
    cmp "$source_file" <(git -C "$PR" show "$(cat "$LAB/trad-rev"):$source_file")
    cp "$PR/$source_file" "$source_file"
    cmp "$PR/$source_file" "$source_file"
done
nice -n 15 cargo build --locked --profile ci --features developer-tools --bin civvis_orders -j1
cp -c target/ci/civvis_orders "$LAB/orders-new"
shasum -a 256 "$LAB/orders-new" > "$LAB/tradcand.sha256"
nice -n 15 cargo test --locked --profile ci --features developer-tools --bin civvis_orders -j1 -- --test-threads=1
