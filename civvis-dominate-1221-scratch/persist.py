# persist.py BIN: gaps between forecast and real city yields that last ten turns or more
import json,glob,subprocess,sys,statistics as st,collections
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; b=sys.argv[1]
def one(f):
    p=subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True); 
    try: d=json.loads(p.stdout)
    except Exception: return []
    out=[]; r=f.split('/')[-2]
    for k in('food','production','gold','science','culture','faith'):
        cs=collections.defaultdict(list)
        for q in d['subsystems']['city_'+k]['pairs']: cs[q['key']].append((q['turn'],q['sim']-q['live'],q['live']))
        for c,v in cs.items():
            i=0
            while i<len(v):
                j=i
                while j+1<len(v) and abs(v[j+1][1]-st.median(x[1] for x in v[i:j+1]))<=1.0 and abs(v[i][1])>=1.5: j+=1
                if j-i>=9: out.append((round(sum(abs(x[1]) for x in v[i:j+1])),k,r[-20:],c,v[i][0],v[j][0],round(st.median(x[1] for x in v[i:j+1]),1),round(st.median(x[2] for x in v[i:j+1]),1)))
                i=j+1
    return out
with ThreadPoolExecutor(4) as ex: R=[x for o in ex.map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))) for x in o]
json.dump(R,open(S+'persist.json','w')); R.sort(reverse=True); print(len(R),collections.Counter(x[1] for x in R))
for x in R[:45]: print(*x)
