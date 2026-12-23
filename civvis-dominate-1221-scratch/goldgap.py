import json,glob,subprocess,sys,statistics as st,collections
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; b=sys.argv[1]
def one(f):
    p=subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True); d=json.loads(p.stdout); r=f.split('/')[-2]
    # host's own promised income at the last board of the turn, and the sum of its cities' gold
    inc={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); inc[e['turn']]=(e.get('gold_per_turn'),sum(c['yields']['gold'] for c in e['cities']),e.get('gold'),len(e['units']))
    P=[(q['turn'],q['live'],q['sim']) for q in d['subsystems']['empire_gold_delta']['pairs']]
    return r,P,inc
with ThreadPoolExecutor(4) as ex: R=list(ex.map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))))
json.dump(R,open(S+'goldgap.json','w'))
A=[];B=[];C=[]
for r,P,inc in R:
    for t,live,sim in P:
        i=inc.get(t-1) or inc.get(str(t-1))
        if not i or i[0] is None: continue
        A.append(abs(sim-live)); B.append(abs(sim-i[0])); C.append((sim-i[0],r[-20:],t,round(live,1),round(sim,1),round(i[0],1)))
q=lambda v:[round(sorted(v)[int(len(v)*p)],2) for p in(.25,.5,.75,.9)]
print('forecast v treasury change',q(A),'forecast v the game\'s stated income',q(B),len(A))
z=collections.Counter(round(c[0]) for c in C); print(sorted(z.items(),key=lambda x:-x[1])[:15])
