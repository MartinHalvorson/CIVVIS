# gene_screen of main, of main + #9509 and of main + #9561, in my scratch worktree
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/719078241382/scratchpad; cd /Users/civvis/civvis-leader-tourism-follows-the-host-4cd9 || exit 1
M=$(git rev-parse origin/main); echo "main $M"
b() { nice -n 10 cargo build --profile ci --locked --features developer-tools --bin gene_screen > $S/gs_$1.log 2>&1 && cp target/ci/gene_screen $S/gs_$1 && echo "built $1" || { tail -20 $S/gs_$1.log; exit 1; }; }
git checkout -q --detach $M || exit 1; b main
for x in 9509:/Users/civvis/civvis-a-spare-project-serves-the-goal-4a08 9561:/Users/civvis/civvis-leftover-production-is-carried-once-65a9; do
  git checkout -q --detach $M || exit 1
  git -c rerere.enabled=false merge -q --no-edit $(git -C ${x#*:} rev-parse HEAD) || { git diff --name-only --diff-filter=U; git merge --abort; exit 1; }
  b ${x%%:*}
done
