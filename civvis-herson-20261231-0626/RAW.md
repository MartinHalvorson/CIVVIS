# Rebuild the paired screens

With Python 3.11 or later in the extracted directory run

```
shasum -a 256 -c checksums.sha256
python3 summarize.py mixed science > readback.txt
cmp verified.log readback.txt
python3 pair_tables.py > reproduced.txt
cmp tables.txt reproduced.txt
```

The JSONL rows are unchanged. Local directory prefixes are removed from the manifests. Each profile has 300 distinct seeds, with a baseline and three one-rule changes on each. Each pair is oriented off to on. Comparisons on one map share the corresponding baseline. See study.md for interpretation.
