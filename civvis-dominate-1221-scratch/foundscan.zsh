# foundscan.zsh TESTBINARY: in how many of 60 seeds does the small religious race give two founders?
B=$1; cd $2
for s in {76100..76159}; do echo $s; done | xargs -P 8 -I{} sh -c 'CIVVIS_FIXTURE_SEED_PROPHET={} nice -n 5 '$B' competitive_religious_opening_produces_multiple_founders 2>&1 | grep -q "test result: ok. 1 passed" && echo pass || echo fail' | sort | uniq -c | tr "\n" " "; echo
