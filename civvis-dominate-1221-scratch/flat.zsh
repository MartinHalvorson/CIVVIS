# flat.zsh: build the order tool and measure the fingerprint of the merged flat-yield branch
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-civ-vi-civs-lose-invented-flat-yields-2061
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders 2>&1 | tail -1
cp target/ci/civvis_orders $S/orders-flat
cargo test --profile ci --locked --lib -- shipped_ruleset_fingerprint no_civ6_civilization_pays 2>&1 | grep -E "^test |left:|right:"
