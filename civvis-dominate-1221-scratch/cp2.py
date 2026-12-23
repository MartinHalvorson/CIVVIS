import subprocess,glob,json,math,collections,statistics as st
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def one(f):
    p=subprocess.run(['nice','-n','10',S+'live_divergence2',f],capture_output=True,text=True); return f.split('/')[-2],json.loads(p.stdout)['subsystems']['combat_damage']['pairs']
with ThreadPoolExecutor(3) as ex: N=dict(ex.map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))))
json.dump(N,open(S+'cp/combat2.json','w')); O={r:s['combat_damage']['pairs'] for r,s in json.load(open(S+'cp/all.json')).items()}
for n,Q in (('before',O),('after',N)):
    P=[p for v in Q.values() for p in v]; e=[abs(p['live']-p['sim']) for p in P]
    q=[(p['key'],math.log(p['live']/p['sim'])/math.log(1.04)) for p in P if p['live']>0 and 5<p['sim']<95 and p['live']<95]; d=[x[1] for x in q]
    print(n,len(P),'mean miss',round(st.mean(e),2),'HP, middle',round(st.median(e),2),'| strength points: mean',round(st.mean(d),2),'spread',round(st.pstdev(d),2),'beyond 6:',f'{sum(abs(x)>6 for x in d)/len(d):.0%}')
    for side in (0,1):
        g=collections.defaultdict(list)
        for k,x in q: g[k.split(' -> ')[side]].append(x)
        print('  ',['attacker','defender'][side],[(k[5:],len(v),round(st.mean(v),1)) for k,v in sorted(g.items(),key=lambda z:-abs(st.mean(z[1]))*len(z[1])**.5)[:9]])
