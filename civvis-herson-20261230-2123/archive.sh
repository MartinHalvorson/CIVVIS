set -eu
test "$PWD" = "$LAB"
python3 bundle.py
tmp=$(mktemp -d "$LAB/verify.XXXXXXXX")
echo "$tmp" >"$LAB/verify-path.txt"
for k in trade-evidence trade-games;do
 mkdir -p "$tmp/$k"
 unzip -q "$k.zip" -d "$tmp/$k"
 (cd "$tmp/$k"; shasum -a 256 -c checksums.sha256 > checks.txt)
done
(
cd "$tmp/trade-evidence"
shasum -a 256 -c protocol.sha256
python3 native.py >refs.tmp
cmp native.txt refs.tmp
python3 tables.py >rebuilt.txt
cmp tables.txt rebuilt.txt
echo "Derived data reproduced"
)
(
cd "$tmp/trade-games"
python3 analyze.py mixed science repeat >analysis.tmp
python3 verify.py mixed science repeat >checks.tmp
cmp verified.log checks.tmp
cmp paired-results.csv "$LAB/paired-results.csv"
python3 audit_headers.py >headers.tmp
cmp headers.log headers.tmp
python3 tables.py >rebuilt.txt
cmp tables.txt rebuilt.txt
echo "Game rows and tables reproduced"
)
shasum -a 256 trade-evidence.zip trade-games.zip >archives.sha256
cat archives.sha256
