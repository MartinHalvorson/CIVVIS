#!/bin/zsh
# fetchrep.zsh RUN NAME: wait for a bundle run's Mac job, fetch civvis_orders as orders_NAME, replay seat 1's war turns against orders_9509
export PATH=$HOME/.cargo/bin:$PATH
R=Civvis-operator/CIVVIS; S=/private/tmp/claude-501/s/719078241382/scratchpad; RUN=$1; N=$2
for i in {1..70}; do
  s=$(gh run view $RUN -R $R --json jobs -q '.jobs[]|select(.name|test("macos"))|[.status,.conclusion]|join(" ")' < /dev/null)
  case "$s" in completed*) break;; esac
  sleep 40
done
echo "mac build: $s"
mkdir -p $S/b$N; cd $S/b$N || exit 1
gh run download $RUN -R $R -n civvis-hotseat-macos-arm64 -D $S/b$N < /dev/null || { echo "no download"; exit 1; }
unzip -q -o *.zip
cp "$(find . -name civvis_orders -type f | head -1)" $S/orders_$N || exit 1
cd $S && python3 /Users/civvis/civvis-dominate-1221-scratch/bandrep.py br$N 104 131 1 old=orders_9509 new=orders_$N > br$N.txt 2>&1
tail -2 br$N.txt | cut -c1-500
