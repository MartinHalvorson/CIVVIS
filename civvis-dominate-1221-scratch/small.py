import json,glob,subprocess,sys,collections,statistics as st
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; b=sys.argv[1]
def run(f): return f.split('/')[-2][-20:],json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)
F=sorted(glob.glob(S+'logs/*/events.jsonl'))
with ThreadPoolExecutor(4) as ex: R=list(ex.map(run,F))
out=[]; one=collections.Counter(); last=collections.Counter(); ok=collections.Counter()
for r,d in R:
    for k in('production','science','culture','gold','food','faith'):
        cs=collections.defaultdict(list)
        for q in d['subsystems']['city_'+k]['pairs']: cs[q['key']].append((q['turn'],q['sim']-q['live'],q['live']))
        for c,v in cs.items():
            v.sort(); i=0
            while i<len(v):
                if abs(v[i][1])<.15: ok[k]+=1; i+=1; continue
                j=i
                while j+1<len(v) and v[j+1][0]-v[j][0]<=2 and abs(v[j+1][1]-v[i][1])<=max(.2,.25*abs(v[i][1])): j+=1
                n=j-i+1
                if n>=4: last[k]+=n; out.append((k,r,c,v[i][0],v[j][0],round(st.median(x[1] for x in v[i:j+1]),2),round(st.median(x[2] for x in v[i:j+1]),1),n))
                else: one[k]+=n
                i=j+1
for k in ok: T=ok[k]+one[k]+last[k]; print(k,'right',round(ok[k]/T,3),'one-off',round(one[k]/T,3),'lasting 4+ turns',round(last[k]/T,3))
json.dump(out,open(S+'small.json','w'))
for k in('production','science','culture','gold'):
    g=collections.Counter()
    for o in out:
        if o[0]==k: g[(o[1],'over' if o[5]>0 else 'under')]+=o[7]
    print(k,g.most_common(9))
    h=collections.Counter()
    for o in out:
        if o[0]==k: h[round(o[5],1)]+=o[7]
    print('   sizes',h.most_common(14))
