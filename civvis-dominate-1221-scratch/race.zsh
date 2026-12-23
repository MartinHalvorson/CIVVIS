# usage: race.zsh FIRST_SEED GAMES JOBS CIV
S=/private/tmp/claude-501/s/925671207554/scratchpad; B=~/civvis-babylon-lets-its-eurekas-teach-caf3/target/ci/science_race
E=science-road-earns-its-eurekas,science-road-builds-its-eurekas,chase-every-boost-2,eureka-chasing-builder-2
cat $S/with-science.txt > $S/with-science-eureka.txt; echo $E | tr ',' '\n' >> $S/with-science-eureka.txt
for arm in live eureka; do
  f=$S/with-science.txt; [ $arm = eureka ] && f=$S/with-science-eureka.txt
  nice -n 5 $B --start-seed $1 --games $2 --jobs $3 --civ $4 --with $f --label $arm-$4 --out $S/race-$4-$arm-$1.jsonl > $S/race-$4-$arm-$1.log 2>&1 &
done; wait; echo done; tail -3 $S/race-$4-*-$1.log
