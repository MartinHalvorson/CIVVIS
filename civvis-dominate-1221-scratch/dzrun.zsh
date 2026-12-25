# dzrun.zsh TAG…: 24 Deity games per simulator with the DZ counters, live goal mix, same maps
S=/private/tmp/claude-501/s/719078241382/scratchpad; export CIVVIS_COMMIT=probe
for t in $@; do nice -n 10 $S/gs_dz_$t --difficulty deity --deployment-genome --live-genome $S/sg/genome_civvis.json --target-mix culture,diplomatic,religious,science,culture,science --games 24 --jobs 6 --start-seed 88001000 --quiet --out $S/bv/dz_$t.jsonl > $S/bv/dz_$t.log 2>&1; echo "$t exit $? $(grep -c '^DZ .* E ' $S/bv/dz_$t.log) events"; done
