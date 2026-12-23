export PATH=$HOME/.cargo/bin:$PATH; S=/private/tmp/claude-501/s/925671207554/scratchpad; cd /Users/civvis/civvis-one-levy-contract-at-a-time-1fb3
CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 nice -n 5 cargo test --profile ci --locked --no-fail-fast > $S/levy-suite.log 2>&1
grep -E "^test result" $S/levy-suite.log | awk '{p+=$4;f+=$6} END{print "passed",p,"failed",f}'; grep -E "^error" $S/levy-suite.log | head -5; grep -E "^test .*FAILED$" $S/levy-suite.log; grep "panicked at" $S/levy-suite.log | cut -c1-200 | head
