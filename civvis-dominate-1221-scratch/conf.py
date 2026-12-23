# Which paths do the open PRs share right now, and which currently conflict with main?
import json,subprocess,collections
r=json.loads(subprocess.run(['gh','pr','list','-R','Civvis-operator/CIVVIS','--state','open','--limit','100','--json','number,title,isDraft,files,mergeable,createdAt'],capture_output=True,text=True).stdout)
C=collections.defaultdict(list)
for p in r:
    for f in p['files']: C[f['path']].append(p['number'])
print(len(r),'open;',sum(p['mergeable']=='CONFLICTING' for p in r),'conflicting:',[(p['number'],p['title'][:60]) for p in r if p['mergeable']=='CONFLICTING'][:20])
for k,v in sorted(C.items(),key=lambda x:-len(x[1]))[:14]: print(len(v),k,v[:14])
