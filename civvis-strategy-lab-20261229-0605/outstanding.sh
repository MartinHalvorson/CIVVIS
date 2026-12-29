set -eu
date -u
for l in "$@";do
 f="$l.log";h="$l.headroom"
 printf "%s  " "$l"
 if [[ -e "$h" && "$h" -nt "$f" ]];then tail -1 "$h" |awk '{print $1,$(NF-1),"idle"}'
 elif [[ -f "$f" ]];then tail -1 "$f"|cut -c1-82
 else printf 'unknown\n'
 fi
done
