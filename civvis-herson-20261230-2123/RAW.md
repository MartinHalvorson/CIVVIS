# Rebuild the matched game data

Use Python 3.11 or later in a new directory after extracting the archive. These are the 3,000 simulated games. The data comes from hosted runs 52846753500, 52849194559 and 52868932690. Paths in manifest.json are relative to this directory.

```sh
shasum -a 256 -c checksums.sha256
python3 analyze.py mixed science repeat
python3 verify.py mixed science repeat > rebuilt-verify.txt
diff -u verified.log rebuilt-verify.txt
python3 audit_headers.py > rebuilt-headers.txt
diff -u headers.log rebuilt-headers.txt
python3 tables.py > rebuilt-tables.txt
diff -u tables.txt rebuilt-tables.txt
```

verify.py writes paired-results.csv. The block files retain the simulation headers and each game's active genome. The two initial jobs turn off each valuation in turn, sharing the existing baseline on the same map. The repeat tests only the early Production valuation. Compare paired win outcomes by seed, counting all victory types. Each profile has its own settings. Report the repeat separately because it was selected after observing the first Science run.
