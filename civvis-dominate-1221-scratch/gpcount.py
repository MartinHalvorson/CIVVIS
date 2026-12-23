import json,os,glob,collections,concurrent.futures as cf
R=os.path.expanduser('~/civvis-civ6-runs/control/')
P=json.load(open(os.path.expanduser('~/civvis-main/data/great_people.json')))
runs=sorted((p for p in glob.glob(R+'*/events.jsonl') if os.path.getsize(p)>6_000_000),key=os.path.getmtime,reverse=True)[:240]
def one(p):
    acts=[];last=0
    for l in open(p,errors='replace'):
        if '"kind": "gp"' in l or '"kind":"gp"' in l:
            try:e=json.loads(l)
            except:continue
            acts.append((e.get('action'),e.get('individual'),e.get('turn'),e.get('unit')))
    return p,acts
if __name__=='__main__':
    A=collections.Counter();I=collections.Counter();per=[];unk=collections.Counter()
    with cf.ThreadPoolExecutor(6) as ex:
        for p,a in ex.map(one,runs):
            n=0
            for act,ind,t,u in a:
                A[act]+=1
                if act in('activated','activated_by_civvis'):
                    k=(ind or '').replace('GREAT_PERSON_INDIVIDUAL_','').lower(); n+=1
                    (I if k in P else unk)[k]+=1
            per.append(n)
    print(len(runs),'games',dict(A)); print('activations per game',sorted(per)[len(per)//2],max(per),sum(per)); print('not in our data',unk.most_common(12))
    eff=collections.Counter()
    for k,n in I.items():
        for e in P[k].get('effects',{}): eff[e]+=n
    print('individuals',I.most_common(40)); print('effects',eff.most_common(70))

    L={'libraries_science','universities_science','research_labs_science','workshops_culture','campus_tourism','industrial_zone_tourism','oil_per_turn','strategic_destination_trade_gold','naval_flanking_bonus_pct','naval_ranged_production_pct'}
    games=collections.defaultdict(list)
    for p,a in cf.ThreadPoolExecutor(6).map(one,runs):
        seen=set()
        for act,ind,t,u in a:
            k=(ind or '').replace('GREAT_PERSON_INDIVIDUAL_','').lower()
            if act in('activated','activated_by_civvis') and k in P and (k,u) not in seen:
                seen.add((k,u))
                for e in L&set(P[k].get('effects',{})): games[p.split('/')[-2]].append((t,k,e))
    print(len(games),'of',len(runs),'games carry a lasting effect')
    for e in L: 
        ts=sorted(t for g in games.values() for t,k,x in g if x==e); print(e,len(ts),'median turn',ts[len(ts)//2] if ts else None)
