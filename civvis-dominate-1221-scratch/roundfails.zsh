# roundfails.zsh PR...: wait for each PR's round to end; print its failures with the lines that matter
R=repos/Civvis-operator/CIVVIS; T=/private/tmp/claude-501/s/719078241382/scratchpad
for pr in $@; do
  sha=$(gh pr view $pr -R Civvis-operator/CIVVIS --json headRefOid -q .headRefOid < /dev/null)
  for i in {1..150}; do
    o=$(gh pr checks $pr -R Civvis-operator/CIVVIS < /dev/null 2>/dev/null | cut -f1,2)
    [ -n "$o" ] && ! print -r -- "$o" | grep -q "pending" && break; sleep 60
  done
  echo "#$pr ${sha[1,10]}: $(print -r -- "$o" | cut -f2 | sort | uniq -c | tr '\n' ' ')"
  gh api "$R/commits/$sha/check-runs?per_page=100" -q '.check_runs[]|select(.conclusion=="failure")|"\(.id) \(.name)"' < /dev/null | while read -r id name; do
    echo "== $name"; gh api "$R/actions/jobs/$id/logs" < /dev/null > $T/job-$id.log 2>/dev/null
    grep -E " FAILED$|panicked at|Measured fingerprint|does not pass|^[^ ]* error(\[|:)" $T/job-$id.log | cut -c1-420 | sort -u | head -20
  done
done
