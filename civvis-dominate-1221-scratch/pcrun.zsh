cd ~/civvis-dominate-1221-scratch; export PC_CIVS="Inca,Netherlands,Cree,Indonesia,Canada,India"
PC_PLAIN=1 nice -n 12 ./pc-env --agents jack --games 240 --jobs 9 --start-seed 9400 --out pcl-plain.jsonl > /dev/null 2>&1
nice -n 12 ./pc-env --agents jack --games 240 --jobs 9 --start-seed 9400 --out pcl-unique.jsonl > /dev/null 2>&1
wc -l pcl-plain.jsonl pcl-unique.jsonl
