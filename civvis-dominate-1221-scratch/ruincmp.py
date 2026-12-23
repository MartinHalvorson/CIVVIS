# city yield forecast error in cities whose Palace or a Wonder is ruined, build by build
import json,glob,subprocess,sys,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
R={}
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    s=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        for c in e['cities']:
            P={str(b) for b in c.get('pillaged_buildings') or []}; W={w['type'] for w in c['wonders']}
            if any(b=='BUILDING_PALACE' or b in W for b in P): s|={(e['turn'],str(c['id'])),(e['turn'],c['name'])}
    if s: R[f]=s
print(len(R),'games with ruined ones')
from concurrent.futures import ThreadPoolExecutor
for b in sys.argv[1:]:
    T=collections.defaultdict(list)
    def one(f): return f,json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)
    with ThreadPoolExecutor(3) as ex:
        for f,d in ex.map(one,R):
            for k,v in d['subsystems'].items():
                if not k.startswith('city_') and k!='favor': continue
                for q in v['pairs']:
                    if k=='favor' or (q['turn'],str(q['key'])) in R[f]: T[k].append(abs(q['sim']-q['live']))
    print(b,{k:(len(v),'mean miss',round(sum(v)/len(v),2),'exact',round(sum(x<.05 for x in v)/len(v),3)) for k,v in sorted(T.items())})
