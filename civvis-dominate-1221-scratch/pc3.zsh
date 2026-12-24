# pc3.zsh GAMES SEED: the live gene list, three prices of an improvement, same maps
cd ~/civvis-dominate-1221-scratch; export PC_CIVS="Inca,Netherlands,Cree,Indonesia,Canada,Egypt"; A=$(cat live-agent.txt)
PC_PLAIN=1 nice -n 12 ./pc-pay --agents $A --games $1 --jobs 9 --start-seed $2 --out pc3-plain.jsonl > /dev/null 2>&1
nice -n 12 ./pc-pay --agents $A --games $1 --jobs 9 --start-seed $2 --out pc3-unique.jsonl > /dev/null 2>&1
PC_PAY=1 nice -n 12 ./pc-pay --agents $A --games $1 --jobs 9 --start-seed $2 --out pc3-pay.jsonl > /dev/null 2>&1
wc -l pc3-*.jsonl
