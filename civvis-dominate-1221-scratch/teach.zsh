export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-babylon-lets-its-eurekas-teach-caf3
cargo build --profile ci --locked --bin science_race --features developer-tools > $S/teach-race-build.log 2>&1; echo "race exit $?"
