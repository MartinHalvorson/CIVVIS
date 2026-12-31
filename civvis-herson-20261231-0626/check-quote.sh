set -eu
git diff --check
luac5.1 -p tools/civ6_control/mod/CivvisControlAgent.lua 2>/dev/null || lua5.1 -e 'assert(loadfile("tools/civ6_control/mod/CivvisControlAgent.lua"))'
for t in tools/civ6_control/mod/*deal*test.lua;do lua5.1 "$t" >"$LAB/$(basename "$t").log";echo "Passed $t";done
bash "$LAB/gate.sh" python3 tools/harness_share.py --changed >"$LAB/quote-harness.log" 2>&1
tail -4 "$LAB/quote-harness.log"
