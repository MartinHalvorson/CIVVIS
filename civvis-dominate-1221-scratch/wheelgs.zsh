# simulators with the DZ counters: `wheel` (my branch) and `before` (its merge base), then 24 Deity games each
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/719078241382/scratchpad; D=/Users/civvis/civvis-dominate-1221-scratch; W=/Users/civvis/civvis-the-games-disaster-wheel-2b44
cd /Users/civvis/civvis-leader-tourism-follows-the-host-4cd9 || exit 1
H=$(git -C $W rev-parse HEAD); B=$(git -C $W merge-base HEAD origin/main)
for x in wheel:$H before:$B; do
  git checkout -q -- src/game/disasters.rs && git checkout -q --detach ${x#*:} || exit 1
  python3 $D/dzprint.py $PWD || exit 1
  nice -n 10 cargo build --profile ci --locked --features developer-tools --bin gene_screen > $S/gs_dz_${x%%:*}.build 2>&1 && cp target/ci/gene_screen $S/gs_dz_${x%%:*} && echo "built ${x%%:*} $(date +%T)" || { tail -30 $S/gs_dz_${x%%:*}.build; exit 1; }
done
zsh $D/dzrun.zsh wheel before; date +%T
