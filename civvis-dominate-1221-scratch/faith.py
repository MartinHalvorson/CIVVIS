import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
B=collections.defaultdict(list); buy=collections.defaultdict(collections.Counter); ends=[]
def band(t): return t//20*20
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; v=str(json.load(open(d+'/summary.json')).get('victory_target')); tail=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; f=e.get('faith') or 0; B[band(t)].append(f); tail=(t,f,e.get('faith_per_turn'),v,len(e['cities']))
        if t>=100 and t%5==0:
            seen={}
            for c in e['cities']:
                for p in c.get('purchasable') or []:
                    fp=p.get('faith') or p.get('f')
                    if fp: seen[p['t']]=min(seen.get(p['t'],9e9),fp)
            k=band(t)
            buy[k]['boards']+=1
            for u,p in seen.items():
                if p<=f: buy[k][u]+=1
    if tail: ends.append((os.path.basename(d)[7:],)+tail)
for k in sorted(B): print(k,'median',round(st.median(B[k])),'mean',round(st.mean(B[k])),'p90',round(sorted(B[k])[int(.9*len(B[k]))]))
for k in sorted(buy): n=buy[k]['boards']; print(k,n,[(u,f'{c/n:.0%}') for u,c in buy[k].most_common(14) if u!='boards'])
for e in sorted(ends,key=lambda x:-x[2])[:22]: print(e)
