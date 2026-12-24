import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
B=collections.defaultdict(list); buy=collections.Counter(); T=collections.Counter(); what=collections.Counter(); rows=[]; ratio=collections.defaultdict(list)
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; O=collections.defaultdict(list); p=d+'/decisions.jsonl'
    if not os.path.exists(p): continue
    for l in open(p,errors='replace'):
        e=json.loads(l); t=int(e['decision']['turn'])
        for o in e['orders']:
            if o['kind'] in('purchase','buy_plot','buy','gp_patronize') or o.get('verb')=='UPGRADE': O[t].append(o['kind'] if o.get('verb')!='UPGRADE' else 'upgrade')
    last=None; run=0
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; b=t//20*20; G=e['gold']; B[b].append(G); ratio[b].append(G/max(1,e['gold_per_turn']) if e['gold_per_turn']>0 else 99)
        aff=[]
        for c in e['cities']:
            for x in c.get('purchasable') or []:
                if x.get('g') and x['g']<=G: aff.append((x['t'],x['g'],c['id']))
        bl=[x for x in aff if x[0].startswith(('BUILDING_','DISTRICT_'))]
        T[b]+=1
        if G>=400 and bl: buy[(b,'rich and a building affordable')]+=1; buy[(b,'...and bought something')]+=bool(O.get(t))
        if G>=400 and bl and not O.get(t):
            for x in set(y[0] for y in bl): what[x]+=1
for b in sorted(B): print('t%d-%d'%(b,b+19),'n',len(B[b]),'gold median %d, p75 %d, p90 %d'%(st.median(B[b]),sorted(B[b])[len(B[b])*3//4],sorted(B[b])[len(B[b])*9//10]),'turns of income %.1f'%st.median(ratio[b]),'rich+building %d%%'%(100*buy[(b,'rich and a building affordable')]/T[b]),'of those bought %d%%'%(100*buy[(b,'...and bought something')]/max(1,buy[(b,'rich and a building affordable')])))
print(what.most_common(30))
