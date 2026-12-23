# usage: arms.zsh BIN OUT FIRST GAMES JOBS CIV arm=extra,tags ...
S=/private/tmp/claude-501/s/925671207554/scratchpad; B=$1; O=$2; F=$3; N=$4; J=$5; C=$6; shift 6; mkdir -p $O
for spec in "$@"; do arm=${spec%%=*}; tags=${spec#*=}; cp ${BASE:-$S/with-science.txt} $O/$arm.with; echo $tags | tr ',' '\n' >> $O/$arm.with
  nice -n 5 $B --start-seed $F --games $N --jobs $J --civ $C --victory ${LANE:-science} --with $O/$arm.with --label $arm --out $O/$arm.jsonl > $O/$arm.log 2>&1 || tail -3 $O/$arm.log
done
