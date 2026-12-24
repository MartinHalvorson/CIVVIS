# powerguard.zsh CMD…: run CMD, stop it if this Mac is on battery, or below 3% (a reboot mid-write cost us on 12-23)
"$@" & p=$!
tree() { local c; for c in $(pgrep -P $1); do tree $c; done; echo $1 }
while kill -0 $p 2>/dev/null; do
  b=$(pmset -g batt); n=$(echo "$b" | grep -oE '[0-9]+%' | head -1 | tr -d %)
  if echo "$b" | grep -q "Battery Power" && [ "$n" -lt 40 ] || [ "$n" -lt 3 ]; then echo "STOP: power, $n%"; for k in $(tree $p); do kill $k 2>/dev/null; done; exit 9; fi
  sleep 20
done
wait $p
