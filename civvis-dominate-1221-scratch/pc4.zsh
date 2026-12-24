# fresh maps, old price v new price, live gene list: does Indonesia's loss repeat?
cd ~/civvis-dominate-1221-scratch; export PC_CIVS="Inca,Netherlands,Cree,Indonesia,Canada,Egypt"; A=$(cat live-agent.txt)
PC_PLAIN=1 nice -n 12 ./pc-pay --agents $A --games 480 --jobs 9 --start-seed 21000 --out pc4-plain.jsonl > /dev/null 2>&1
nice -n 12 ./pc-pay --agents $A --games 480 --jobs 9 --start-seed 21000 --out pc4-unique.jsonl > /dev/null 2>&1
wc -l pc4-*.jsonl
