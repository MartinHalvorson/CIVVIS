# leanrun.zsh: the commands of the jobs that would check out without the archives, in a copy without them
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd $S/lean
export PATH=$HOME/.cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo check --all-targets --locked > $S/lean-check.log 2>&1; echo "rust-warnings exit $?"
cargo test --profile ci --locked --lib --no-fail-fast > $S/lean-lib.log 2>&1; echo "unit tests exit $?"; grep "^test result" $S/lean-lib.log
cargo test --profile ci --locked --features developer-tools --bins --test '*' --no-fail-fast > $S/lean-bins.log 2>&1; echo "bins and integration exit $?"; grep -E "^test result" $S/lean-bins.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'
cargo test --doc --profile ci --locked --features developer-tools > $S/lean-doc.log 2>&1; echo "doc exit $?"
grep -hE "panicked|No such file|couldn't read" $S/lean-*.log | head
