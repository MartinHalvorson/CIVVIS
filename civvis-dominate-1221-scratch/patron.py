import json,sys,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
tot=collections.Counter(); rows=[]
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; v=json.load(open(d+'/summary.json')).get('victory_target'); streak={}; done=[]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; now={}
        for k,o in (e.get('great_person_offers') or {}).items():
            if o.get('can_patron_faith') and (o.get('patron_faith') or 9e9)<=e['faith']: now[(k[19:],o['individual'][24:])]=(o['patron_faith'],round(e['faith']))
        for k in list(streak):
            if k not in now: done.append((k,)+streak.pop(k))
        for k,x in now.items():
            s=streak.get(k); streak[k]=(s[0],t,s[2],x) if s else (t,t,x,x)
        tot['turns']+=1; tot['affordable']+=bool(now)
    done+= [(k,)+s for k,s in streak.items()]
    for k,a,b,x,y in done:
        n=b-a+1; tot['offers']+=1; tot['5+']+=n>=5; tot['patience turns']+=n
        if n>=5: rows.append((n,run,v,k[0],k[1],a,b,x,y))
print(tot); c=collections.Counter(r[3] for r in rows); print(c)
for r in sorted(rows,reverse=True)[:45]: print(*r)
