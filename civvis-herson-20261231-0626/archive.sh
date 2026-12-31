set -eu
test "$PWD" = "$LAB"
python3 bundle.py
tmp=$(mktemp -d "$LAB/verify.XXXXXXXX")
echo "$tmp" >verify-path.txt
for k in lab-evidence lab-games;do
 mkdir -p "$tmp/$k"
 unzip -q "$k.zip" -d "$tmp/$k"
 (cd "$tmp/$k";shasum -a 256 -c checksums.sha256 > checks.txt;shasum -a 256 -c protocol.sha256)
done
(
cd "$tmp/lab-evidence"
python3 native.py > native.new
cmp native.txt native.new
python3 persistence.py > persistence.new
cmp persistence.txt persistence.new
python3 pair_tables.py > tables.new
cmp tables.txt tables.new
echo "Derived data reproduced"
)
(
cd "$tmp/lab-games"
python3 summarize.py mixed science > readback.txt
cmp verified.log readback.txt
python3 pair_tables.py > reproduced.txt
cmp tables.txt reproduced.txt
for g in mixed science;do cmp "$g.csv" "$tmp/lab-evidence/$g.csv";done
echo "Raw game rows, all pairs, and tables reproduced"
)
shasum -a 256 lab-evidence.zip lab-games.zip > checksums.sha256
cat checksums.sha256
