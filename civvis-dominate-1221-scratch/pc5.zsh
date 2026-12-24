# the new price for Indonesia alone, on the maps already played with the old price for all
cd ~/civvis-dominate-1221-scratch; export PC_CIVS="Inca,Netherlands,Cree,Indonesia,Canada,Egypt"; A=$(cat live-agent.txt)
PC_PLAIN=1 nice -n 12 ./pc-only --agents $A --games 6 --jobs 6 --start-seed 21000 --out pc5-check.jsonl > /dev/null 2>&1
PC_ONLY=Indonesia nice -n 12 ./pc-only --agents $A --games 480 --jobs 9 --start-seed 21000 --out pc5-a.jsonl > /dev/null 2>&1
PC_ONLY=Indonesia nice -n 12 ./pc-only --agents $A --games 240 --jobs 9 --start-seed 9900 --out pc5-b.jsonl > /dev/null 2>&1
wc -l pc5-*.jsonl
