REPO=$HOME/CIVVIS; F=$(mktemp); s=$SECONDS; typeset -F SECONDS; s=$SECONDS
git -C $REPO for-each-ref --format='%(refname:short)' refs/heads | while read -r b; do [[ $b == main ]] && continue
 if git -C $REPO rev-parse --verify -q "refs/remotes/origin/$b" >/dev/null 2>&1; then n=$(git -C $REPO rev-list --count "origin/$b..$b"); [[ $n != 0 ]] && echo "UNPUSHED $n $b"; else n=$(git -C $REPO rev-list --count "origin/main..$b"); [[ $n != 0 ]] && echo "NOREMOTE $n $b"; fi; done > $F
echo "list $((SECONDS-s))"; s=$SECONDS; grep -c NOREMOTE $F
{ awk '$1 == "NOREMOTE" { print "refs/heads/" $3 }' $F; echo "--not"; echo "--remotes"; } | git -C $REPO rev-list --stdin > $F.lost; echo "ask $((SECONDS-s)) status $?"; s=$SECONDS
while read -r k n b; do grep -qxF "$(git -C $REPO rev-parse refs/heads/$b)" $F.lost && echo "lost $b"; done < $F; echo "match $((SECONDS-s))"
