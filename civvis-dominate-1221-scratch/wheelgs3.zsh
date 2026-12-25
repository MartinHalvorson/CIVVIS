# scratch worktree as it stands (DZ + GL probes): build, then 24 Deity games with traces
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 CIVVIS_COMMIT=probe
S=/private/tmp/claude-501/s/719078241382/scratchpad
cd /Users/civvis/civvis-leader-tourism-follows-the-host-4cd9 || exit 1
nice -n 5 cargo build --profile ci --locked --features developer-tools --bin gene_screen > $S/gs_dz_wheel3.build 2>&1 || { grep -A6 '^error' $S/gs_dz_wheel3.build | head -30; exit 1; }
cp target/ci/gene_screen $S/gs_dz_wheel3; date +%T
nice -n 5 $S/gs_dz_wheel3 --difficulty deity --deployment-genome --live-genome $S/sg/genome_civvis.json --target-mix culture,diplomatic,religious,science,culture,science --games 24 --jobs 6 --start-seed 88001000 --trace --quiet --out $S/bv/dz_wheel3.jsonl > $S/bv/dz_wheel3.log 2>&1; echo "exit $? $(grep -c '^DZ .* E ' $S/bv/dz_wheel3.log) $(grep -c '^GL' $S/bv/dz_wheel3.log)"; date +%T
