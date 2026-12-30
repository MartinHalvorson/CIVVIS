set -eu
while :;do
 reading=$(top -l 2 -n 0 -s 2 | awk '/CPU usage:/{gsub("%","",$(NF-1));n=$(NF-1)}END{print n}')
 echo "$(date -u +%T) idle $reading" >>"$LAB/cpu.log"
 if awk -v n="$reading" 'BEGIN {exit !(n>=20.0)}';then break;fi
 sleep 25
done
echo "Started $(date -u +%T) with $reading% idle"
export CARGO_BUILD_JOBS=1 RAYON_NUM_THREADS=1 RUST_TEST_THREADS=1
exec "$@"
