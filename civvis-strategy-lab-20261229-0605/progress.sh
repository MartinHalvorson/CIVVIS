#!/bin/bash
set -eu
cd "$LAB"
date -u
df -h .|tail -1|awk '{print $4 " free"}'
for key in "$@";do
 if [[ -f "$key.log" ]];then
 printf '%-22s ' "$key"
 tail -1 "$key.log"|cut -c1-150
 if [[ ! -s "$key.log" ]];then echo 'starting';fi
 elif [[ -f "$key.headroom" ]];then echo "$key" "$(tail -1 "$key.headroom")";fi
done
