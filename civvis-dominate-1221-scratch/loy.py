import json,glob,re,subprocess,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
T=collections.Counter(); ex=collections.defaultdict(list); allm=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    g=f.split('/')[-2][-16:]
    d=json.loads(subprocess.run([S+'live_divergence-rw',f],capture_output=True,text=True).stdout)
    cul={(q['turn'],str(q['key'])):q['sim']-q['live'] for q in d['subsystems']['city_culture']['pairs']}
    loy={(q['turn'],str(q['key'])):(q['sim'],q['live']) for q in d['subsystems']['city_loyalty']['pairs']}
    for k,(s,l) in loy.items():
        allm['full on host, below in ours' if l>=100>s+1e-6 else 'full in ours, below on host' if s>=100>l else 'both full' if l>=100 else 'both below']+=1
        if l>=100>s+1e-6:
            T['culture short' if -1.3<cul.get(k,0)<-.8 else 'culture fine']+=1; ex[(g,k[1])].append((k[0],round(s,1)))
print(allm); print(T)
for k,v in sorted(ex.items(),key=lambda x:-len(x[1]))[:25]: print(k,len(v),v[:3],v[-2:])
