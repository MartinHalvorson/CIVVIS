import json,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'
for r in ('civvis-t12-20261222T105623Z','civvis-t12-20261222T120844Z','civvis-t12-20261222T173518Z'):
    P={}; ever=collections.defaultdict(set); K=collections.Counter(); B=collections.Counter(); O=collections.Counter(); seen=set(); fails=[]; hist={}
    for l in open(S+f'logs/{r}/events.jsonl',errors='replace'):
        try: e=json.loads(l)
        except Exception: continue
        k=e.get('kind')
        if k=='tiles':
            for v in e.values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p:
                            q=(p['x'],p['y']); P[q]=p
                            if p.get('im') and p.get('o')==0: ever[p['im'][12:]].add(q)
        elif 'favor_sources' in e:
            t=e['turn']
            if t in seen: continue
            seen.add(t); B[t//20*20]+=sum(1 for u in e['units'] if u['kind']=='UNIT_BUILDER')
            if t%40==0: hist[t]=collections.Counter(str(p.get('im'))[12:] for p in P.values() if p.get('o')==0 and p.get('im')).most_common(6)
        if 'IMPROVE' in l or 'TERRACE' in l:
            K[(k,str(e.get('verb') or e.get('op') or e.get('operation') or '')[:44],str(e.get('ok',e.get('reason','')))[:50])]+=1
            if 'TERRACE' in l and len(fails)<3: fails.append(l[:500])
    print(r,max(seen),'\n  ever',{k:len(v) for k,v in ever.items()},'\n  builder-turns by 20',dict(B),'\n  standing',hist,'\n  events',K.most_common(12)); [print('   T',x) for x in fails]
